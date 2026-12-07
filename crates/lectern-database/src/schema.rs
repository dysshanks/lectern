//! Schema and migrations.
//!
//! Migrations are static SQL applied inside a transaction and recorded in
//! `schema_migrations`. They run once, in the writer thread, before the server binds a
//! port, so a half-migrated database can never serve traffic.

use rusqlite::Connection;

use crate::error::DbError;

pub const MIGRATIONS: &[(u32, &str)] = &[(1, MIGRATION_001), (2, MIGRATION_002)];

/// Publication state lives on the book, and the file that backs it, so "published" is a
/// property of a validated artefact rather than a label someone set (`S-11`).
const MIGRATION_001: &str = r#"
CREATE TABLE books (
    id           INTEGER PRIMARY KEY,
    title        TEXT    NOT NULL,
    sort_title   TEXT    NOT NULL,
    subtitle     TEXT,
    description  TEXT,
    language     TEXT,
    page_count   INTEGER,
    cover_key    TEXT,
    state        TEXT    NOT NULL CHECK (state IN ('draft','quarantined','published','unpublished')),
    created_at   TEXT    NOT NULL,
    updated_at   TEXT    NOT NULL,
    published_at TEXT
);
CREATE INDEX idx_books_keyset ON books(state, sort_title, id);
CREATE INDEX idx_books_state_updated ON books(state, updated_at);

CREATE TABLE authors (
    id        INTEGER PRIMARY KEY,
    name      TEXT    NOT NULL UNIQUE,
    sort_name TEXT    NOT NULL
);
CREATE INDEX idx_authors_sort ON authors(sort_name, id);

CREATE TABLE book_authors (
    book_id   INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    author_id INTEGER NOT NULL REFERENCES authors(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (book_id, author_id)
);
CREATE INDEX idx_book_authors_author ON book_authors(author_id, book_id);

CREATE TABLE categories (
    id   INTEGER PRIMARY KEY,
    slug TEXT    NOT NULL UNIQUE,
    name TEXT    NOT NULL
);
CREATE INDEX idx_categories_slug ON categories(slug);

CREATE TABLE book_categories (
    book_id     INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    PRIMARY KEY (book_id, category_id)
);
CREATE INDEX idx_book_categories_category ON book_categories(category_id, book_id);

CREATE TABLE collections (
    id          INTEGER PRIMARY KEY,
    slug        TEXT    NOT NULL UNIQUE,
    name        TEXT    NOT NULL,
    description TEXT
);

CREATE TABLE collection_books (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    book_id       INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    position      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (collection_id, book_id)
);

CREATE TABLE files (
    id          INTEGER PRIMARY KEY,
    book_id     INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    storage_key TEXT    NOT NULL UNIQUE,
    volume      TEXT    NOT NULL,
    sha256      TEXT    NOT NULL,
    bytes       INTEGER NOT NULL,
    state       TEXT    NOT NULL CHECK (state IN ('quarantined','validated','published')),
    created_at  TEXT    NOT NULL
);
CREATE INDEX idx_files_book ON files(book_id);

CREATE TABLE audit_log (
    id      INTEGER PRIMARY KEY,
    at      TEXT NOT NULL,
    actor   TEXT NOT NULL,
    action  TEXT NOT NULL,
    book_id INTEGER,
    detail  TEXT
);
CREATE INDEX idx_audit_book ON audit_log(book_id, at);
"#;

/// Upload validation queue. The partial unique index keeps at most one open job per
/// document, so a retried upload cannot start two workers on the same file.
const MIGRATION_002: &str = r#"
CREATE TABLE jobs (
    id          INTEGER PRIMARY KEY,
    book_id     INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    state       TEXT    NOT NULL CHECK (state IN ('pending','running','done','failed')),
    attempts    INTEGER NOT NULL DEFAULT 0,
    error       TEXT,
    created_at  TEXT    NOT NULL,
    started_at  TEXT,
    finished_at TEXT
);
CREATE INDEX idx_jobs_state ON jobs(state, id);
CREATE UNIQUE INDEX idx_jobs_book_open ON jobs(book_id) WHERE state IN ('pending','running');
"#;

/// Applies every migration that has not run yet. Idempotent.
pub fn apply(conn: &mut Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
             version    INTEGER PRIMARY KEY,
             applied_at TEXT NOT NULL
         );",
    )?;

    let applied: Vec<u32> = {
        let mut stmt = conn.prepare("SELECT version FROM schema_migrations ORDER BY version")?;
        let rows = stmt.query_map([], |row| row.get::<_, i64>(0))?;
        let mut versions = Vec::new();
        for row in rows {
            let version = row?;
            versions.push(u32::try_from(version).unwrap_or(u32::MAX));
        }
        versions
    };

    for (version, sql) in MIGRATIONS {
        if applied.contains(version) {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql).map_err(|source| DbError::Migration {
            version: *version,
            source,
        })?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at)
             VALUES (?1, strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            [version],
        )?;
        tx.commit()?;
    }
    Ok(())
}
