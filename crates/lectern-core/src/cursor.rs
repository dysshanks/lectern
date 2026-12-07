//! Opaque pagination cursors.
//!
//! A cursor is `(sort_title, id)` hex-encoded, which makes it opaque enough that clients
//! do not build their own, while staying dependency-free and trivially testable. The
//! keyset query treats it as a strict lower bound, so pages cannot overlap (`N-8`).
//!
//! Encoding is not a security boundary: the query is parameterised, so a crafted cursor
//! can only reposition the reader, never change what is returned.

use std::fmt;

use crate::ids::BookId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub sort_title: String,
    pub id: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CursorError {
    Malformed,
    NotUtf8,
    EmptyTitle,
}

impl fmt::Display for CursorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("cursor is malformed"),
            Self::NotUtf8 => f.write_str("cursor is not valid UTF-8"),
            Self::EmptyTitle => f.write_str("cursor has an empty sort key"),
        }
    }
}

impl std::error::Error for CursorError {}

impl Cursor {
    pub fn new(sort_title: impl Into<String>, id: i64) -> Self {
        Self {
            sort_title: sort_title.into(),
            id,
        }
    }

    pub fn for_book(sort_title: impl Into<String>, id: BookId) -> Self {
        Self::new(sort_title, id.get())
    }

    pub fn encode(&self) -> String {
        format!("{}.{}", to_hex(self.sort_title.as_bytes()), self.id)
    }

    pub fn decode(raw: &str) -> Result<Self, CursorError> {
        let (hex, id) = raw.split_once('.').ok_or(CursorError::Malformed)?;
        if hex.is_empty() || hex.len() % 2 != 0 {
            return Err(CursorError::Malformed);
        }
        let id: i64 = id.parse().map_err(|_| CursorError::Malformed)?;
        if id <= 0 {
            return Err(CursorError::Malformed);
        }
        let bytes = from_hex(hex).ok_or(CursorError::Malformed)?;
        let sort_title = String::from_utf8(bytes).map_err(|_| CursorError::NotUtf8)?;
        if sort_title.is_empty() {
            return Err(CursorError::EmptyTitle);
        }
        Ok(Self { sort_title, id })
    }
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing into a String cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn from_hex(raw: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(raw.len() / 2);
    let mut nibbles = raw.as_bytes().chunks_exact(2);
    for pair in &mut nibbles {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(u8::try_from(hi * 16 + lo).ok()?);
    }
    if !nibbles.remainder().is_empty() {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_unicode_titles() {
        let cursor = Cursor::new("Über naïve — 東京", 42);
        let decoded = Cursor::decode(&cursor.encode()).expect("round trip");
        assert_eq!(decoded, cursor);
    }

    #[test]
    fn rejects_malformed_cursors() {
        for bad in ["", "abc", ".5", "zz.1", "4.0", "4.-2", "00", "00.", "  .1"] {
            assert!(Cursor::decode(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn rejects_non_utf8_payload() {
        assert_eq!(Cursor::decode("ff.1"), Err(CursorError::NotUtf8));
    }

    #[test]
    fn ignores_non_hex_without_panicking() {
        assert_eq!(Cursor::decode("gg.1"), Err(CursorError::Malformed));
    }
}
