//! HTTP-level tests: status codes, pagination contract and overload behaviour.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use lectern_api::{app, AppState};
use lectern_core::Config;
use lectern_database::{seed, Database, DbConfig};
use serde_json::Value;
use tower::ServiceExt;

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct Fixture {
    app: Router,
    _dir: PathBuf,
}

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lectern-api-{}-{tag}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn config_for(dir: &Path, max_catalogue: usize) -> Config {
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
    }
}

async fn fixture(tag: &str, books: usize, max_catalogue: usize) -> Fixture {
    let dir = temp_dir(tag);
    let config = config_for(&dir, max_catalogue);
    let db = Database::open(&config.database_path, DbConfig::default()).expect("open database");
    if books > 0 {
        db.insert_seed_batch(seed::generate(books, 0xA11CE))
            .await
            .expect("seed");
    }
    let state = AppState::new(db, Arc::new(config));
    Fixture {
        app: app(state),
        _dir: dir,
    }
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
    use lectern_core::StorageKey;
    use lectern_database::queries::{CategoryInput, NewBook};

    let fixture = fixture("hidden", 0, 8).await;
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
            storage_key: StorageKey::new("bk_hidden1")
                .expect("key")
                .as_str()
                .to_string(),
            volume: "primary".to_string(),
            sha256: "1".repeat(64),
            bytes: 10,
        })
        .await
        .expect("register");
    let state = AppState::new(db, Arc::new(config));
    let app = app(state);

    let uri = format!("/api/books/{}", id.get());
    let (status, _) = get(app, &uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let _ = CategoryInput {
        slug: "x".to_string(),
        name: "X".to_string(),
    };
    let _ = &fixture;
}
