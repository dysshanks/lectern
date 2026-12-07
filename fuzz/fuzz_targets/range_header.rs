#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let header = String::from_utf8_lossy(data);
    let len = data.first().map_or(0, |first| u64::from(*first) * 1024);
    // The contract: a returned range is inside the file; otherwise it is an error.
    if let Ok(Some(range)) = lectern_api::range::parse_range(Some(&header), len) {
        assert!(range.start <= range.end, "inverted range for {header:?}");
        assert!(range.end < len, "range past EOF for {header:?}, len {len}");
    }
});
