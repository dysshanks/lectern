//! Round-trip and failure tests against real files and a real SQLite database.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use lectern_backup::{create, restore, BackupError};
use lectern_core::StorageKey;
use lectern_database::queries::NewBook;
use lectern_database::{Database, DbConfig};
use lectern_storage::Storage;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lectern-backup-{}-{tag}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

const PDF: &[u8] = b"%PDF-1.7\nbackup test\n%%EOF\n";

async fn library(root: &Path) -> (std::sync::Arc<Database>, Storage) {
    let storage = Storage::new(root.join("data"), 1024 * 1024);
    storage.ensure_layout().await.expect("layout");
    let db = Database::open(&root.join("data/db/test.sqlite"), DbConfig::default())
        .expect("open database");

    let id = db
        .register_upload(NewBook {
            title: "Backed up".to_string(),
            subtitle: None,
            description: None,
            language: Some("en".to_string()),
            page_count: Some(1),
            authors: vec!["Ada Lovelace".to_string()],
            categories: vec![],
        })
        .await
        .expect("register");
    let info = db.file_info(id).await.expect("info").expect("row");
    let key = StorageKey::new(info.storage_key).expect("key");
    let published = storage
        .published_path("primary", &key)
        .expect("published path");
    tokio::fs::write(&published, PDF).await.expect("write");
    db.mark_file_validated(id).await.expect("validate");
    db.publish(id).await.expect("publish");
    (db, storage)
}

#[tokio::test]
async fn round_trip_restores_database_and_content() {
    let source_root = temp_dir("source");
    let (db, storage) = library(&source_root).await;
    let backup_dir = temp_dir("target");

    let report = create(&db, &storage, &backup_dir).await.expect("backup");
    assert_eq!(report.files, 1);
    assert_eq!(report.bytes, PDF.len() as u64);
    assert!(backup_dir.join("db/lectern.sqlite").exists());
    assert!(backup_dir.join("manifest.txt").exists());

    let restored_root = temp_dir("restored");
    let restored_storage = Storage::new(restored_root.join("data"), 1024 * 1024);
    let restored = restore(&backup_dir, &restored_storage, false)
        .await
        .expect("restore");
    assert_eq!(restored.files, 1);
    assert_eq!(restored.bytes, PDF.len() as u64);

    let files = restored_storage
        .size_of(
            &restored_storage
                .published_path("primary", &StorageKey::new(key_of(&db).await).expect("key"))
                .expect("path"),
        )
        .await
        .expect("stat");
    assert_eq!(files, Some(PDF.len() as u64));

    let restored_db = Database::open(
        &restored_root.join("data/db/lectern.sqlite"),
        DbConfig::default(),
    )
    .expect("open restored");
    let page = restored_db.catalogue(None, 10).await.expect("catalogue");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].title, "Backed up");

    let _ = tokio::fs::remove_dir_all(&source_root).await;
    let _ = tokio::fs::remove_dir_all(&backup_dir).await;
    let _ = tokio::fs::remove_dir_all(&restored_root).await;
}

async fn key_of(db: &Database) -> String {
    let files = db.published_files().await.expect("published files");
    files[0].storage_key.clone()
}

#[tokio::test]
async fn restore_refuses_an_existing_database_without_force() {
    let source_root = temp_dir("occupied-source");
    let (db, storage) = library(&source_root).await;
    let backup_dir = temp_dir("occupied-backup");
    create(&db, &storage, &backup_dir).await.expect("backup");

    let target_root = temp_dir("occupied-target");
    let target_storage = Storage::new(target_root.join("data"), 1024 * 1024);
    restore(&backup_dir, &target_storage, false)
        .await
        .expect("first restore");
    let error = restore(&backup_dir, &target_storage, false)
        .await
        .expect_err("second restore must refuse");
    assert!(matches!(error, BackupError::Occupied(_)), "{error}");
    restore(&backup_dir, &target_storage, true)
        .await
        .expect("forced restore");

    let _ = tokio::fs::remove_dir_all(&source_root).await;
    let _ = tokio::fs::remove_dir_all(&backup_dir).await;
    let _ = tokio::fs::remove_dir_all(&target_root).await;
}

#[tokio::test]
async fn a_corrupt_backup_writes_nothing() {
    let source_root = temp_dir("corrupt-source");
    let (db, storage) = library(&source_root).await;
    let backup_dir = temp_dir("corrupt-backup");
    create(&db, &storage, &backup_dir).await.expect("backup");

    let key = key_of(&db).await;
    let copied = backup_dir.join("published").join(&key);
    tokio::fs::write(&copied, b"tampered")
        .await
        .expect("tamper");

    let target_root = temp_dir("corrupt-target");
    let target_storage = Storage::new(target_root.join("data"), 1024 * 1024);
    let error = restore(&backup_dir, &target_storage, false)
        .await
        .expect_err("corruption must be detected");
    assert!(matches!(error, BackupError::Checksum(_)), "{error}");
    assert!(!target_root.join("data/db/lectern.sqlite").exists());

    let _ = tokio::fs::remove_dir_all(&source_root).await;
    let _ = tokio::fs::remove_dir_all(&backup_dir).await;
    let _ = tokio::fs::remove_dir_all(&target_root).await;
}
