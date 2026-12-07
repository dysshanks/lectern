#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let raw = String::from_utf8_lossy(data);
    if let Ok(key) = lectern_core::StorageKey::new(raw.as_ref()) {
        // Accepting a key must imply it is a single safe path component.
        assert!(!key.as_str().contains('/'), "accepted a separator: {key:?}");
        assert!(!key.as_str().contains('\\'), "accepted a separator: {key:?}");
        assert!(!key.as_str().contains(".."), "accepted traversal: {key:?}");
        assert!(!key.as_str().starts_with('.'), "accepted a dotfile: {key:?}");
    }
});
