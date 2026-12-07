//! HTTP-level tests: status codes, pagination contract and overload behaviour.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use lectern_api::{app, AppState};
use lectern_core::{Config, StorageKey};
use lectern_database::queries::NewBook;
use lectern_database::{seed, Database, DbConfig};
use lectern_storage::Storage;
use serde_json::Value;
use tower::ServiceExt;

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct Fixture {
    app: Router,
    db: Arc<Database>,
    storage: Arc<Storage>,
    _dir: PathBuf,
}

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lectern-api-{}-{tag}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

const ADMIN_TOKEN: &str = "test-admin-token-0001";

fn config_with_upload(dir: &Path, max_catalogue: usize, max_upload_bytes: u64) -> Config {
    Config {
        bind: "127.0.0.1:0".parse().expect("addr"),
        database_path: dir.join("api.sqlite"),
        storage_root: dir.to_path_buf(),
        static_dir: dir.join("dist"),
        read_connections: 2,
        writer_queue: 8,
        max_catalogue_requests: max_catalogue,
        max_transfers: 4,
        page_size: 10,
        page_size_max: 50,
        cache_capacity: 32,
        admin_token: Some(ADMIN_TOKEN.to_string()),
        admin_password: None,
        max_upload_bytes,
    }
}

fn config_for(dir: &Path, max_catalogue: usize) -> Config {
    config_with_upload(dir, max_catalogue, 1024 * 1024)
}

async fn fixture(tag: &str, books: usize, max_catalogue: usize) -> Fixture {
    fixture_with(tag, books, max_catalogue, 1024 * 1024, Some(ADMIN_TOKEN)).await
}

async fn fixture_with(
    tag: &str,
    books: usize,
    max_catalogue: usize,
    max_upload_bytes: u64,
    admin_token: Option<&str>,
) -> Fixture {
    let dir = temp_dir(tag);
    let mut config = config_with_upload(&dir, max_catalogue, max_upload_bytes);
    config.admin_token = admin_token.map(str::to_string);
    let db = Database::open(&config.database_path, DbConfig::default()).expect("open database");
    if books > 0 {
        db.insert_seed_batch(seed::generate(books, 0xA11CE))
            .await
            .expect("seed");
    }
    let storage = Arc::new(Storage::new(dir.join("storage"), config.max_upload_bytes));
    storage.ensure_layout().await.expect("storage layout");
    let state = AppState::new(Arc::clone(&db), Arc::new(config), Arc::clone(&storage));
    Fixture {
        app: app(state),
        db,
        storage,
        _dir: dir,
    }
}

async fn send(app: Router, request: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let response = app.oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), 8 << 20)
        .await
        .expect("body")
        .to_vec();
    (status, headers, bytes)
}

/// Registers a document, writes real bytes, validates and publishes it.
async fn published_document(fixture: &Fixture, bytes: &[u8]) -> i64 {
    let id = fixture
        .db
        .register_upload(NewBook {
            title: "Deliverable".to_string(),
            subtitle: None,
            description: None,
            language: Some("en".to_string()),
            page_count: Some(1),
            authors: vec!["Ada Lovelace".to_string()],
            categories: Vec::new(),
        })
        .await
        .expect("register");
    let info = fixture
        .db
        .file_info(id)
        .await
        .expect("file info")
        .expect("file row");
    let key = StorageKey::new(info.storage_key).expect("storage key");
    let path = fixture
        .storage
        .published_path("primary", &key)
        .expect("published path");
    tokio::fs::write(&path, bytes).await.expect("write file");
    fixture.db.mark_file_validated(id).await.expect("validate");
    fixture.db.publish(id).await.expect("publish");
    id.get()
}

async fn get(app: Router, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .uri(uri)
        .body(Body::empty())
        .expect("request");
    let response = app.oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("body");
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

#[tokio::test]
async fn health_and_readiness_report_ok() {
    let fixture = fixture("health", 0, 8).await;
    let (status, body) = get(fixture.app.clone(), "/healthz").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");

    let (status, body) = get(fixture.app, "/readyz").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ready");
}

#[tokio::test]
async fn catalogue_returns_a_page_and_a_usable_cursor() {
    let fixture = fixture("catalogue", 5, 8).await;
    let (status, body) = get(fixture.app.clone(), "/api/catalogue?limit=2").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"].as_array().expect("items").len(), 2);
    let cursor = body["next_cursor"].as_str().expect("cursor").to_string();

    let uri = format!("/api/catalogue?limit=2&cursor={cursor}");
    let (status, page_two) = get(fixture.app, &uri).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(body["items"][0]["id"], page_two["items"][0]["id"]);
}

#[tokio::test]
async fn invalid_parameters_are_rejected_with_400() {
    let fixture = fixture("invalid", 3, 8).await;
    for uri in [
        "/api/catalogue?limit=0",
        "/api/catalogue?limit=1000",
        "/api/catalogue?cursor=not-a-cursor",
        "/api/search",
        "/api/search?q=",
    ] {
        let (status, body) = get(fixture.app.clone(), uri).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} returned {body}");
    }
}

