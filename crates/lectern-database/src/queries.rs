//! Every SQL statement the application runs, in one place.
//!
//! Two rules hold for the whole module:
//!
//! 1. SQL is static text with bound parameters. Nothing is assembled from input, so the
//!    prepared statements can be reviewed and their plans captured (`N-8`).
//! 2. Reads return published documents only. Visibility is decided by the query, not by
//!    a filter applied afterwards that someone can forget (`P-9`).

use lectern_core::cursor::Cursor;
use lectern_core::ids::BookId;
use lectern_core::text::sort_title;
use rusqlite::{params, Connection, OptionalExtension, Row, Statement, ToSql};
use serde::Serialize;

use crate::error::DbError;

pub const SQL_CATALOGUE_FIRST: &str = "\
SELECT id, title, sort_title FROM books \
WHERE state = 'published' \
ORDER BY sort_title, id \
LIMIT ?1";

pub const SQL_CATALOGUE_NEXT: &str = "\
SELECT id, title, sort_title FROM books \
WHERE state = 'published' AND (sort_title, id) > (?1, ?2) \
ORDER BY sort_title, id \
LIMIT ?3";

pub const SQL_SEARCH_FIRST: &str = "\
SELECT id, title, sort_title FROM books \
WHERE state = 'published' AND sort_title >= ?1 AND sort_title < ?2 \
ORDER BY sort_title, id \
LIMIT ?3";

pub const SQL_SEARCH_NEXT: &str = "\
SELECT id, title, sort_title FROM books \
WHERE state = 'published' AND sort_title >= ?1 AND sort_title < ?2 \
  AND (sort_title, id) > (?3, ?4) \
ORDER BY sort_title, id \
LIMIT ?5";

pub const SQL_ADMIN_BOOKS_FIRST: &str = "\
SELECT id, title, sort_title, state, updated_at FROM books \
ORDER BY sort_title, id \
LIMIT ?1";

pub const SQL_ADMIN_BOOKS_NEXT: &str = "\
SELECT id, title, sort_title, state, updated_at FROM books \
WHERE (sort_title, id) > (?1, ?2) \
ORDER BY sort_title, id \
LIMIT ?3";

pub const SQL_ADMIN_BOOK_DETAIL: &str = "\
SELECT id, title, sort_title, subtitle, description, language, page_count, cover_key, state, published_at, created_at, updated_at \
FROM books WHERE id = ?1";

pub const SQL_BOOK_DETAIL: &str = "\
SELECT id, title, sort_title, subtitle, description, language, page_count, cover_key, published_at \
FROM books WHERE id = ?1 AND state = 'published'";

pub const SQL_BOOK_AUTHORS: &str = "\
SELECT a.id, a.name FROM authors a \
JOIN book_authors ba ON ba.author_id = a.id \
WHERE ba.book_id = ?1 ORDER BY ba.position, a.sort_name";

pub const SQL_BOOK_CATEGORIES: &str = "\
SELECT c.id, c.slug, c.name FROM categories c \
JOIN book_categories bc ON bc.category_id = c.id \
WHERE bc.book_id = ?1 ORDER BY c.slug";

pub const SQL_AUTHOR_BOOKS_FIRST: &str = "\
SELECT b.id, b.title, b.sort_title FROM book_authors ba \
JOIN books b ON b.id = ba.book_id \
WHERE ba.author_id = ?1 AND b.state = 'published' \
ORDER BY b.sort_title, b.id LIMIT ?2";

pub const SQL_AUTHOR_BOOKS_NEXT: &str = "\
SELECT b.id, b.title, b.sort_title FROM book_authors ba \
JOIN books b ON b.id = ba.book_id \
WHERE ba.author_id = ?1 AND b.state = 'published' AND (b.sort_title, b.id) > (?2, ?3) \
ORDER BY b.sort_title, b.id LIMIT ?4";

pub const SQL_CATEGORY_BOOKS_FIRST: &str = "\
SELECT b.id, b.title, b.sort_title FROM book_categories bc \
JOIN categories c ON c.id = bc.category_id \
JOIN books b ON b.id = bc.book_id \
WHERE c.slug = ?1 AND b.state = 'published' \
ORDER BY b.sort_title, b.id LIMIT ?2";

