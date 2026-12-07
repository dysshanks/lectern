//! SQLite catalogue access.
//!
//! Shape of the crate, and why:
//!
//! - **One writer thread.** SQLite permits a single writer; serialising it in one place
//!   makes that explicit instead of discovering it through `SQLITE_BUSY` (`S-13`).
//! - **Bounded read pool.** Readers never contend on a mutex-held connection; the pool is
//!   capped so the connection count cannot grow with traffic (`N-10`).
//! - **Keyset pagination.** No `OFFSET` on any catalogue path (`N-8`).
//! - **Bounded cache** for immutable published details, with an explicit capacity (`N-4`).
//!
//! All SQL is static text with bound parameters, which keeps `EXPLAIN QUERY PLAN`
//! reviewable and rules out injection through query assembly (`L009`).

#![forbid(unsafe_code)]

pub mod cache;
pub mod error;
pub mod pool;
pub mod queries;
pub mod schema;
pub mod seed;
pub mod writer;

use std::path::Path;
use std::sync::Arc;

pub use cache::BookCache;
pub use error::DbError;
pub use queries::{BookDetail, BookSummary, Page};
pub use seed::SeedBook;

use pool::ReadPool;
use writer::Writer;

/// Database tuning that is independent of HTTP configuration.
#[derive(Debug, Clone)]
pub struct DbConfig {
    pub read_connections: usize,
    pub writer_queue: usize,
    pub cache_capacity: usize,
}

impl Default for DbConfig {
    fn default() -> Self {
        Self {
            read_connections: 8,
            writer_queue: 64,
            cache_capacity: 2048,
        }
    }
}

pub struct Database {
    read: Arc<ReadPool>,
    write: Writer,
    cache: Arc<BookCache>,
}

impl Database {
    /// Opens (and migrates) the database. Blocking: called once at startup, before the
    /// server accepts connections.
    pub fn open(path: &Path, config: DbConfig) -> Result<Arc<Self>, DbError> {
        // Directory creation belongs to the caller (CLI/tests): this crate performs no
        // blocking filesystem work on behalf of a request (L013).
        let write = Writer::spawn(
            path.to_path_buf(),
            config.writer_queue,
            config.read_connections,
        )?;
        let read = ReadPool::new(path.to_path_buf(), config.read_connections)?;
        Ok(Arc::new(Self {
            read,
            write,
            cache: BookCache::new(config.cache_capacity),
        }))
    }

    /// Cheap liveness probe for the readiness endpoint.
    pub async fn health(&self) -> Result<(), DbError> {
        let read = Arc::clone(&self.read);
        read.read(|conn| {
            conn.query_row("SELECT 1", [], |_| Ok(()))?;
            Ok(())
        })
        .await
    }

    pub async fn catalogue(
        &self,
        cursor: Option<lectern_core::Cursor>,
        limit: u32,
    ) -> Result<Page<BookSummary>, DbError> {
        let read = Arc::clone(&self.read);
        read.read(move |conn| queries::catalogue_page(conn, cursor.as_ref(), limit))
            .await
    }

    pub async fn search(
        &self,
        prefix: &str,
        cursor: Option<lectern_core::Cursor>,
        limit: u32,
    ) -> Result<Page<BookSummary>, DbError> {
        let normalized = lectern_core::text::sort_title(prefix);
        let upper = lectern_core::text::prefix_upper(&normalized);
        let read = Arc::clone(&self.read);
        read.read(move |conn| {
            queries::search_page(conn, &normalized, &upper, cursor.as_ref(), limit)
        })
        .await
    }

    pub async fn book(&self, id: lectern_core::BookId) -> Result<Option<Arc<BookDetail>>, DbError> {
        if let Some(hit) = self.cache.get(id)? {
            return Ok(Some(hit));
        }
        let read = Arc::clone(&self.read);
        let loaded = read
            .read(move |conn| queries::book_detail(conn, id))
            .await?;
        match loaded {
            Some(detail) => {
                let detail = Arc::new(detail);
                self.cache.insert(id, Arc::clone(&detail))?;
                Ok(Some(detail))
            }
            None => Ok(None),
        }
    }

    pub async fn author_books(
        &self,
        author_id: i64,
        cursor: Option<lectern_core::Cursor>,
        limit: u32,
    ) -> Result<Page<BookSummary>, DbError> {
        let read = Arc::clone(&self.read);
        read.read(move |conn| queries::author_books(conn, author_id, cursor.as_ref(), limit))
            .await
    }

    pub async fn category_books(
        &self,
        slug: &str,
        cursor: Option<lectern_core::Cursor>,
        limit: u32,
    ) -> Result<Page<BookSummary>, DbError> {
        let slug = slug.to_string();
        let read = Arc::clone(&self.read);
        read.read(move |conn| queries::category_books(conn, &slug, cursor.as_ref(), limit))
            .await
    }

    /// Registers a quarantined upload. Nothing becomes publicly visible here (`P-9`).
    pub async fn register_upload(
        &self,
        book: queries::NewBook,
    ) -> Result<lectern_core::BookId, DbError> {
        self.write
            .submit(move |conn| queries::insert_upload(conn, &book))
            .await
    }

    /// Marks the stored file as validated. Publication requires this transition (`S-11`).
    pub async fn mark_file_validated(&self, id: lectern_core::BookId) -> Result<(), DbError> {
        self.write
            .submit(move |conn| queries::mark_file_validated(conn, id))
            .await
    }

    /// Atomically publishes a validated book. Invalidates the metadata cache afterwards.
    pub async fn publish(&self, id: lectern_core::BookId) -> Result<(), DbError> {
        self.write
            .submit(move |conn| queries::publish(conn, id))
            .await?;
        self.cache.remove(id)?;
        Ok(())
    }

    pub async fn unpublish(&self, id: lectern_core::BookId) -> Result<(), DbError> {
        self.write
            .submit(move |conn| queries::unpublish(conn, id))
            .await?;
        self.cache.remove(id)?;
        Ok(())
    }

    /// Inserts already-published documents in one transaction. Test and dataset harnesses
    /// only: the admin path goes through `register_upload` -> validate -> `publish`.
    pub async fn insert_seed_batch(&self, books: Vec<SeedBook>) -> Result<usize, DbError> {
        let count = books.len();
        self.write
            .submit(move |conn| {
                seed::insert_batch(conn, &books)?;
                Ok(count)
            })
            .await
    }

    /// Truncating checkpoint, exposed so the runbook can verify WAL behaviour (`O-6`).
    pub async fn checkpoint(&self) -> Result<(), DbError> {
        self.write
            .submit(|conn| {
                conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
                Ok(())
            })
            .await
    }

    /// Bypasses the API on purpose, for benchmarks that must compare raw SQL variants.
    pub fn open_read_connection(path: &Path) -> Result<rusqlite::Connection, DbError> {
        pool::open_read(path)
    }
}