#[tokio::test]
async fn unknown_book_is_404_and_search_is_available() {
    let fixture = fixture("lookup", 4, 8).await;
    let (status, _) = get(fixture.app.clone(), "/api/books/999999").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = get(fixture.app.clone(), "/api/books/0").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = get(fixture.app.clone(), "/api/search?q=the").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["items"].is_array());

    let (status, _) = get(fixture.app, "/api/categories/computing/books").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn exhausted_capacity_is_rejected_with_503_and_retry_after() {
    // Zero permits makes the overload path deterministic instead of timing-dependent.
    let fixture = fixture("overload", 3, 0).await;
    let request = Request::builder()
        .uri("/api/catalogue")
        .body(Body::empty())
        .expect("request");
    let response = fixture.app.oneshot(request).await.expect("response");

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok()),
        Some("1")
    );
}

#[tokio::test]
async fn unpublished_documents_are_not_addressable() {
    let _fixture = fixture("hidden", 0, 8).await;
    let dir = temp_dir("hidden-db");
    let config = config_for(&dir, 8);
    let db = Database::open(&config.database_path, DbConfig::default()).expect("open");
    let id = db
        .register_upload(NewBook {
            title: "Not Ready".to_string(),
            subtitle: None,
            description: None,
            language: None,
            page_count: None,
            authors: vec![],
            categories: Vec::new(),
        })
        .await
        .expect("register");
    let storage = Arc::new(Storage::new(dir.join("storage"), config.max_upload_bytes));
    storage.ensure_layout().await.expect("storage layout");
    let state = AppState::new(db, Arc::new(config), storage);
    let app = app(state);

    let uri = format!("/api/books/{}", id.get());
    let (status, _) = get(app, &uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

const PDF_BYTES: &[u8] = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\nstartxref\n0\n%%EOF\n";

fn admin_request(method: &str, uri: &str, body: Body) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .body(body)
        .expect("request")
}

fn admin_json_request(method: &str, uri: &str, body: Body) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .header("content-type", "application/json")
        .body(body)
        .expect("request")
}

async fn create_upload(app: Router, title: &str) -> i64 {
    let request = Request::builder()
        .method("POST")
        .uri("/api/admin/uploads")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .header("content-type", "application/json")
        .body(Body::from(format!("{{\"title\":{title:?}}}")))
        .expect("request");
    let (status, _, body) = send(app, request).await;
    assert_eq!(status, StatusCode::CREATED);
    let ticket: Value = serde_json::from_slice(&body).expect("ticket");
    ticket["book_id"].as_i64().expect("book id")
}

#[tokio::test]
async fn published_bytes_support_ranges_etags_and_416() {
    let fixture = fixture("delivery", 0, 8).await;
    let id = published_document(&fixture, PDF_BYTES).await;
    let uri = format!("/api/files/{id}");

    let (status, headers, body) = send(
        fixture.app.clone(),
        Request::builder().uri(&uri).body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, PDF_BYTES);
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(headers["accept-ranges"], "bytes");
    let etag = headers["etag"].to_str().expect("etag").to_string();

    let (status, headers, body) = send(
        fixture.app.clone(),
        Request::builder()
            .uri(&uri)
            .header("range", "bytes=0-3")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, b"%PDF");
    assert_eq!(
        headers["content-range"],
        format!("bytes 0-3/{}", PDF_BYTES.len())
    );

    let (status, _, body) = send(
        fixture.app.clone(),
        Request::builder()
            .uri(&uri)
            .header("if-none-match", etag)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());

    let (status, headers, _) = send(
        fixture.app.clone(),
        Request::builder()
            .uri(&uri)
            .header("range", "bytes=9999-")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        headers["content-range"],
        format!("bytes */{}", PDF_BYTES.len())
    );
}

