//! Range header parsing.
//!
//! Kept separate from the handler so the matrix can be tested without a socket, and so
//! the rules are visible in one place: one range only, inclusive ends, clamped to the file,
//! unsatisfiable requests reported rather than silently widened.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

impl ByteRange {
    /// Number of bytes covered; range ends are inclusive.
    pub fn byte_len(self) -> u64 {
        self.end - self.start + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeError {
    Malformed,
    Unsatisfiable,
    Multiple,
}

/// `Ok(None)` means no range was requested: serve the whole file.
pub fn parse_range(header: Option<&str>, file_len: u64) -> Result<Option<ByteRange>, RangeError> {
    let Some(raw) = header else {
        return Ok(None);
    };
    let raw = raw.trim();
    let spec = raw.strip_prefix("bytes=").ok_or(RangeError::Malformed)?;
    if spec.contains(',') {
        return Err(RangeError::Multiple);
    }
    let (start_raw, end_raw) = spec.split_once('-').ok_or(RangeError::Malformed)?;
    if file_len == 0 {
        return Err(RangeError::Unsatisfiable);
    }

    if start_raw.is_empty() {
        // Suffix range: the last N bytes.
        let suffix: u64 = end_raw.parse().map_err(|_| RangeError::Malformed)?;
        if suffix == 0 {
            return Err(RangeError::Unsatisfiable);
        }
        let len = suffix.min(file_len);
        return Ok(Some(ByteRange {
            start: file_len - len,
            end: file_len - 1,
        }));
    }

    let start: u64 = start_raw.parse().map_err(|_| RangeError::Malformed)?;
    if start >= file_len {
        return Err(RangeError::Unsatisfiable);
    }
    let end = if end_raw.is_empty() {
        file_len - 1
    } else {
        let requested: u64 = end_raw.parse().map_err(|_| RangeError::Malformed)?;
        if requested < start {
            return Err(RangeError::Malformed);
        }
        requested.min(file_len - 1)
    };

    Ok(Some(ByteRange { start, end }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_header_serves_everything() {
        assert_eq!(parse_range(None, 100), Ok(None));
    }

    #[test]
    fn bounded_range_is_inclusive() {
        assert_eq!(
            parse_range(Some("bytes=0-9"), 100),
            Ok(Some(ByteRange { start: 0, end: 9 }))
        );
        assert_eq!(
            parse_range(Some("bytes=90-99"), 100),
            Ok(Some(ByteRange { start: 90, end: 99 }))
        );
    }

    #[test]
    fn open_ended_range_runs_to_eof() {
        assert_eq!(
            parse_range(Some("bytes=50-"), 100),
            Ok(Some(ByteRange { start: 50, end: 99 }))
        );
    }

    #[test]
    fn suffix_range_counts_back_from_eof() {
        assert_eq!(
            parse_range(Some("bytes=-10"), 100),
            Ok(Some(ByteRange { start: 90, end: 99 }))
        );
        assert_eq!(
            parse_range(Some("bytes=-500"), 100),
            Ok(Some(ByteRange { start: 0, end: 99 }))
        );
    }

    #[test]
    fn end_beyond_eof_is_clamped() {
        assert_eq!(
            parse_range(Some("bytes=10-9999"), 100),
            Ok(Some(ByteRange { start: 10, end: 99 }))
        );
    }

    #[test]
    fn unsatisfiable_starts_are_reported() {
        assert_eq!(
            parse_range(Some("bytes=100-200"), 100),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            parse_range(Some("bytes=0-0"), 0),
            Err(RangeError::Unsatisfiable)
        );
    }

    #[test]
    fn multiple_ranges_are_rejected() {
        assert_eq!(
            parse_range(Some("bytes=0-1,4-5"), 100),
            Err(RangeError::Multiple)
        );
    }

    #[test]
    fn malformed_headers_are_rejected() {
        for raw in [
            "",
            "bits=0-1",
            "bytes=",
            "bytes=a-b",
            "bytes=9-4",
            "bytes=-",
            "bytes=-0",
        ] {
            assert!(parse_range(Some(raw), 100).is_err(), "accepted {raw:?}");
        }
    }

    #[test]
    fn length_is_inclusive() {
        let range = ByteRange { start: 10, end: 19 };
        assert_eq!(range.byte_len(), 10);
    }
}
