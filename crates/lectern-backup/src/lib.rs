//! Verified backups.
//!
//! A backup is a consistent SQLite snapshot, a copy of every published artefact, and a
//! manifest of SHA-256 hashes. Restore verifies the whole manifest *before* writing
//! anything, so a corrupt backup cannot half-replace a working library.
//!
//! The manifest is line-oriented text rather than JSON: it is small, a human can read it in
//! a recovery, and it needs no schema migration of its own.
//!
//! `restore` is deliberately not safe to run against a live server. It refuses an existing
//! database unless forced, and the runbook says to stop the units first.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use lectern_core::ids::StorageKey;
use lectern_database::Database;
use lectern_storage::{Storage, StorageError};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MANIFEST: &str = "manifest.txt";
const VERSION: &str = "lectern-backup 1";
const CHUNK: usize = 64 * 1024;

#[derive(Debug, Error)]
pub enum BackupError {
    #[error("database: {0}")]
    Database(#[from] lectern_database::DbError),

    #[error("storage: {0}")]
    Storage(#[from] StorageError),

    #[error("i/o on {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("invalid manifest: {0}")]
    Manifest(String),

    #[error("checksum mismatch: {0}")]
    Checksum(String),

    #[error("refusing to overwrite {0}; pass --force")]
    Occupied(PathBuf),
}

#[derive(Debug, Clone, Copy)]
pub struct BackupReport {
    pub database_bytes: u64,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct RestoreReport {
    pub files: usize,
    pub bytes: u64,
}

struct FileEntry {
    sha256: String,
    bytes: u64,
    volume: String,
    key: String,
}

/// Writes `<target>/db/lectern.sqlite`, `<target>/published/*` and `<target>/manifest.txt`.
/// The manifest is written last: its presence means the backup completed.
pub async fn create(
    db: &Database,
    storage: &Storage,
    target: &Path,
) -> Result<BackupReport, BackupError> {
    let db_dir = target.join("db");
    let files_dir = target.join("published");
    for dir in [&db_dir, &files_dir] {
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|source| BackupError::Io {
                path: dir.clone(),
                source,
            })?;
    }

    let db_path = db_dir.join("lectern.sqlite");
    db.backup_to(&db_path).await?;
    let (db_sha, database_bytes) = hash_file(&db_path).await?;

    let mut manifest = format!("{VERSION}\ndb {db_sha} {database_bytes}\n");
    let mut files = 0usize;
    let mut bytes = 0u64;

    for info in db.published_files().await? {
        let key = StorageKey::new(info.storage_key.clone())
            .map_err(|error| BackupError::Manifest(error.to_string()))?;
        let source = storage.published_path(&info.volume, &key)?;
        let destination = files_dir.join(key.as_str());
        let (sha256, size) = copy_hashed(&source, &destination).await?;
        if !info.sha256.is_empty() && info.sha256 != sha256 {
            return Err(BackupError::Checksum(format!(
                "{source:?}: database records {}, file hashes to {sha256}",
                info.sha256
            )));
        }
        manifest.push_str(&format!(
            "file {sha256} {size} {} {}\n",
            info.volume,
            key.as_str()
        ));
        files += 1;
        bytes += size;
    }

    let manifest_path = target.join(MANIFEST);
    tokio::fs::write(&manifest_path, manifest)
        .await
        .map_err(|source| BackupError::Io {
            path: manifest_path,
            source,
        })?;

    Ok(BackupReport {
        database_bytes,
        files,
        bytes,
    })
}

/// Restores into `storage.root()`. Every manifest hash is checked first; only then are
/// files written, with the database last.
pub async fn restore(
    source: &Path,
    storage: &Storage,
    force: bool,
) -> Result<RestoreReport, BackupError> {
    let manifest_path = source.join(MANIFEST);
    let raw = read_manifest(&manifest_path).await?;

    let (db_sha, db_bytes, entries) = parse_manifest(&raw)?;

    // Verify before writing anything.
    let source_db = source.join("db").join("lectern.sqlite");
    let (actual_db_sha, actual_db_bytes) = hash_file(&source_db).await?;
    if actual_db_sha != db_sha || actual_db_bytes != db_bytes {
        return Err(BackupError::Checksum(format!(
            "{source_db:?}: manifest {db_sha} ({db_bytes} B), file {actual_db_sha} ({actual_db_bytes} B)"
        )));
    }
    for entry in &entries {
        let path = source.join("published").join(&entry.key);
        let (sha256, bytes) = hash_file(&path).await?;
        if sha256 != entry.sha256 || bytes != entry.bytes {
            return Err(BackupError::Checksum(format!(
                "{path:?}: manifest {} ({} B), file {sha256} ({bytes} B)",
                entry.sha256, entry.bytes
            )));
        }
    }

    let target_db = storage.root().join("db").join("lectern.sqlite");
    if target_db.exists() && !force {
        return Err(BackupError::Occupied(target_db));
    }
    storage.ensure_layout().await?;

    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in &entries {
        let key = StorageKey::new(entry.key.clone())
            .map_err(|error| BackupError::Manifest(error.to_string()))?;
        let destination = storage.published_path(&entry.volume, &key)?;
        let (sha256, size) =
            copy_hashed(&source.join("published").join(&entry.key), &destination).await?;
        if sha256 != entry.sha256 {
            return Err(BackupError::Checksum(format!("{destination:?}")));
        }
        files += 1;
        bytes += size;
    }

    // Write the database through a temporary name so a crash cannot leave a half file in
    // place of the real one.
    let temp = target_db.with_extension("sqlite.restore");
    let (sha256, _) = copy_hashed(&source_db, &temp).await?;
    if sha256 != db_sha {
        return Err(BackupError::Checksum(format!("{temp:?}")));
    }
    tokio::fs::rename(&temp, &target_db)
        .await
        .map_err(|source| BackupError::Io {
            path: target_db,
            source,
        })?;

    Ok(RestoreReport { files, bytes })
}

fn parse_manifest(raw: &str) -> Result<(String, u64, Vec<FileEntry>), BackupError> {
    let mut lines = raw.lines();
    if lines.next() != Some(VERSION) {
        return Err(BackupError::Manifest(format!(
            "expected header {VERSION:?}"
        )));
    }

    let mut db = None;
    let mut entries = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["db", sha256, bytes] => {
                if db.is_some() {
                    return Err(BackupError::Manifest("duplicate db line".into()));
                }
                db = Some(((*sha256).to_string(), parse_bytes(bytes)?));
            }
            ["file", sha256, bytes, volume, key] => entries.push(FileEntry {
                sha256: (*sha256).to_string(),
                bytes: parse_bytes(bytes)?,
                volume: (*volume).to_string(),
                key: (*key).to_string(),
            }),
            _ => return Err(BackupError::Manifest(line.to_string())),
        }
    }

