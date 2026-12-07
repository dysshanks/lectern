//! Text keys used for ordering and prefix search.
//!
//! `sort_title` is precomputed at write time so catalogue reads never pay for
//! normalisation, and so the ordering is stable across processes and rebuilds.

/// Case-folded, whitespace-collapsed title used as the ordering key.
pub fn sort_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut pending_space = false;
    for ch in title.trim().chars() {
        if ch.is_whitespace() {
            pending_space = !out.is_empty();
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        }
    }
    out
}

/// Exclusive upper bound for a prefix range, so `LIKE` is never needed on the hot path.
///
/// `prefix_upper("abc") == "abd"`, and every string starting with `abc` sorts below it.
pub fn prefix_upper(prefix: &str) -> String {
    let mut chars: Vec<char> = prefix.chars().collect();
    while let Some(last) = chars.pop() {
        if let Some(next) = char::from_u32(u32::from(last) + 1) {
            chars.push(next);
            return chars.into_iter().collect();
        }
    }
    format!("{prefix}\u{10FFFF}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_case_and_whitespace() {
        assert_eq!(sort_title("  The   Rust\tBook "), "the rust book");
        assert_eq!(sort_title("ÜBER"), "über");
        assert_eq!(sort_title(""), "");
    }

    #[test]
    fn prefix_upper_bounds_the_prefix() {
        let upper = prefix_upper("abc");
        assert_eq!(upper, "abd");
        assert!("abc" < upper.as_str());
        assert!("abczzz" < upper.as_str());
        assert!("abd" >= upper.as_str());
    }

    #[test]
    fn prefix_upper_handles_edge_characters() {
        let upper = prefix_upper("z");
        assert!("zebra" < upper.as_str());
        let max = prefix_upper("z\u{10FFFF}");
        assert!("z\u{10FFFF}x" < max.as_str());
    }
}
