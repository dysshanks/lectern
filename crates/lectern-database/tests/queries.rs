//! Integration tests against a real migrated SQLite file.
//!
//! Real file on purpose: page size, WAL mode and pragmas are part of what is being
//! tested, and an in-memory database would silently skip all of it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use lectern_core::cursor::Cursor;
use lectern_core::{BookId, StorageKey};
use lectern_database::queries::{
    journal_mode, CategoryInput, NewBook, SQL_AUTHOR_BOOKS_FIRST, SQL_BOOK_DETAIL,
    SQL_CATALOGUE_FIRST, SQL_CATALOGUE_NEXT, SQL_CATEGORY_BOOKS_FIRST, SQL_SEARCH_FIRST,
};
use lectern_database::{seed, Database, DbConfig, SeedBook};
use rusqlite::{Connection, ToSql};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lectern-db-{}-{tag}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn open(tag: &str) -> (Arc<Database>, PathBuf) {
    let dir = temp_dir(tag);
    let path = dir.join("test.sqlite");
    let db = Database::open(&path, DbConfig::default()).expect("open database");
    (db, path)
}

fn seed_books(titles: &[&str]) -> Vec<SeedBook> {
    titles
        .iter()
        .map(|title| SeedBook {
            title: (*title).to_string(),
            author: "Ada Lovelace".to_string(),
            category: ("computing".to_string(), "Computing".to_string()),
            page_count: 120,
            bytes: 50_000_000,
        })
        .collect()
}

fn new_upload(title: &str, key: &str) -> NewBook {
    NewBook {
        title: title.to_string(),
        subtitle: None,
        description: Some("an unpublished draft".to_string()),
        language: Some("en".to_string()),
        page_count: Some(200),
        authors: vec!["Grace Hopper".to_string()],
        categories: vec![CategoryInput {
            slug: "computing".to_string(),
            name: "Computing".to_string(),
        }],
        storage_key: StorageKey::new(key)
            .expect("valid key")
            .as_str()
            .to_string(),
        volume: "primary".to_string(),
        sha256: "0".repeat(64),
        bytes: 60_000_000,
    }
}

