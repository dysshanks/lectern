---
status: accepted
phase: 3
updated: 2026-12-07
evidence: none
---

# BENCH-db-001 — keyset pagination vs `OFFSET`, and warm catalogue cost

Supports `N-8` (keyset pagination) and calibrates the Phase 3 query budget.

## Question

On a 10,000-book catalogue with clustered titles, is keyset pagination measurably better
than `OFFSET`, and how much does a warm catalogue read actually cost?

## Environment

| Item | Value |
| --- | --- |
| CPU / RAM | AMD Ryzen 7 9800X3D, 63 GB |
| Storage | local NVMe, ext4 |
| Kernel | Linux 7.2.10-arch1-1 |
| Compiler | rustc 1.96.1, release profile (`lto = "thin"`, `codegen-units = 1`) |
| SQLite | bundled 3.5x via `rusqlite` 0.43, WAL, `synchronous=NORMAL`, 4 KiB pages |
| Link capacity | not involved: this is a local benchmark |

## Dataset

`lectern_database::seed::generate(10_000, 0x5EED_1234)` — 18 adjectives × 17 nouns, 10
authors, 6 categories, every 9th title carries a volume number. Titles therefore repeat
heavily, which is the realistic case and the one that stresses the `(sort_title, id)`
tie-break. Seeded in one transaction. Page cache: warm (the dataset is 4.79 MB).

## Method

```bash
cargo bench -p lectern-database      # 3 runs, median reported
```

- Insert: one transactional batch of 10,000 published rows.
- Keyset: traverse the entire catalogue at 50 rows per page until no cursor is returned.
- `OFFSET`: 50 iterations per offset of the same projected columns, through a cached
  prepared statement on a read-only connection.
- Detail: 2,000 lookups of one id through `Database::book` (cache warm).
- Prefix: 200 pages for prefix `the`.

## Results (median of 3 runs)

| Variant | Result |
| --- | --- |
| Insert 10,000 rows | 171 ms (58,600 rows/s) |
| Keyset, full traversal | 200 pages / 10,000 rows in 6.1 ms → **30 µs/page** |
| `OFFSET 0` | 7 µs/query |
| `OFFSET 1000` | 22 µs/query |
| `OFFSET 5000` | 85 µs/query |
| `OFFSET 9000` | **152 µs/query** |
| Book detail, cache hit | 0.1 µs |
| Prefix search page | 8 µs |
| Database file | 4,792,320 bytes |

Run-to-run variance: insert ±2 %, keyset ±3 %, `OFFSET 9000` 151–163 µs.

## Interpretation

- **Supports:** `OFFSET` cost grows linearly with depth (7 → 152 µs), while keyset stays
  flat at ~30 µs/page regardless of position. At depth, keyset is ~5× faster, and the gap
  widens with catalogue size. `N-8` is justified by measurement, not preference.
- **Supports:** the 25 ms p99 catalogue budget is not threatened by SQL. A page costs 30 µs;
  HTTP, JSON and the tunnel dominate.
- **Does not support:** any statement about cold cache, concurrent readers, the target VM,
  or the public path. Those are Phase 8.
- **Would flip if:** a future schema made the keyset index unusable (a plan test would catch
  it first), or the workload became write-dominated, where `OFFSET`'s scan cost is not the
  binding constraint.
