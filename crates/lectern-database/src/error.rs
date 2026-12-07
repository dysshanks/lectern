//! Database errors. Every variant is something a caller can act on or map to a status.

use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("i/o on {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("read pool is closed")]
    PoolClosed,

    #[error("writer is unavailable")]
    WriterClosed,

    #[error("writer task failed: {0}")]
    Join(String),

    #[error("writer thread failed to start: {0}")]
    Thread(String),

    #[error("connection state was poisoned")]
    Poisoned,

    #[error("migration {version} failed: {source}")]
    Migration {
        version: u32,
        source: rusqlite::Error,
    },

    #[error("document {0} does not exist")]
    NotFound(i64),

    #[error("invalid publication transition for document {0}")]
    InvalidTransition(i64),
}
