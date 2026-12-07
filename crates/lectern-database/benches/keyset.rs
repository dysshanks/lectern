//! Keyset pagination vs OFFSET, and the cost of a warm catalogue read.
//!
//! Not a micro-benchmark of SQLite: it answers the specific Phase 3 question — does the
//! keyset query beat OFFSET on this dataset, and by how much at depth?
//!
//! Run: cargo bench -p lectern-database
//! Record: docs/benchmarks/results/BENCH-db-001.md

use std::time::Instant;

use lectern_core::Cursor;
use lectern_database::{seed, Database, DbConfig};

const DATASET: usize = 10_000;
const PAGE: u32 = 50;

/// Counts rows through a prepared statement. A free function so the statement cannot
/// outlive the borrow it hands to `query_map`.
fn count_rows(conn: &rusqlite::Connection, sql: &str) -> usize {
    let mut stmt = match conn.prepare_cached(sql) {
        Ok(stmt) => stmt,
        Err(error) => {
            eprintln!("prepare: {error}");
            return 0;
        }
    };
    let mut rows = match stmt.query([]) {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("query: {error}");
            return 0;
        }
    };
    let mut count = 0usize;
    loop {
        match rows.next() {
            Ok(Some(_)) => count += 1,
            Ok(None) => break,
            Err(error) => {
                eprintln!("row: {error}");
                break;
            }
        }
    }
    count
}

fn main() {
    let dir = std::env::temp_dir().join(format!("lectern-bench-{}", std::process::id()));
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!("cannot create {}: {error}", dir.display());
        std::process::exit(1);
    }
    let path = dir.join("bench.sqlite");
    let _ = std::fs::remove_file(&path);

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("runtime: {error}");
            std::process::exit(1);
        }
    };

    let db = match Database::open(
        &path,
        DbConfig {
            read_connections: 8,
            writer_queue: 64,
            cache_capacity: 1024,
        },
    ) {
        Ok(db) => db,
        Err(error) => {
            eprintln!("open: {error}");
            std::process::exit(1);
        }
    };

    let books = seed::generate(DATASET, 0x5EED_1234);
    let started = Instant::now();
    if let Err(error) = runtime.block_on(db.insert_seed_batch(books)) {
        eprintln!("seed: {error}");
        std::process::exit(1);
    }
    let insert_elapsed = started.elapsed();
    println!(
        "insert: {DATASET} rows in {:.1} ms ({:.0} rows/s)",
        insert_elapsed.as_secs_f64() * 1e3,
        DATASET as f64 / insert_elapsed.as_secs_f64()
    );

    let mut pages = 0usize;
    let mut rows = 0usize;
    let mut cursor: Option<Cursor> = None;
    let started = Instant::now();
    loop {
        let page = match runtime.block_on(db.catalogue(cursor.clone(), PAGE)) {
            Ok(page) => page,
            Err(error) => {
                eprintln!("page: {error}");
                std::process::exit(1);
            }
        };
        rows += page.items.len();
        pages += 1;
        match page.next_cursor.as_deref() {
            Some(raw) => cursor = Cursor::decode(raw).ok(),
            None => break,
        }
        if pages > 10_000 {
            eprintln!("pagination did not terminate");
            std::process::exit(1);
        }
    }
    let elapsed = started.elapsed();
    println!(
        "keyset traversal: {pages} pages / {rows} rows, {:.1} ms total, {:.0} us/page",
        elapsed.as_secs_f64() * 1e3,
        elapsed.as_secs_f64() * 1e6 / pages as f64
    );

    let conn = match Database::open_read_connection(&path) {
        Ok(conn) => conn,
        Err(error) => {
            eprintln!("read connection: {error}");
            std::process::exit(1);
        }
    };

    let iterations = 50;
    for offset in [0usize, 1_000, 5_000, 9_000] {
        // policy-allow: L008,L009 reason="benchmark compares OFFSET against keyset; literals only, no request input"
        let sql = format!("SELECT id, title, sort_title FROM books WHERE state = 'published' ORDER BY sort_title, id LIMIT 50 OFFSET {offset}");
        let started = Instant::now();
        let mut counted = 0usize;
        for _ in 0..iterations {
            counted += count_rows(&conn, &sql);
        }
        println!(
            "offset {offset:>5}: {:>9.0} us/query ({counted} rows counted)",
            started.elapsed().as_secs_f64() * 1e6 / iterations as f64
        );
    }

    if let Ok(warm) = runtime.block_on(db.catalogue(None, PAGE)) {
        if let Some(first) = warm.items.first() {
            if let Ok(id) = lectern_core::BookId::new(first.id) {
                let iterations = 2_000;
                let started = Instant::now();
                for _ in 0..iterations {
                    let _ = runtime.block_on(db.book(id));
                }
                println!(
                    "book detail (warm cache): {:.1} us/query",
                    started.elapsed().as_secs_f64() * 1e6 / iterations as f64
                );
            }
        }
    }

    let iterations = 200;
    let started = Instant::now();
    for _ in 0..iterations {
        let _ = runtime.block_on(db.search("the", None, PAGE));
    }
    println!(
        "prefix search 'the': {:.0} us/query",
        started.elapsed().as_secs_f64() * 1e6 / iterations as f64
    );

    if let Ok(meta) = std::fs::metadata(&path) {
        println!("database file: {} bytes", meta.len());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
