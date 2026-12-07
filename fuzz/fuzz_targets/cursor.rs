#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let raw = String::from_utf8_lossy(data);
    // Must never panic; either a cursor or a typed error.
    let _ = lectern_core::cursor::Cursor::decode(&raw);
});