pub const SQL_CATEGORY_BOOKS_NEXT: &str = "\
SELECT b.id, b.title, b.sort_title FROM book_categories bc \
JOIN categories c ON c.id = bc.category_id \
JOIN books b ON b.id = bc.book_id \
WHERE c.slug = ?1 AND b.state = 'published' AND (b.sort_title, b.id) > (?2, ?3) \
ORDER BY b.sort_title, b.id LIMIT ?4";

#[derive(Debug, Clone, Serialize)]
pub struct BookSummary {
    pub id: i64,
    pub title: String,
    pub sort_title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminBookSummary {
    pub id: i64,
    pub title: String,
    pub sort_title: String,
    pub state: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthorRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryRef {
    pub id: i64,
    pub slug: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BookDetail {
    pub id: i64,
    pub title: String,
    pub sort_title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub page_count: Option<i64>,
    pub cover_key: Option<String>,
    pub published_at: Option<String>,
    pub authors: Vec<AuthorRef>,
    pub categories: Vec<CategoryRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminBookDetail {
    pub id: i64,
    pub title: String,
    pub sort_title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub page_count: Option<i64>,
    pub cover_key: Option<String>,
    pub state: String,
    pub published_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub authors: Vec<AuthorRef>,
    pub categories: Vec<CategoryRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// Present only when another page exists; encoding happens here so clients never see
    /// a cursor for an empty page.
    pub next_cursor: Option<String>,
}

/// Input for registering an upload. Nothing here is trusted to be a path: the storage key
/// is validated by `StorageKey` before it reaches this type.
#[derive(Debug, Clone)]
pub struct NewBook {
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub page_count: Option<i64>,
    pub authors: Vec<String>,
    pub categories: Vec<CategoryInput>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct CategoryInput {
    pub slug: String,
    pub name: String,
}

pub fn map_summary(row: &Row<'_>) -> rusqlite::Result<BookSummary> {
    Ok(BookSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        sort_title: row.get(2)?,
    })
}

fn collect(stmt: &mut Statement<'_>, params: &[&dyn ToSql]) -> Result<Vec<BookSummary>, DbError> {
    let rows = stmt.query_map(params, map_summary)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn map_admin_summary(row: &Row<'_>) -> rusqlite::Result<AdminBookSummary> {
    Ok(AdminBookSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        sort_title: row.get(2)?,
        state: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

fn collect_admin(
    stmt: &mut Statement<'_>,
    params: &[&dyn ToSql],
) -> Result<Vec<AdminBookSummary>, DbError> {
    let rows = stmt.query_map(params, map_admin_summary)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Turns an over-fetched row set into a page: the extra row decides whether a cursor
/// exists, which prevents the "empty final page" that afflicts naive pagination.
fn page_of(mut items: Vec<BookSummary>, limit: u32) -> Page<BookSummary> {
    let has_more = items.len() > limit as usize;
    if has_more {
        items.truncate(limit as usize);
    }
    let next_cursor = if has_more {
        items.last().and_then(|book| {
            BookId::new(book.id)
                .ok()
                .map(|id| Cursor::for_book(book.sort_title.clone(), id).encode())
        })
    } else {
        None
    };
    Page { items, next_cursor }
}

fn page_of_admin(mut items: Vec<AdminBookSummary>, limit: u32) -> Page<AdminBookSummary> {
    let has_more = items.len() > limit as usize;
    if has_more {
        items.truncate(limit as usize);
    }
    let next_cursor = if has_more {
        items.last().and_then(|book| {
            BookId::new(book.id)
                .ok()
                .map(|id| Cursor::for_book(book.sort_title.clone(), id).encode())
        })
    } else {
        None
    };
    Page { items, next_cursor }
}

pub fn catalogue_page(
    conn: &Connection,
    cursor: Option<&Cursor>,
    limit: u32,
) -> Result<Page<BookSummary>, DbError> {
    let fetch = i64::from(limit) + 1;
    let mut stmt = if cursor.is_some() {
        conn.prepare_cached(SQL_CATALOGUE_NEXT)?
    } else {
        conn.prepare_cached(SQL_CATALOGUE_FIRST)?
    };
    let items = match cursor {
        Some(c) => {
            let bound: &[&dyn ToSql] = &[&c.sort_title, &c.id, &fetch];
            collect(&mut stmt, bound)?
        }
        None => {
            let bound: &[&dyn ToSql] = &[&fetch];
            collect(&mut stmt, bound)?
        }
    };
    Ok(page_of(items, limit))
}

pub fn admin_books_page(
    conn: &Connection,
    cursor: Option<&Cursor>,
    limit: u32,
) -> Result<Page<AdminBookSummary>, DbError> {
    let fetch = i64::from(limit) + 1;
    let mut stmt = if cursor.is_some() {
        conn.prepare_cached(SQL_ADMIN_BOOKS_NEXT)?
    } else {
        conn.prepare_cached(SQL_ADMIN_BOOKS_FIRST)?
    };
    let items = match cursor {
        Some(c) => {
            let bound: &[&dyn ToSql] = &[&c.sort_title, &c.id, &fetch];
            collect_admin(&mut stmt, bound)?
        }
        None => {
            let bound: &[&dyn ToSql] = &[&fetch];
            collect_admin(&mut stmt, bound)?
        }
    };
    Ok(page_of_admin(items, limit))
}

pub fn search_page(
    conn: &Connection,
    prefix: &str,
    upper: &str,
    cursor: Option<&Cursor>,
    limit: u32,
) -> Result<Page<BookSummary>, DbError> {
    let fetch = i64::from(limit) + 1;
    let mut stmt = if cursor.is_some() {
        conn.prepare_cached(SQL_SEARCH_NEXT)?
    } else {
        conn.prepare_cached(SQL_SEARCH_FIRST)?
    };
    let items = match cursor {
        Some(c) => {
            let bound: &[&dyn ToSql] = &[&prefix, &upper, &c.sort_title, &c.id, &fetch];
            collect(&mut stmt, bound)?
        }
        None => {
            let bound: &[&dyn ToSql] = &[&prefix, &upper, &fetch];
            collect(&mut stmt, bound)?
        }
    };
    Ok(page_of(items, limit))
}

pub fn author_books(
    conn: &Connection,
    author_id: i64,
    cursor: Option<&Cursor>,
    limit: u32,
) -> Result<Page<BookSummary>, DbError> {
    let fetch = i64::from(limit) + 1;
    let mut stmt = if cursor.is_some() {
        conn.prepare_cached(SQL_AUTHOR_BOOKS_NEXT)?
    } else {
        conn.prepare_cached(SQL_AUTHOR_BOOKS_FIRST)?
    };
    let items = match cursor {
        Some(c) => {
            let bound: &[&dyn ToSql] = &[&author_id, &c.sort_title, &c.id, &fetch];
            collect(&mut stmt, bound)?
        }
        None => {
            let bound: &[&dyn ToSql] = &[&author_id, &fetch];
            collect(&mut stmt, bound)?
        }
    };
    Ok(page_of(items, limit))
}

pub fn category_books(
    conn: &Connection,
    slug: &str,
    cursor: Option<&Cursor>,
    limit: u32,
) -> Result<Page<BookSummary>, DbError> {
    let fetch = i64::from(limit) + 1;
    let mut stmt = if cursor.is_some() {
        conn.prepare_cached(SQL_CATEGORY_BOOKS_NEXT)?
    } else {
        conn.prepare_cached(SQL_CATEGORY_BOOKS_FIRST)?
    };
    let items = match cursor {
        Some(c) => {
            let bound: &[&dyn ToSql] = &[&slug, &c.sort_title, &c.id, &fetch];
            collect(&mut stmt, bound)?
        }
        None => {
            let bound: &[&dyn ToSql] = &[&slug, &fetch];
            collect(&mut stmt, bound)?
        }
    };
    Ok(page_of(items, limit))
}

pub fn admin_book_detail(
    conn: &Connection,
    id: BookId,
) -> Result<Option<AdminBookDetail>, DbError> {
    let mut stmt = conn.prepare_cached(SQL_ADMIN_BOOK_DETAIL)?;
    let detail = stmt
        .query_row(params![id.get()], |row| {
            Ok(AdminBookDetail {
                id: row.get(0)?,
                title: row.get(1)?,
                sort_title: row.get(2)?,
                subtitle: row.get(3)?,
                description: row.get(4)?,
                language: row.get(5)?,
                page_count: row.get(6)?,
                cover_key: row.get(7)?,
                state: row.get(8)?,
                published_at: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
                authors: Vec::new(),
                categories: Vec::new(),
            })
        })
        .optional()?;

    let Some(mut detail) = detail else {
        return Ok(None);
    };
    detail.authors = authors_for(conn, id)?;
    detail.categories = categories_for(conn, id)?;
    Ok(Some(detail))
}

pub fn book_detail(conn: &Connection, id: BookId) -> Result<Option<BookDetail>, DbError> {
    let mut stmt = conn.prepare_cached(SQL_BOOK_DETAIL)?;
    let detail = stmt
        .query_row(params![id.get()], |row| {
            Ok(BookDetail {
                id: row.get(0)?,
                title: row.get(1)?,
                sort_title: row.get(2)?,
                subtitle: row.get(3)?,
                description: row.get(4)?,
                language: row.get(5)?,
                page_count: row.get(6)?,
                cover_key: row.get(7)?,
                published_at: row.get(8)?,
                authors: Vec::new(),
                categories: Vec::new(),
            })
        })
        .optional()?;

    let Some(mut detail) = detail else {
        return Ok(None);
    };
    detail.authors = authors_for(conn, id)?;
    detail.categories = categories_for(conn, id)?;
    Ok(Some(detail))
}

fn authors_for(conn: &Connection, id: BookId) -> Result<Vec<AuthorRef>, DbError> {
    let mut stmt = conn.prepare_cached(SQL_BOOK_AUTHORS)?;
    let rows = stmt.query_map(params![id.get()], |row| {
        Ok(AuthorRef {
            id: row.get(0)?,
            name: row.get(1)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn categories_for(conn: &Connection, id: BookId) -> Result<Vec<CategoryRef>, DbError> {
    let mut stmt = conn.prepare_cached(SQL_BOOK_CATEGORIES)?;
    let rows = stmt.query_map(params![id.get()], |row| {
        Ok(CategoryRef {
            id: row.get(0)?,
            slug: row.get(1)?,
            name: row.get(2)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub(crate) fn ensure_author(conn: &Connection, name: &str) -> Result<i64, DbError> {
    conn.execute(
        "INSERT OR IGNORE INTO authors (name, sort_name) VALUES (?1, ?2)",
        params![name, sort_title(name)],
    )?;
    let id = conn.query_row("SELECT id FROM authors WHERE name = ?1", [name], |row| {
        row.get(0)
    })?;
    Ok(id)
}

pub(crate) fn ensure_category(conn: &Connection, slug: &str, name: &str) -> Result<i64, DbError> {
    conn.execute(
        "INSERT OR IGNORE INTO categories (slug, name) VALUES (?1, ?2)",
        params![slug, name],
    )?;
    let id = conn.query_row("SELECT id FROM categories WHERE slug = ?1", [slug], |row| {
        row.get(0)
    })?;
    Ok(id)
}

/// Registers an upload as `quarantined`: metadata exists, nothing is public (`P-9`).
/// The storage key is generated here from the row id, never supplied by a client.
pub fn insert_upload(conn: &mut Connection, book: &NewBook) -> Result<BookId, DbError> {
    let tx = conn.transaction()?;

    let id: i64 = {
        tx.execute(
            "INSERT INTO books (title, sort_title, subtitle, description, language, page_count, state, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'quarantined',
                     strftime('%Y-%m-%dT%H:%M:%fZ','now'),
                     strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![
                book.title,
                sort_title(&book.title),
                book.subtitle,
                book.description,
                book.language,
                book.page_count
            ],
        )?;
        tx.last_insert_rowid()
    };

    for (position, name) in book.authors.iter().enumerate() {
        let author_id = ensure_author(&tx, name)?;
        let position = i64::try_from(position).unwrap_or(i64::MAX);
        tx.execute(
            "INSERT OR IGNORE INTO book_authors (book_id, author_id, position) VALUES (?1, ?2, ?3)",
            params![id, author_id, position],
        )?;
    }

    for category in &book.categories {
        let category_id = ensure_category(&tx, &category.slug, &category.name)?;
        tx.execute(
            "INSERT OR IGNORE INTO book_categories (book_id, category_id) VALUES (?1, ?2)",
            params![id, category_id],
        )?;
    }

    let key = format!("bk_{id:016x}");
    tx.execute(
        "INSERT INTO files (book_id, storage_key, volume, sha256, bytes, state, created_at)
         VALUES (?1, ?2, 'primary', '', 0, 'quarantined', strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        params![id, key],
    )?;

    tx.execute(
        "INSERT INTO jobs (book_id, state, created_at)
         VALUES (?1, 'pending', strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        [id],
    )?;

    tx.execute(
        "INSERT INTO audit_log (at, actor, action, book_id, detail)
         VALUES (strftime('%Y-%m-%dT%H:%M:%fZ','now'), 'system', 'register_upload', ?1, ?2)",
        params![id, key],
    )?;

    tx.commit()?;
    BookId::new(id).map_err(|_| DbError::InvalidTransition(id))
}

pub fn mark_file_validated(conn: &mut Connection, id: BookId) -> Result<(), DbError> {
    let changed = conn.execute(
        "UPDATE files SET state = 'validated' WHERE book_id = ?1 AND state = 'quarantined'",
        [id.get()],
    )?;
    if changed == 0 {
        return Err(DbError::InvalidTransition(id.get()));
    }
    Ok(())
}

/// Publication is a single transaction over three tables, so a crash cannot leave a book
/// visible with an unpublished file (`S-11`).
pub fn publish(conn: &mut Connection, id: BookId) -> Result<(), DbError> {
    let tx = conn.transaction()?;

    let file_state: Option<String> = tx
        .query_row(
            "SELECT state FROM files WHERE book_id = ?1",
            [id.get()],
            |row| row.get(0),
        )
        .optional()?;
    if file_state.as_deref() != Some("validated") {
        return Err(DbError::InvalidTransition(id.get()));
    }

    let updated = tx.execute(
        "UPDATE books
            SET state = 'published',
                published_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'),
                updated_at   = strftime('%Y-%m-%dT%H:%M:%fZ','now')
          WHERE id = ?1 AND state IN ('quarantined', 'draft', 'unpublished')",
        [id.get()],
    )?;
    if updated != 1 {
        return Err(DbError::NotFound(id.get()));
    }

    tx.execute(
        "UPDATE files SET state = 'published' WHERE book_id = ?1",
        [id.get()],
    )?;
    tx.execute(
        "INSERT INTO audit_log (at, actor, action, book_id, detail)
         VALUES (strftime('%Y-%m-%dT%H:%M:%fZ','now'), 'admin', 'publish', ?1, NULL)",
        [id.get()],
    )?;

    tx.commit()?;
    Ok(())
}

pub fn unpublish(conn: &mut Connection, id: BookId) -> Result<(), DbError> {
    let tx = conn.transaction()?;
    let updated = tx.execute(
        "UPDATE books SET state = 'unpublished',
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
          WHERE id = ?1 AND state = 'published'",
        [id.get()],
    )?;
    if updated != 1 {
        return Err(DbError::NotFound(id.get()));
    }
    tx.execute(
        "UPDATE files SET state = 'validated' WHERE book_id = ?1",
        [id.get()],
    )?;
    tx.execute(
        "INSERT INTO audit_log (at, actor, action, book_id, detail)
         VALUES (strftime('%Y-%m-%dT%H:%M:%fZ','now'), 'admin', 'unpublish', ?1, NULL)",
        [id.get()],
    )?;
    tx.commit()?;
    Ok(())
}

/// Shared by the seed harness. Kept here so the insert shape matches the real one.
pub(crate) fn insert_published_row(
    conn: &Connection,
    title: &str,
    author: &str,
    category: &(String, String),
    page_count: i64,
    bytes: i64,
) -> Result<i64, DbError> {
    conn.execute(
        "INSERT INTO books (title, sort_title, state, page_count, created_at, updated_at, published_at)
         VALUES (?1, ?2, 'published', ?3,
                 strftime('%Y-%m-%dT%H:%M:%fZ','now'),
                 strftime('%Y-%m-%dT%H:%M:%fZ','now'),
                 strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        params![title, sort_title(title), page_count],
    )?;
    let id = conn.last_insert_rowid();

    let author_id = ensure_author(conn, author)?;
    conn.execute(
        "INSERT OR IGNORE INTO book_authors (book_id, author_id, position) VALUES (?1, ?2, 0)",
        params![id, author_id],
    )?;

    let category_id = ensure_category(conn, &category.0, &category.1)?;
    conn.execute(
        "INSERT OR IGNORE INTO book_categories (book_id, category_id) VALUES (?1, ?2)",
        params![id, category_id],
    )?;

    let storage_key = format!("bk_{id:08}");
    let sha256 = format!("{id:064x}");
    conn.execute(
        "INSERT INTO files (book_id, storage_key, volume, sha256, bytes, state, created_at)
         VALUES (?1, ?2, 'primary', ?3, ?4, 'published', strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        params![id, storage_key, sha256, bytes],
    )?;

    Ok(id)
}

/// Journal mode, for readiness diagnostics and the WAL test (`O-6`).
pub fn journal_mode(conn: &Connection) -> Result<String, DbError> {
    let mode = conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
    Ok(mode)
}

/// A file row as delivery and publication need it. `sha256` is empty until validation.
#[derive(Debug, Clone, Serialize)]
pub struct FileInfo {
    pub book_id: i64,
    pub storage_key: String,
    pub volume: String,
    pub sha256: String,
    pub bytes: i64,
    pub state: String,
}

fn map_file(row: &Row<'_>) -> rusqlite::Result<FileInfo> {
    Ok(FileInfo {
        book_id: row.get(0)?,
        storage_key: row.get(1)?,
        volume: row.get(2)?,
        sha256: row.get(3)?,
        bytes: row.get(4)?,
        state: row.get(5)?,
    })
}

pub fn file_info(conn: &Connection, id: BookId) -> Result<Option<FileInfo>, DbError> {
    let mut stmt = conn.prepare_cached(
        "SELECT book_id, storage_key, volume, sha256, bytes, state
           FROM files WHERE book_id = ?1",
    )?;
    Ok(stmt.query_row([id.get()], map_file).optional()?)
}

/// Every published artefact, for backup manifests. Ordered by book id so a manifest diff
/// stays readable.
pub fn published_files(conn: &Connection) -> Result<Vec<FileInfo>, DbError> {
    let mut stmt = conn.prepare_cached(
        "SELECT book_id, storage_key, volume, sha256, bytes, state
           FROM files WHERE state = 'published' ORDER BY book_id",
    )?;
    let rows = stmt.query_map([], map_file)?;
    let mut files = Vec::new();
    for row in rows {
        files.push(row?);
    }
    Ok(files)
}

/// Only a published file may be served, which is what keeps quarantined bytes private.
pub fn published_file(conn: &Connection, id: BookId) -> Result<Option<FileInfo>, DbError> {
    let mut stmt = conn.prepare_cached(
        "SELECT book_id, storage_key, volume, sha256, bytes, state
           FROM files WHERE book_id = ?1 AND state = 'published'",
    )?;
    Ok(stmt.query_row([id.get()], map_file).optional()?)
}

/// Records the byte count of a completed upload and queues validation.
/// Re-uploading a quarantined file is allowed and re-queues it.
pub fn set_file_bytes(conn: &mut Connection, id: BookId, bytes: i64) -> Result<(), DbError> {
    let tx = conn.transaction()?;
    let changed = tx.execute(
        "UPDATE files SET bytes = ?2, sha256 = '' WHERE book_id = ?1 AND state = 'quarantined'",
        params![id.get(), bytes],
    )?;
    if changed != 1 {
        return Err(DbError::InvalidTransition(id.get()));
    }
    tx.execute(
        "INSERT INTO jobs (book_id, state, created_at)
         SELECT ?1, 'pending', strftime('%Y-%m-%dT%H:%M:%fZ','now')
          WHERE NOT EXISTS (SELECT 1 FROM jobs WHERE book_id = ?1 AND state IN ('pending','running'))",
        [id.get()],
    )?;
    tx.commit()?;
    Ok(())
}

/// The worker's verdict. Checksum and byte count are those actually read from disk.
pub fn mark_file_verified(
    conn: &mut Connection,
    id: BookId,
    sha256: &str,
    bytes: i64,
) -> Result<(), DbError> {
    let changed = conn.execute(
        "UPDATE files SET sha256 = ?2, bytes = ?3, state = 'validated'
          WHERE book_id = ?1 AND state = 'quarantined'",
        params![id.get(), sha256, bytes],
    )?;
    if changed != 1 {
        return Err(DbError::InvalidTransition(id.get()));
    }
    Ok(())
}

/// One queued job. The id is the queue row, not the document.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Job {
    pub id: i64,
    pub book_id: i64,
}

/// Claims the oldest pending job, or `None` when the queue is empty. The claim and the
/// state change happen in one transaction so two workers cannot take the same row.
pub fn claim_job(conn: &mut Connection) -> Result<Option<Job>, DbError> {
    let tx = conn.transaction()?;
    let job: Option<Job> = tx
        .query_row(
            "SELECT id, book_id FROM jobs WHERE state = 'pending' ORDER BY id LIMIT 1",
            [],
            |row| {
                Ok(Job {
                    id: row.get(0)?,
                    book_id: row.get(1)?,
                })
            },
        )
        .optional()?;
    if let Some(job) = job {
        tx.execute(
            "UPDATE jobs SET state = 'running', attempts = attempts + 1,
                    started_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
              WHERE id = ?1 AND state = 'pending'",
            [job.id],
        )?;
    }
    tx.commit()?;
    Ok(job)
}

/// Marks a claimed job done or failed. A vanished job is reported, not ignored.
pub fn finish_job(conn: &mut Connection, job_id: i64, error: Option<&str>) -> Result<(), DbError> {
    let changed = match error {
        Some(message) => conn.execute(
            "UPDATE jobs SET state = 'failed', error = ?2,
                    finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
              WHERE id = ?1 AND state = 'running'",
            params![job_id, message],
        )?,
        None => conn.execute(
            "UPDATE jobs SET state = 'done', error = NULL,
                    finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
              WHERE id = ?1 AND state = 'running'",
            [job_id],
        )?,
    };
    if changed != 1 {
        return Err(DbError::InvalidTransition(job_id));
    }
    Ok(())
}

/// Returns jobs abandoned by a killed worker to the queue. Called once at worker start.
pub fn requeue_running(conn: &mut Connection) -> Result<usize, DbError> {
    Ok(conn.execute(
        "UPDATE jobs SET state = 'pending', started_at = NULL WHERE state = 'running'",
        [],
    )?)
}

/// Metadata changes from the admin surface. `None` means "leave unchanged"; a title also
/// recomputes the keyset sort key, so pagination stays consistent. Author and category
/// lists replace the current relations when present.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct MetadataPatch {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub page_count: Option<i64>,
    pub authors: Option<Vec<String>>,
    pub categories: Option<Vec<CategoryInput>>,
}

pub fn update_metadata(
    conn: &mut Connection,
    id: BookId,
    patch: &MetadataPatch,
) -> Result<(), DbError> {
    let sort = patch.title.as_deref().map(sort_title);
    let tx = conn.transaction()?;
    let changed = tx.execute(
        "UPDATE books SET
             title      = COALESCE(?2, title),
             sort_title = COALESCE(?3, sort_title),
             subtitle   = COALESCE(?4, subtitle),
             description = COALESCE(?5, description),
             language   = COALESCE(?6, language),
             page_count = COALESCE(?7, page_count),
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
          WHERE id = ?1",
        params![
            id.get(),
            patch.title,
            sort,
            patch.subtitle,
            patch.description,
            patch.language,
            patch.page_count
        ],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound(id.get()));
    }

    if let Some(authors) = &patch.authors {
        tx.execute("DELETE FROM book_authors WHERE book_id = ?1", [id.get()])?;
        for (position, name) in authors.iter().enumerate() {
            let author_id = ensure_author(&tx, name)?;
            let position = i64::try_from(position).unwrap_or(i64::MAX);
            tx.execute(
                "INSERT OR IGNORE INTO book_authors (book_id, author_id, position) VALUES (?1, ?2, ?3)",
                params![id.get(), author_id, position],
            )?;
        }
    }

    if let Some(categories) = &patch.categories {
        tx.execute("DELETE FROM book_categories WHERE book_id = ?1", [id.get()])?;
        for category in categories {
            let category_id = ensure_category(&tx, &category.slug, &category.name)?;
            tx.execute(
                "INSERT OR IGNORE INTO book_categories (book_id, category_id) VALUES (?1, ?2)",
                params![id.get(), category_id],
            )?;
        }
    }

    tx.execute(
        "INSERT INTO audit_log (at, actor, action, book_id, detail)
         VALUES (strftime('%Y-%m-%dT%H:%M:%fZ','now'), 'admin', 'update_metadata', ?1, NULL)",
        [id.get()],
    )?;
    tx.commit()?;
    Ok(())
}