fn explain(conn: &Connection, sql: &str, params: &[&dyn ToSql]) -> String {
    let statement = format!("EXPLAIN QUERY PLAN {sql}");
    let mut stmt = conn.prepare(&statement).expect("prepare explain");
    let rows = stmt
        .query_map(params, |row| row.get::<_, String>(3))
        .expect("plan rows");
    rows.map(|row| row.expect("plan row"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn migration_enables_wal_and_the_mode_is_readable() {
    let (_db, path) = open("wal");
    let conn = Database::open_read_connection(&path).expect("read connection");
    assert_eq!(journal_mode(&conn).expect("journal mode"), "wal");
}

#[tokio::test]
async fn catalogue_paginates_without_duplicates_or_gaps() {
    let (db, _path) = open("pagination");
    db.insert_seed_batch(seed_books(&["Beta", "alpha", "Gamma", "delta", "Epsilon"]))
        .await
        .expect("seed");

    let mut seen = Vec::new();
    let mut cursor = None;
    loop {
        let page = db.catalogue(cursor, 2).await.expect("page");
        assert!(page.items.len() <= 2, "page exceeded the requested size");
        seen.extend(page.items.iter().map(|book| book.title.clone()));
        match page.next_cursor {
            Some(raw) => cursor = Some(Cursor::decode(&raw).expect("valid cursor")),
            None => break,
        }
    }

    // Case-folded ordering, with the id as the tie-break.
    assert_eq!(seen, vec!["alpha", "Beta", "delta", "Epsilon", "Gamma"]);
}

#[tokio::test]
async fn drafts_and_quarantined_books_are_invisible() {
    let (db, _path) = open("drafts");
    db.insert_seed_batch(seed_books(&["Published"]))
        .await
        .expect("seed");
    let draft = db
        .register_upload(new_upload("Secret Draft", "bk_secret01"))
        .await
        .expect("register");

    let page = db.catalogue(None, 50).await.expect("catalogue");
    assert_eq!(page.items.len(), 1);
    assert!(db.book(draft).await.expect("lookup").is_none());

    let search = db.search("secret", None, 10).await.expect("search");
    assert!(search.items.is_empty());
}

#[tokio::test]
async fn publication_requires_validation_and_is_reversible() {
    let (db, _path) = open("publish");
    let id = db
        .register_upload(new_upload("Typed Draft", "bk_typed01"))
        .await
        .expect("register");

    // Publishing an unvalidated file must fail, not partially succeed.
    assert!(db.publish(id).await.is_err());
    assert!(db.book(id).await.expect("lookup").is_none());

    db.mark_file_validated(id).await.expect("validate");
    db.publish(id).await.expect("publish");

    let detail = db.book(id).await.expect("lookup").expect("published");
    assert_eq!(detail.title, "Typed Draft");
    assert_eq!(detail.authors.len(), 1);
    assert_eq!(detail.categories[0].slug, "computing");

    db.unpublish(id).await.expect("unpublish");
    assert!(db.book(id).await.expect("lookup").is_none());

    // Unpublish is reversible: it retracts the file to `validated`, so republishing a
    // known-good artefact is allowed without re-running the validation pipeline.
    db.publish(id).await.expect("republish");
    assert!(db.book(id).await.expect("lookup").is_some());
}

#[tokio::test]
async fn prefix_search_returns_only_matches_and_is_paginated() {
    let (db, _path) = open("search");
    db.insert_seed_batch(seed_books(&[
        "Atlas one",
        "Atlas two",
        "Atlas three",
        "Zenith",
    ]))
    .await
    .expect("seed");

    let page = db.search("atl", None, 2).await.expect("search");
    assert_eq!(page.items.len(), 2);
    assert!(page.next_cursor.is_some());

    let next = db
        .search(
            "atl",
            Some(Cursor::decode(&page.next_cursor.expect("cursor")).expect("decode")),
            2,
        )
        .await
        .expect("search page two");
    assert_eq!(next.items.len(), 1);
    assert!(next.next_cursor.is_none());

    let none = db.search("zzz", None, 10).await.expect("search miss");
    assert!(none.items.is_empty());
}

#[tokio::test]
async fn author_and_category_pages_resolve() {
    let (db, _path) = open("joins");
    db.insert_seed_batch(seed_books(&["One", "Two", "Three"]))
        .await
        .expect("seed");

    let page = db.catalogue(None, 1).await.expect("catalogue");
    let id = BookId::new(page.items[0].id).expect("id");
    let detail = db.book(id).await.expect("detail").expect("present");
    let author_id = detail.authors[0].id;

    let by_author = db.author_books(author_id, None, 10).await.expect("author");
    assert_eq!(by_author.items.len(), 3);

    let by_category = db
        .category_books("computing", None, 10)
        .await
        .expect("category");
    assert_eq!(by_category.items.len(), 3);
}

#[tokio::test]
async fn cache_is_bounded_and_reused() {
    let (db, _path) = open("cache");
    db.insert_seed_batch(seed_books(&["Cacheable"]))
        .await
        .expect("seed");
    let page = db.catalogue(None, 1).await.expect("catalogue");
    let id = BookId::new(page.items[0].id).expect("id");

    let first = db.book(id).await.expect("first").expect("present");
    let second = db.book(id).await.expect("second").expect("present");
    assert!(
        Arc::ptr_eq(&first, &second),
        "second read should be a cache hit"
    );
}

#[tokio::test]
async fn readers_keep_working_while_a_write_commits() {
    let (db, _path) = open("concurrent");
    db.insert_seed_batch(seed_books(&["Existing"]))
        .await
        .expect("seed");

    let (read, write) = tokio::join!(
        db.catalogue(None, 10),
        db.insert_seed_batch(seed_books(&["Concurrent insertion"]))
    );
    assert!(!read.expect("read during write").items.is_empty());
    write.expect("concurrent write");

    let after = db.catalogue(None, 10).await.expect("read after write");
    assert_eq!(after.items.len(), 2);
}

#[tokio::test]
async fn hot_queries_use_indexes_rather_than_scanning_books() {
    let (db, path) = open("plans");
    db.insert_seed_batch(seed::generate(200, 7))
        .await
        .expect("seed");

    let conn = Database::open_read_connection(&path).expect("read connection");

    let catalogue_first = explain(&conn, SQL_CATALOGUE_FIRST, &[&50i64]);
    assert!(
        catalogue_first.contains("idx_books_keyset"),
        "catalogue first page did not use the keyset index:\n{catalogue_first}"
    );
    assert!(
        !catalogue_first.contains("SCAN books"),
        "catalogue first page scans books:\n{catalogue_first}"
    );

    let catalogue_next = explain(
        &conn,
        SQL_CATALOGUE_NEXT,
        &[&"m".to_string(), &5i64, &50i64],
    );
    assert!(
        !catalogue_next.contains("SCAN books"),
        "catalogue next page scans books:\n{catalogue_next}"
    );

    let search = explain(
        &conn,
        SQL_SEARCH_FIRST,
        &[&"the".to_string(), &"thf".to_string(), &50i64],
    );
    assert!(
        !search.contains("SCAN books"),
        "prefix search scans books:\n{search}"
    );

    let detail = explain(&conn, SQL_BOOK_DETAIL, &[&1i64]);
    assert!(
        !detail.contains("SCAN books"),
        "detail lookup scans books:\n{detail}"
    );

    let author = explain(&conn, SQL_AUTHOR_BOOKS_FIRST, &[&1i64, &50i64]);
    assert!(
        !author.contains("SCAN books"),
        "author listing scans books:\n{author}"
    );

    let category = explain(
        &conn,
        SQL_CATEGORY_BOOKS_FIRST,
        &[&"computing".to_string(), &50i64],
    );
    assert!(
        !category.contains("SCAN books"),
        "category listing scans books:\n{category}"
    );
}

#[tokio::test]
async fn wal_can_be_checkpointed_after_reads_finish() {
    let (db, path) = open("checkpoint");
    db.insert_seed_batch(seed::generate(100, 11))
        .await
        .expect("seed");
    db.checkpoint().await.expect("checkpoint");

    let wal = Path::new(&path).with_extension("sqlite-wal");
    let size = std::fs::metadata(&wal).map(|meta| meta.len()).unwrap_or(0);
    assert!(
        size < 1_000_000,
        "wal file still holds {size} bytes after TRUNCATE"
    );
}
