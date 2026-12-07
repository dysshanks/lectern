// Fixture: every rule must fire here. The self-test asserts full coverage.
// Scanned only by scripts/lint-selftest.sh; tools/policy-lint is excluded from
// the repository scan so this file never fails the real gate.

use std::process::Command;

#[allow(unsafe_code)]
unsafe fn reinterpret(bytes: &[u8]) -> u32 {
    std::mem::transmute(bytes.as_ptr())
}

pub fn load(conn: &Connection, id: u64, path: &Path) -> Vec<u8> {
    let row = conn.query_row("SELECT body FROM files", [], |r| r.get(0)).unwrap();
    let limit = row.expect("row must exist");

    let bytes = std::fs::read(path).unwrap();
    let cached = std::fs::read_to_string("/srv/lectern/config.toml").unwrap();

    tokio::spawn(async move { process(bytes).await });
    std::thread::spawn(|| work());

    let sql = format!("SELECT id FROM books WHERE title = '{}'", limit);
    let out = Command::new("pdftotext").arg(path).output().unwrap();

    let leaked: &Config = Box::leak(Box::new(Config::default()));
    println!("loaded {}", out.status);
    dbg!(cached.len());
    std::thread::sleep(std::time::Duration::from_millis(10));

    if limit == 0 {
        panic!("empty row");
    }
    todo!("cache eviction")
}

fn page(conn: &Connection, page: u32) {
    let sql = "SELECT id FROM books ORDER BY id LIMIT 20 OFFSET 400";
    let _ = (conn, sql, page);
}

fn unsafe_block() {
    let p = 1 as *const u8;
    let _ = unsafe { *p };
}

fn unimplemented_path() -> u8 {
    unimplemented!()
}
