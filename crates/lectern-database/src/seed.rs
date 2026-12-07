//! Deterministic dataset generation.
//!
//! Shared by `lectern seed`, the tests and the keyset benchmark, so "the dataset" means
//! one thing everywhere. Titles repeat on purpose: real catalogues cluster, and the
//! `(sort_title, id)` tie-break is exactly what must be exercised.

use rusqlite::Connection;

use crate::error::DbError;
use crate::queries::insert_published_row;

const ADJECTIVES: &[&str] = &[
    "quiet", "hidden", "golden", "broken", "iron", "patient", "third", "electric", "silent",
    "northern", "faded", "common", "long", "small", "late", "second", "winter", "hollow",
];

const NOUNS: &[&str] = &[
    "archive",
    "library",
    "atlas",
    "garden",
    "machine",
    "river",
    "ledger",
    "signal",
    "pattern",
    "catalogue",
    "index",
    "lantern",
    "harbour",
    "field",
    "register",
    "cabinet",
    "atlas",
];

const AUTHORS: &[&str] = &[
    "Ada Lovelace",
    "Jorge Luis Borges",
    "Ursula K. Le Guin",
    "Italo Calvino",
    "Hannah Arendt",
    "W. G. Sebald",
    "Blaise Pascal",
    "Mary Shelley",
    "Franz Kafka",
    "Virginia Woolf",
];

const CATEGORIES: &[(&str, &str)] = &[
    ("computing", "Computing"),
    ("history", "History"),
    ("philosophy", "Philosophy"),
    ("fiction", "Fiction"),
    ("science", "Science"),
    ("design", "Design"),
];

#[derive(Debug, Clone)]
pub struct SeedBook {
    pub title: String,
    pub author: String,
    pub category: (String, String),
    pub page_count: i64,
    pub bytes: i64,
}

/// xorshift64*: deterministic, dependency-free, good enough to shape a test dataset.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let index = (self.next() % items.len() as u64) as usize;
        &items[index]
    }

    fn range(&mut self, low: i64, high: i64) -> i64 {
        let span = (high - low + 1) as u64;
        low + (self.next() % span) as i64
    }
}

pub fn generate(count: usize, seed: u64) -> Vec<SeedBook> {
    let mut rng = Rng(seed.max(1));
    let mut books = Vec::with_capacity(count);
    for index in 0..count {
        let adjective = *rng.pick(ADJECTIVES);
        let noun = *rng.pick(NOUNS);
        // Clustered titles: a small vocabulary repeated, with occasional volume numbers.
        let title = if index % 9 == 0 {
            format!("{adjective} {noun} {}", rng.range(1, 4))
        } else {
            format!("{adjective} {noun}")
        };
        let (slug, name) = *rng.pick(CATEGORIES);
        books.push(SeedBook {
            title,
            author: (*rng.pick(AUTHORS)).to_string(),
            category: (slug.to_string(), name.to_string()),
            page_count: rng.range(40, 900),
            bytes: rng.range(50_000_000, 200_000_000),
        });
    }
    books
}

/// One transaction: 10k rows commit in one fsync-bound write instead of 10k.
pub fn insert_batch(conn: &mut Connection, books: &[SeedBook]) -> Result<(), DbError> {
    let tx = conn.transaction()?;
    for book in books {
        insert_published_row(
            &tx,
            &book.title,
            &book.author,
            &book.category,
            book.page_count,
            book.bytes,
        )?;
    }
    tx.commit()?;
    Ok(())
}
