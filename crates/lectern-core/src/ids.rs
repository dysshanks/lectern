//! Identifiers: a positive book id and a validated storage key.
//!
//! Storage keys come from uploads and appear in file paths, so they are validated at the
//! type boundary (`S-4`). `..`, separators and absolute paths cannot be represented.

use std::fmt;

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum IdError {
    #[error("book id must be positive, got {0}")]
    BookId(i64),
    #[error("invalid storage key: {0}")]
    StorageKey(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BookId(i64);

impl BookId {
    pub fn new(raw: i64) -> Result<Self, IdError> {
        if raw <= 0 {
            return Err(IdError::BookId(raw));
        }
        Ok(Self(raw))
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

impl fmt::Display for BookId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A generated key, never a user-supplied filename. Allowed alphabet is deliberately
/// narrow: ASCII alphanumerics plus `-`, `_` and `.` (but not a leading dot).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StorageKey(String);

impl StorageKey {
    pub fn new(raw: impl Into<String>) -> Result<Self, IdError> {
        let raw = raw.into();
        if raw.is_empty() || raw.len() > 128 {
            return Err(IdError::StorageKey("length must be 1..=128"));
        }
        if raw.starts_with('.') {
            return Err(IdError::StorageKey("must not start with a dot"));
        }
        let allowed = raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if !allowed {
            return Err(IdError::StorageKey(
                "only ASCII alphanumerics, '-', '_' and '.' are allowed",
            ));
        }
        Ok(Self(raw))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StorageKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn book_ids_must_be_positive() {
        assert!(BookId::new(1).is_ok());
        assert_eq!(BookId::new(0), Err(IdError::BookId(0)));
        assert!(BookId::new(-3).is_err());
    }

    #[test]
    fn storage_key_rejects_traversal() {
        for bad in [
            "",
            "..",
            "../etc/passwd",
            "/absolute",
            "with/slash",
            "with\\backslash",
            ".hidden",
            "nul\0byte",
        ] {
            assert!(StorageKey::new(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn storage_key_accepts_generated_shape() {
        let key = StorageKey::new("bk_01hx9z.7f3a").expect("valid");
        assert_eq!(key.as_str(), "bk_01hx9z.7f3a");
    }
}
