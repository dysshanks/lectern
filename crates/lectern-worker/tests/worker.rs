//! Worker tests against a real database file and a real storage tree.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use lectern_core::StorageKey;
use lectern_database::queries::NewBook;
use lectern_database::{Database, DbConfig};
use lectern_storage::Storage;
use lectern_worker::Worker;

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct Harness {
    db: Arc<Database>,
    storage: Arc<Storage>,
    dir: PathBuf,
}

async fn harness(tag: &str) -> Harness {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lectern-worker-{}-{tag}-{n}", std::process::id()));
    tokio::fs::create_dir_all(&dir).await.expect("temp dir");
    let db = Database::open(&dir.join("worker.sqlite"), DbConfig::default()).expect("open");
    let storage = Arc::new(Storage::new(dir.join("storage"), 4 * 1024 * 1024));
    storage.ensure_layout().await.expect("layout");
    Harness { db, storage, dir }
}

async fn queue_upload(harness: &Harness, bytes: &[u8]) -> i64 {
    let id = harness
        .db
        .register_upload(NewBook {
            title: "Queued".to_string(),
            subtitle: None,
            description: None,
            language: Some("en".to_string()),
            page_count: None,
            authors: vec![],
            categories: vec![],
        })
        .await
        .expect("register");
    let info = harness
        .db
        .file_info(id)
        .await
        .expect("file info")
        .expect("file row");
    let key = StorageKey::new(info.storage_key).expect("key");
    harness
        .db
        .set_file_bytes(id, bytes.len() as i64)
        .await
        .expect("set bytes");
    tokio::fs::write(harness.storage.quarantine_path(&key), bytes)
        .await
        .expect("write upload");
    id.get()
}

const GOOD_PDF: &[u8] = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\nstartxref\n0\n%%EOF\n";

#[tokio::test]
async fn validates_a_real_pdf_and_records_the_checksum() {
    let harness = harness("good").await;
    let id = queue_upload(&harness, GOOD_PDF).await;
    let book = lectern_core::BookId::new(id).expect("id");

    let worker = Worker::new(Arc::clone(&harness.db), Arc::clone(&harness.storage));
    let outcome = worker.tick().await.expect("tick").expect("a job");
    assert!(outcome.error.is_none(), "{:?}", outcome.error);

    let info = harness
        .db
        .file_info(book)
        .await
        .expect("info")
        .expect("row");
    assert_eq!(info.state, "validated");
    assert_eq!(info.bytes, GOOD_PDF.len() as i64);
    assert_eq!(info.sha256.len(), 64);
    assert!(
        worker.tick().await.expect("tick").is_none(),
        "queue not empty"
    );

    let _ = tokio::fs::remove_dir_all(&harness.dir).await;
}

#[tokio::test]
async fn rejects_a_file_without_a_pdf_signature() {
    let harness = harness("bad").await;
    let id = queue_upload(&harness, b"not a pdf at all").await;
    let book = lectern_core::BookId::new(id).expect("id");

    let worker = Worker::new(Arc::clone(&harness.db), Arc::clone(&harness.storage));
    let outcome = worker.tick().await.expect("tick").expect("a job");
    assert!(outcome.error.is_some(), "invalid file was accepted");

    let info = harness
        .db
        .file_info(book)
        .await
        .expect("info")
        .expect("row");
    assert_eq!(info.state, "quarantined");
    assert!(info.sha256.is_empty());

    // A failed validation is a terminal job state, not an endless retry loop.
    assert!(worker.tick().await.expect("tick").is_none());

    let _ = tokio::fs::remove_dir_all(&harness.dir).await;
}

#[tokio::test]
async fn rejects_a_truncated_pdf_without_a_trailer() {
    let harness = harness("truncated").await;
    let id = queue_upload(&harness, b"%PDF-1.4\nno trailer here").await;
    let book = lectern_core::BookId::new(id).expect("id");

    let worker = Worker::new(Arc::clone(&harness.db), Arc::clone(&harness.storage));
    let outcome = worker.tick().await.expect("tick").expect("a job");
    assert!(outcome.error.is_some(), "truncated file was accepted");
    assert_eq!(
        harness
            .db
            .file_info(book)
            .await
            .expect("info")
            .expect("row")
            .state,
        "quarantined"
    );

    let _ = tokio::fs::remove_dir_all(&harness.dir).await;
}
