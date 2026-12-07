---
status: active
phase: 7
updated: 2026-12-07
evidence: docs/administration.md
---

# Database design

## 1. Shape

SQLite in WAL mode, one file, local filesystem (`C-2`), accessed only through the bounded
pool and the single writer thread (`docs/architecture.md`).

| Pragmas (writer) | Value | Why |
| --- | --- | --- |
| `journal_mode` | `WAL` | Readers do not block the writer; verified by test |
| `synchronous` | `NORMAL` | With WAL this is durable across process crashes; only an OS crash can lose the last commits, which is an acceptable trade for a library catalogue |
| `busy_timeout` | 5000 ms | A timeout is a bug signal, not a normal wait |
| `foreign_keys` | `ON` | Per connection in SQLite; must be set everywhere or not at all |
| `wal_autocheckpoint` | 1000 pages (~4 MB) | Bounds WAL growth without a dedicated maintenance job |
| `temp_store` | `MEMORY` | Small sorts only; no temp files on the content volume |

Read connections add `query_only = ON`, so a read path cannot write even by accident.
`synchronous` is per connection: the CLI's `sqlite3` session reports its own default
(2/FULL), not the writer's setting.

## 2. Tables

| Table | Purpose | Key indexes |
| --- | --- | --- |
| `books` | Metadata plus `state` (`draft`/`quarantined`/`published`/`unpublished`) | `idx_books_keyset (state, sort_title, id)` |
| `authors` | Name and `sort_name` | unique `name`, `idx_authors_sort` |
| `book_authors` | Join with `position` | PK `(book_id, author_id)`, `idx_book_authors_author (author_id, book_id)` |
| `categories` | Slug and display name | unique `slug` |
| `book_categories` | Join | PK, `idx_book_categories_category (category_id, book_id)` |
| `collections`, `collection_books` | Curated groupings (Phase 5 UI) | PK, cascade deletes |
| `files` | One artefact per row: `storage_key` (unique), `volume`, `sha256`, `bytes`, `state` | unique `storage_key`, `idx_files_book` |
| `jobs` | Validation queue: `book_id`, `state` (`pending`/`running`/`done`/`failed`), attempts, error, timestamps | `idx_jobs_state (state, id)`, partial unique `idx_jobs_book_open` |
| `audit_log` | Every admin mutation with actor and timestamp | `idx_audit_book (book_id, at)` |
| `schema_migrations` | Applied versions | PK `version` |

`sort_title` is precomputed at write time (case-folded, whitespace-collapsed), so reads
never normalise text and ordering is identical across processes.

## 3. Captured query plans

Captured 2026-12-07 from a 500-book seeded database (`EXPLAIN QUERY PLAN`, identical
statements to `crates/lectern-database/src/queries.rs`):

```text
catalogue, first page
  `--SEARCH books USING INDEX idx_books_keyset (state=?)

catalogue, keyset page
  `--SEARCH books USING INDEX idx_books_keyset (state=? AND sort_title>?)

prefix search
  `--SEARCH books USING INDEX idx_books_keyset (state=? AND sort_title>? AND sort_title<?)

book detail
  `--SEARCH books USING INTEGER PRIMARY KEY (rowid=?)

author listing
  |--SEARCH b USING INDEX idx_books_keyset (state=?)
  `--SEARCH ba USING COVERING INDEX sqlite_autoindex_book_authors_1 (book_id=? AND author_id=?)

category listing
  |--SEARCH c USING COVERING INDEX sqlite_autoindex_categories_1 (slug=?)
  |--SEARCH b USING INDEX idx_books_keyset (state=?)
  `--SEARCH bc USING COVERING INDEX sqlite_autoindex_book_categories_1 (book_id=? AND category_id=?)
```

No plan scans `books`, and no plan needs a temporary b-tree: the keyset index supplies the
order for every listing. `crates/lectern-database/tests/queries.rs` asserts this, so a
schema or query change that reintroduces a scan fails the suite.

The `state = ?` prefix is also why unpublishing is cheap: the index range simply stops
including the row.

## 4. Pagination

Keyset only (`N-8`, `L008`):

- Order is `(sort_title, id)`; the id breaks ties from duplicate titles, which are common
  in real catalogues and guaranteed in the clustered benchmark dataset.
- The query fetches `limit + 1` rows. The extra row decides whether a cursor exists, so a
  full page is never followed by an empty one.
- The cursor is `hex(sort_title).id`, validated on decode; malformed cursors are a `400`.
- Cursors are position hints, not capabilities: a forged cursor can only move the window,
  never change the predicate or widen the page past `page_size_max`.

## 5. Write path

`register_upload` → (worker) `mark_file_verified` → `publish` → (`unpublish`) — each one a
single transaction in the writer thread. `register_upload` and a re-upload also enqueue a
`jobs` row; `claim_job` moves it to `running` in the same transaction that selects it, so
two workers cannot take the same file.

Publication requires the file row in `validated`, then updates the book, the file and
`audit_log` in one transaction. A crash cannot leave a book published with an unvalidated
file, because there is no intermediate committed state to observe (`S-11`).

Unpublishing retracts the file to `validated`, so a republish of a known-good artefact does
not require re-running the validation pipeline. That is a deliberate choice, tested in
`publication_requires_validation_and_is_reversible`.

## 6. Cache

`BookCache` holds `Arc<BookDetail>` for published books, bounded by `LECTERN_CACHE_CAPACITY`.
Published metadata is treated as immutable between writes; every edit goes through the
writer, which removes the cached entry, so no TTL is needed. Eviction is LRU by a tick counter with an O(capacity) scan for the
victim: honest for a cache in the low thousands, and recorded here instead of hidden.

The capacity invariant is unit-tested and formally proved in `formal/Lectern/Cache.lean`
(`capacity_preserved`).

## 7. Measured cost (dev workstation, warm cache, 10k books)

| Operation | Cost | Source |
| --- | --- | --- |
| Keyset page of 50 | 30 µs | `BENCH-db-001` |
| `OFFSET 9000` page of 50 | 152 µs | `BENCH-db-001` |
| Prefix search, page of 50 | 8 µs | `BENCH-db-001` |
| Detail, cache hit | 0.1 µs | `BENCH-db-001` |
| Bulk insert 10k published rows | 171 ms (58.6k rows/s) | `BENCH-db-001` |

`OFFSET` is ~5× slower at depth and degrades linearly; keyset is flat. That is the entire
argument for `N-8`, measured rather than asserted.

## 8. Deferred

| Item | Owner | Note |
| --- | --- | --- |
| FTS5 full-text search | open | Prefix search covers titles; body text needs its own index and benchmark |
| Page-size / cache-size sweep | Phase 8 | 4 KiB pages and defaults are untuned but measured as adequate |
| PostgreSQL comparison | ADR-0003 revisit trigger | Only if write rate or multi-writer needs appear |
| Read replica / multi-writer | out of scope | Single host (`C-4`) |
