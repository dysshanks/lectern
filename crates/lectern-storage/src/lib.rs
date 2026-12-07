//! Content storage: layout, keys, atomic promotion.
//!
//! Responsibilities are deliberately narrow. This crate knows where bytes live and how to
//! move them without exposing a half-written file; it does not parse documents, know about
//! HTTP, or decide whether a book is published — the database owns that.
//!
//! Paths are derived from a validated [`StorageKey`], never from a request string, so a
//! traversal attempt cannot be represented here at all (`S-4`).

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use lectern_core::ids::StorageKey;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("i/o on {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("unknown volume {0:?}")]
    UnknownVolume(String),

    #[error("document exceeds the configured upload limit of {limit} bytes")]
    TooLarge { limit: u64 },
}

/// One local volume root plus the upload ceiling.
#[derive(Debug, Clone)]
pub struct Storage {
    root: PathBuf,
    max_upload_bytes: u64,
}

impl Storage {
    pub fn new(root: impl Into<PathBuf>, max_upload_bytes: u64) -> Self {
        Self {
            root: root.into(),
            max_upload_bytes,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn max_upload_bytes(&self) -> u64 {
        self.max_upload_bytes
    }

    /// Creates the fixed layout from docs/storage.md §1. Idempotent.
    pub async fn ensure_layout(&self) -> Result<(), StorageError> {
        for dir in [
            self.root.join("published"),
            self.root.join("staging"),
            self.root.join("quarantine"),
            self.root.join("covers"),
            self.root.join("thumbnails"),
            self.root.join("temporary"),
            self.root.join("manifests"),
            self.root.join("db"),
        ] {
            tokio::fs::create_dir_all(&dir)
                .await
                .map_err(|source| StorageError::Io { path: dir, source })?;
        }
        Ok(())
    }

    /// The published root for a volume. Only `primary` exists today; adding a disk is a
    /// registry entry here, not a route change (`O-3`).
    pub fn volume_dir(&self, volume: &str) -> Result<PathBuf, StorageError> {
        match volume {
            "primary" => Ok(self.root.join("published")),
            other => Err(StorageError::UnknownVolume(other.to_string())),
        }
    }

    pub fn quarantine_path(&self, key: &StorageKey) -> PathBuf {
        self.root.join("quarantine").join(key.as_str())
    }

    pub fn staging_path(&self, key: &StorageKey) -> PathBuf {
        self.root
            .join("staging")
            .join(format!("{}.part", key.as_str()))
    }

    pub fn published_path(&self, volume: &str, key: &StorageKey) -> Result<PathBuf, StorageError> {
        Ok(self.volume_dir(volume)?.join(key.as_str()))
    }

    /// Rename inside the same filesystem. Callers re-check state in the database afterwards;
    /// a failed rename is reported, never ignored.
    pub async fn promote(&self, from: &Path, to: &Path) -> Result<(), StorageError> {
        if let Some(parent) = to.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|source| StorageError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
        }
        tokio::fs::rename(from, to)
            .await
            .map_err(|source| StorageError::Io {
                path: from.to_path_buf(),
                source,
            })
    }

    pub async fn remove(&self, path: &Path) -> Result<(), StorageError> {
        match tokio::fs::remove_file(path).await {
            Ok(()) => Ok(()),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(StorageError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Size on disk, or `None` when absent.
    pub async fn size_of(&self, path: &Path) -> Result<Option<u64>, StorageError> {
        match tokio::fs::metadata(path).await {
            Ok(meta) => Ok(Some(meta.len())),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(StorageError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage() -> Storage {
        Storage::new("/srv/lectern", 1024)
    }

    #[test]
    fn key_paths_never_escape_the_root() {
        let key = StorageKey::new("bk_0000000000000001").expect("valid key");
        for path in [
            storage().quarantine_path(&key),
            storage().staging_path(&key),
            storage().published_path("primary", &key).expect("volume"),
        ] {
            assert!(path.starts_with("/srv/lectern"), "{path:?}");
            assert!(!path.to_string_lossy().contains(".."));
        }
    }

    #[test]
    fn unknown_volume_is_rejected() {
        let key = StorageKey::new("bk_1").expect("valid key");
        assert!(matches!(
            storage().published_path("usb-stick", &key),
            Err(StorageError::UnknownVolume(_))
        ));
    }
}
