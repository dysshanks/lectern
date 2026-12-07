//! Upload validation worker.
//!
//! The worker is a separate process (mode `lectern worker`) so that parsing an untrusted
//! 200 MB PDF can never share a runtime with public reads (`S-6`). It claims one job at a
//! time from the database queue, validates the staged file, and records the checksum.
//!
//! What this is *not*: an OS-level sandbox. The pod/VM boundary is systemd hardening plus
//! resource limits; seccomp and namespace isolation are Phase 9 work, and the gap is
//! recorded in docs/security.md rather than implied away.

#![forbid(unsafe_code)]

use std::sync::Arc;

use lectern_core::ids::{BookId, StorageKey};
use lectern_database::{Database, DbError};
use lectern_storage::{Storage, StorageError};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

const CHUNK: usize = 64 * 1024;
const TAIL_BYTES: usize = 4 * 1024;

#[derive(Debug, Error)]
pub enum WorkerError {
    #[error("database: {0}")]
    Database(#[from] DbError),

    #[error("storage: {0}")]
    Storage(#[from] StorageError),

    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Invalid(String),
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub job_id: i64,
    pub book_id: i64,
    pub error: Option<String>,
}

pub struct Worker {
    db: Arc<Database>,
    storage: Arc<Storage>,
}

impl Worker {
    pub fn new(db: Arc<Database>, storage: Arc<Storage>) -> Self {
        Self { db, storage }
    }

    /// Claims at most one job and processes it. `Ok(None)` means the queue is empty.
    pub async fn tick(&self) -> Result<Option<Outcome>, WorkerError> {
        let Some(job) = self.db.claim_job().await? else {
            return Ok(None);
        };
        let error = match BookId::new(job.book_id) {
            Ok(id) => match self.validate(id).await {
                Ok(()) => None,
                Err(failure) => Some(failure.to_string()),
            },
            Err(_) => Some(format!("bad book id {}", job.book_id)),
        };
        self.db.finish_job(job.id, error.as_deref()).await?;
        tracing::info!(
            job_id = job.id,
            book_id = job.book_id,
            ok = error.is_none(),
            "job processed"
        );
        Ok(Some(Outcome {
            job_id: job.id,
            book_id: job.book_id,
            error,
        }))
    }

    async fn validate(&self, id: BookId) -> Result<(), WorkerError> {
        let info = self
            .db
            .file_info(id)
            .await?
            .ok_or_else(|| WorkerError::Invalid("no file row for document".into()))?;
        let key = StorageKey::new(info.storage_key.clone())
            .map_err(|error| WorkerError::Invalid(error.to_string()))?;
        let path = self.storage.quarantine_path(&key);

        let size = self
            .storage
            .size_of(&path)
            .await?
            .ok_or_else(|| WorkerError::Invalid("uploaded file is missing".into()))?;
        if size == 0 {
            return Err(WorkerError::Invalid("uploaded file is empty".into()));
        }
        if size > self.storage.max_upload_bytes() {
            return Err(WorkerError::Invalid(
                "uploaded file exceeds the limit".into(),
            ));
        }

        let mut file = tokio::fs::File::open(&path).await?;
        let mut head = [0u8; 8];
        file.read_exact(&mut head).await?;
        if &head[..5] != b"%PDF-" {
            return Err(WorkerError::Invalid("missing %PDF- signature".into()));
        }

        file.seek(std::io::SeekFrom::Start(0)).await?;
        let mut hasher = Sha256::new();
        let mut total: u64 = 0;
        let mut tail: Vec<u8> = Vec::with_capacity(TAIL_BYTES * 2);
        let mut buffer = vec![0u8; CHUNK];
        loop {
            let read = file.read(&mut buffer).await?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            total += read as u64;
            tail.extend_from_slice(&buffer[..read]);
            if tail.len() > TAIL_BYTES {
                let excess = tail.len() - TAIL_BYTES;
                tail.drain(..excess);
            }
        }

        if !contains(&tail, b"%%EOF") {
            return Err(WorkerError::Invalid("missing %%EOF trailer".into()));
        }

        let digest = hex(&hasher.finalize());
        let bytes = i64::try_from(total).unwrap_or(i64::MAX);
        self.db.mark_file_verified(id, &digest, bytes).await?;
        Ok(())
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_trailer_in_tail() {
        assert!(contains(b"start %%EOF end", b"%%EOF"));
        assert!(!contains(b"start end", b"%%EOF"));
    }

    #[test]
    fn hex_is_lowercase_and_padded() {
        assert_eq!(hex(&[0x00, 0x0f, 0xff]), "000fff");
    }
}