    let (sha256, bytes) = db.ok_or_else(|| BackupError::Manifest("no db line".into()))?;
    Ok((sha256, bytes, entries))
}

fn parse_bytes(raw: &str) -> Result<u64, BackupError> {
    raw.parse()
        .map_err(|_| BackupError::Manifest(format!("invalid byte count {raw:?}")))
}

/// The manifest is small and bounded; a hostile or corrupt file cannot make this allocate
/// without limit (`L006` applies to the handler path, not to a 1 MiB ceiling here).
async fn read_manifest(path: &Path) -> Result<String, BackupError> {
    const LIMIT: u64 = 1024 * 1024;

    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|source| BackupError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|source| BackupError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if bytes.len() as u64 > LIMIT {
            return Err(BackupError::Manifest(format!(
                "{} exceeds the {LIMIT} byte manifest limit",
                path.display()
            )));
        }
    }
    String::from_utf8(bytes)
        .map_err(|_| BackupError::Manifest(format!("{} is not UTF-8", path.display())))
}

async fn hash_file(path: &Path) -> Result<(String, u64), BackupError> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|source| BackupError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut total: u64 = 0;
    loop {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|source| BackupError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((hex(&hasher.finalize()), total))
}

async fn copy_hashed(from: &Path, to: &Path) -> Result<(String, u64), BackupError> {
    let mut source = tokio::fs::File::open(from)
        .await
        .map_err(|error| BackupError::Io {
            path: from.to_path_buf(),
            source: error,
        })?;
    if let Some(parent) = to.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| BackupError::Io {
                path: parent.to_path_buf(),
                source: error,
            })?;
    }
    let mut destination = tokio::fs::File::create(to)
        .await
        .map_err(|error| BackupError::Io {
            path: to.to_path_buf(),
            source: error,
        })?;

    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut total: u64 = 0;
    loop {
        let read = source
            .read(&mut buffer)
            .await
            .map_err(|error| BackupError::Io {
                path: from.to_path_buf(),
                source: error,
            })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        destination
            .write_all(&buffer[..read])
            .await
            .map_err(|error| BackupError::Io {
                path: to.to_path_buf(),
                source: error,
            })?;
        total += read as u64;
    }
    destination.flush().await.map_err(|error| BackupError::Io {
        path: to.to_path_buf(),
        source: error,
    })?;
    destination
        .sync_all()
        .await
        .map_err(|error| BackupError::Io {
            path: to.to_path_buf(),
            source: error,
        })?;
    Ok((hex(&hasher.finalize()), total))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