#[tokio::test]
async fn quarantined_bytes_are_not_served() {
    let fixture = fixture("hidden-file", 0, 8).await;
    let id = fixture
        .db
        .register_upload(NewBook {
            title: "Hidden".to_string(),
            subtitle: None,
            description: None,
            language: None,
            page_count: None,
            authors: vec![],
            categories: vec![],
        })
        .await
        .expect("register")
        .get();

    let (status, _, _) = send(
        fixture.app,
        Request::builder()
            .uri(format!("/api/files/{id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn admin_requires_a_bearer_token_and_fails_closed() {
    let fixture = fixture("admin-auth", 0, 8).await;
    let upload = || {
        Request::builder()
            .method("POST")
            .uri("/api/admin/uploads")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"title":"Guarded"}"#))
            .unwrap()
    };

    let (status, _, _) = send(fixture.app.clone(), upload()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let mut wrong = upload();
    wrong.headers_mut().insert(
        "authorization",
        "Bearer wrong-token-000000".parse().unwrap(),
    );
    let (status, _, _) = send(fixture.app.clone(), wrong).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let mut right = upload();
    right.headers_mut().insert(
        "authorization",
        format!("Bearer {ADMIN_TOKEN}").parse().unwrap(),
    );
    let (status, _, _) = send(fixture.app, right).await;
    assert_eq!(status, StatusCode::CREATED);

    let disabled = fixture_with("admin-off", 0, 8, 1024, None).await;
    let (status, _, _) = send(
        disabled.app,
        admin_request(
            "POST",
            "/api/admin/uploads",
            Body::from(r#"{"title":"Off"}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn an_admin_password_is_an_alternative_credential() {
    let dir = temp_dir("admin-password");
    let mut config = config_with_upload(&dir, 8, 1024);
    config.admin_token = None;
    config.admin_password = Some("correct horse battery".to_string());
    let db = Database::open(&config.database_path, DbConfig::default()).expect("open");
    let storage = Arc::new(Storage::new(dir.join("storage"), 1024));
    storage.ensure_layout().await.expect("layout");
    let app = app(AppState::new(db, Arc::new(config), Arc::clone(&storage)));

    let request = |credential: &str| {
        Request::builder()
            .method("POST")
            .uri("/api/admin/uploads")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"title":"Password"}"#))
            .unwrap()
    };
    let (status, _, _) = send(app.clone(), request("wrong password")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(app, request("correct horse battery")).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[tokio::test]
async fn upload_validate_publish_serves_the_file() {
    let fixture = fixture("flow", 0, 8).await;
    let id = create_upload(fixture.app.clone(), "Flow").await;

    let (status, _, _) = send(
        fixture.app.clone(),
        admin_request(
            "PUT",
            &format!("/api/admin/uploads/{id}/content"),
            Body::from(PDF_BYTES),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let uri = format!("/api/files/{id}");
    let (status, _, _) = send(
        fixture.app.clone(),
        Request::builder().uri(&uri).body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "quarantined bytes leaked");

    let worker = lectern_worker::Worker::new(Arc::clone(&fixture.db), Arc::clone(&fixture.storage));
    let outcome = worker.tick().await.expect("tick").expect("job");
    assert!(outcome.error.is_none(), "{:?}", outcome.error);

    let (status, _, _) = send(
        fixture.app.clone(),
        admin_request(
            "POST",
            &format!("/api/admin/books/{id}/publish"),
            Body::empty(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _, body) = send(
        fixture.app.clone(),
        Request::builder().uri(&uri).body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, PDF_BYTES);

    let (status, _, _) = send(
        fixture.app.clone(),
        admin_request(
            "POST",
            &format!("/api/admin/books/{id}/unpublish"),
            Body::empty(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = get(fixture.app, &uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn oversized_upload_is_rejected_before_a_file_is_kept() {
    let fixture = fixture_with("oversize", 0, 8, 64, Some(ADMIN_TOKEN)).await;
    let id = create_upload(fixture.app.clone(), "Too big").await;

    let (status, _, _) = send(
        fixture.app,
        admin_request(
            "PUT",
            &format!("/api/admin/uploads/{id}/content"),
            Body::from(vec![b'x'; 512]),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    let book = lectern_core::BookId::new(id).expect("id");
    let info = fixture
        .db
        .file_info(book)
        .await
        .expect("info")
        .expect("row");
    let key = StorageKey::new(info.storage_key).expect("key");
    for path in [
        fixture.storage.quarantine_path(&key),
        fixture.storage.staging_path(&key),
    ] {
        assert_eq!(
            fixture.storage.size_of(&path).await.expect("stat"),
            None,
            "{path:?} was kept"
        );
    }
}

#[tokio::test]
async fn publishing_with_missing_bytes_stays_unpublished() {
    let fixture = fixture("missing-bytes", 0, 8).await;
    let id = create_upload(fixture.app.clone(), "No bytes").await;
    let book = lectern_core::BookId::new(id).expect("id");

    // Mark the row validated without ever writing the bytes; publication must fail rather
    // than expose a document whose file is missing.
    fixture.db.mark_file_validated(book).await.expect("mark");
    let (status, _, _) = send(
        fixture.app.clone(),
        admin_request(
            "POST",
            &format!("/api/admin/books/{id}/publish"),
            Body::empty(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);

    assert!(
        fixture
            .db
            .published_file(book)
            .await
            .expect("lookup")
            .is_none(),
        "a file row became servable without bytes"
    );
    let (status, _) = get(fixture.app, &format!("/api/books/{id}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn metadata_patch_applies_before_publication() {
    let fixture = fixture("metadata", 0, 8).await;
    let id = create_upload(fixture.app.clone(), "Old title").await;

    let (status, _, _) = send(
        fixture.app.clone(),
        admin_request(
            "PUT",
            &format!("/api/admin/uploads/{id}/content"),
            Body::from(PDF_BYTES),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let worker = lectern_worker::Worker::new(Arc::clone(&fixture.db), Arc::clone(&fixture.storage));
    assert!(worker
        .tick()
        .await
        .expect("tick")
        .expect("job")
        .error
        .is_none());

    let patch = Request::builder()
        .method("PATCH")
        .uri(format!("/api/admin/books/{id}"))
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .header("content-type", "application/json")
        .body(Body::from(r#"{"title":"New title"}"#))
        .unwrap();
    let (status, _, _) = send(fixture.app.clone(), patch).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _, _) = send(
        fixture.app.clone(),
        admin_request(
            "POST",
            &format!("/api/admin/books/{id}/publish"),
            Body::empty(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, body) = get(fixture.app, &format!("/api/books/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["title"], "New title");
}

#[tokio::test]
async fn admin_can_list_and_inspect_unpublished_books() {
    let fixture = fixture("admin-list", 0, 8).await;
    let id = create_upload(fixture.app.clone(), "Draft").await;

    let (status, _, _) = send(
        fixture.app.clone(),
        Request::builder()
            .uri("/api/admin/books")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, body) = send(
        fixture.app.clone(),
        admin_request("GET", "/api/admin/books?limit=10", Body::empty()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let page: Value = serde_json::from_slice(&body).expect("admin page");
    assert_eq!(page["items"][0]["id"].as_i64(), Some(id));
    assert_eq!(page["items"][0]["state"], "quarantined");

    let (status, _, body) = send(
        fixture.app.clone(),
        admin_request("GET", &format!("/api/admin/books/{id}"), Body::empty()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).expect("admin detail");
    assert_eq!(detail["id"].as_i64(), Some(id));
    assert_eq!(detail["state"], "quarantined");
    assert_eq!(detail["authors"], serde_json::json!([]));
    assert_eq!(detail["categories"], serde_json::json!([]));

    let (status, _) = get(fixture.app, &format!("/api/books/{id}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn admin_patch_replaces_authors_and_categories() {
    let fixture = fixture("admin-relations", 0, 8).await;
    let id = create_upload(fixture.app.clone(), "Draft").await;

    let (status, _, _) = send(
        fixture.app.clone(),
        admin_json_request(
            "PATCH",
            &format!("/api/admin/books/{id}"),
            Body::from(
                r#"{"title":"  Renamed  ","authors":["Grace Hopper","Ada Lovelace"],"categories":[{"slug":"computing","name":"Computing"}]}"#,
            ),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _, body) = send(
        fixture.app.clone(),
        admin_request("GET", &format!("/api/admin/books/{id}"), Body::empty()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).expect("admin detail");
    assert_eq!(detail["title"], "Renamed");
    assert_eq!(detail["authors"][0]["name"], "Grace Hopper");
    assert_eq!(detail["authors"][1]["name"], "Ada Lovelace");
    assert_eq!(detail["categories"][0]["slug"], "computing");

    let (status, _) = get(fixture.app, &format!("/api/books/{id}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn published_metadata_can_be_edited() {
    let fixture = fixture("admin-published-edit", 0, 8).await;
    let id = published_document(&fixture, PDF_BYTES).await;

    let (status, _, _) = send(
        fixture.app.clone(),
        admin_json_request(
            "PATCH",
            &format!("/api/admin/books/{id}"),
            Body::from(
                r#"{"title":"Corrected","authors":["Grace Hopper"],"categories":[{"slug":"history","name":"History"}]}"#,
            ),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, body) = get(fixture.app, &format!("/api/books/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["title"], "Corrected");
    assert_eq!(body["authors"].as_array().expect("authors").len(), 1);
    assert_eq!(body["authors"][0]["name"], "Grace Hopper");
    assert_eq!(body["categories"][0]["slug"], "history");
}
