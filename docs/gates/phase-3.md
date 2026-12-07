---
status: proposed
phase: 3
updated: 2026-12-07
evidence: docs/benchmarks/results/BENCH-db-001.md
---

# Phase 3 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | Schema and migrations, applied once, transactional | `crates/lectern-database/src/schema.rs` | pass |
| 2 | WAL configured and observable | `migration_enables_wal_and_the_mode_is_readable` | pass (`wal`) |
| 3 | Bounded read pool + single writer with bounded queue | `pool.rs`, `writer.rs` | pass |
| 4 | Static SQL, prepared statements, no N+1 | `queries.rs` | pass |
| 5 | Keyset pagination, deterministic, no duplicates or gaps | `catalogue_paginates_without_duplicates_or_gaps` | pass |
| 6 | Every hot query has a captured plan with no `SCAN books` | `hot_queries_use_indexes_rather_than_scanning_books`, plans in `docs/database.md` §3 | pass |
| 7 | Keyset measured against `OFFSET` | `BENCH-db-001` | pass: 30 µs vs 152 µs at depth |
| 8 | Readers unaffected by a concurrent write | `readers_keep_working_while_a_write_commits` | pass |
| 9 | Publication requires validation and is atomic | `publication_requires_validation_and_is_reversible` | pass |
| 10 | Unpublished content invisible by id, listing and search | `drafts_and_quarantined_books_are_invisible` | pass |
| 11 | Cache bounded and invalidated on state change | `cache_is_bounded_and_reused`, `Database::publish` | pass |
| 12 | WAL growth bounded, checkpoint works | `wal_can_be_checkpointed_after_reads_finish`, autocheckpoint 1000 pages | pass |
| 13 | Crash recovery after an interrupted write | — | **not run**; see deviations |

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| N-8 | met | keyset only; benchmark |
| N-10 | met (catalogue class) | semaphore + 503 test |
| S-11 | met | publication transaction + test |
| S-13 | met | short read transactions; no transaction crosses a request |
| P-1, P-2, P-3, P-9, P-11 | met (API level) | `crates/lectern-api/tests/api.rs` |
| O-6 | met | WAL mode test, checkpoint test, runbook §3 |

## Deviations from the plan

- **Crash recovery was not tested by killing the writer mid-transaction.** The property is
  guaranteed by SQLite's WAL and by publication being a single transaction, but "guaranteed
  by design" is not "observed". Added to Phase 9's failure-injection drills (`docs/runbook.md`
  §6) instead of being claimed here.
- `wal_can_be_checkpointed_after_reads_finish` asserts the WAL file is small after
  `TRUNCATE`, not that a specific byte count is reached; asserting an exact size would be a
  brittle test of SQLite's internals.
- The metadata cache uses an O(capacity) eviction scan rather than an intrusive LRU list.
  Recorded in `docs/database.md` §6; the capacity invariant is tested, the constant factor
  is not.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| FTS5 body search | Phase 5 |
| Page size / cache sweep | Phase 8 |
| Crash recovery drill | Phase 9 |
| Warm-cache-only measurements (no cold-cache run) | Phase 8 |
| No HTTP-level load test | Phase 8 |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: —
