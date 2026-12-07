---
status: accepted
phase: 0
updated: 2026-12-07
evidence: docs/benchmarks/results/BENCH-db-001.md
---

# ADR-0003 — Database engine: SQLite WAL vs PostgreSQL

**Status:** accepted (2026-12-07)
**Requirement IDs:** C-4, C-5, N-8, S-13, O-6, C-3

## Context

One host, one writer, thousands of documents, read traffic dominated by catalogue
metadata. Large PDFs live on the filesystem, never in the database. There is no
multi-node requirement and no second application writing concurrently.

SQLite's WAL mode allows concurrent readers with one writer — a good fit for a curated
library. PostgreSQL offers richer concurrency, but adds a server process, memory tuning
surface, upgrades and backup complexity that must be justified by measurement.

## Options

| Option | Strength | Cost / risk |
| --- | --- | --- |
| SQLite + WAL | Zero server process, single file, trivial backup/restore, excellent read latency on local disk, tiny memory floor | One writer at a time; WAL growth must be monitored; must stay on a local filesystem (no NFS) |
| PostgreSQL | MVCC, concurrent writers, mature tooling | Extra service to run, patch, tune, back up; more RAM; raises operational cost with no measured benefit at this scale |

## Evaluation

Both on the same VM and dataset (`clustered-10k`, `uniform-10k`):

1. Catalogue listing with keyset pagination, 20 rows.
2. Book detail with authors and categories joined.
3. Prefix search.
4. Mixed read load at 100 concurrent readers.
5. One writer committing metadata updates while readers run; measure reader p99 impact.
6. Cold-start behaviour and memory floor for each.

Also measured: time to back up and restore the whole catalogue, because that is an
operational requirement (`O-2`), not a footnote.

Record: `docs/benchmarks/results/BENCH-engine-001.md`.## Decision

**Accepted: SQLite in WAL mode.**

Evidence (`docs/benchmarks/results/BENCH-db-001.md`, `docs/database.md` §3, §7):

- 30 µs per 50-row keyset page on 10,000 books, flat with depth.
- 171 ms to bulk-insert 10,000 published rows in one transaction.
- 4.79 MB on disk for 10,000 books with files, authors and categories — entire catalogue in
  the OS page cache.
- WAL verified by test; `PRAGMA wal_checkpoint(TRUNCATE)` verified to leave no meaningful
  WAL file.
- Readers proceed during a concurrent write (`readers_keep_working_while_a_write_commits`).

PostgreSQL was **not** benchmarked. There is no second writer, no remote reader and no
replication requirement to measure; the comparison would price a hypothetical against a
service we would then have to operate and back up. The revisit triggers below are the
honest replacement for that missing benchmark.

## Consequences

- The database file lives on local storage; network filesystems are forbidden (`C-2`).
- WAL size and checkpoint behaviour become operational signals (`O-6`).
- Long reads must never straddle a client stream (`S-13`).
- If PostgreSQL is chosen, Phase 1 sizing and `docs/deployment.md` change materially.

## Revisit if

- Write latency or reader blocking exceeds the Phase 0 budget at the expected write rate.
- A second writer or a remote replica is required.
