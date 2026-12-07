---
status: accepted
phase: 0
updated: 2026-12-07
evidence: docs/database.md
---

# ADR-0002 — SQLite access layer

**Status:** accepted (2026-12-07)
**Requirement IDs:** N-8, S-1, S-13, V-3, C-3

## Context

The workload is read-heavy with a single writer. Access must be wrapped in safe Rust,
support prepared statements, explicit transactions, and let us hold a bounded pool of
read-only connections distinct from the writer.

The constraint that matters most: **we must be able to state exactly which SQL runs and
when.** A query builder that assembles SQL at runtime makes query-plan review and
`EXPLAIN QUERY PLAN` capture harder to guarantee, which conflicts with `N-8` and the
Phase 3 gate.

## Options

| Option | Strength | Cost / risk |
| --- | --- | --- |
| `rusqlite` (bundled SQLite) | Direct C API, compile-time-checked statements, precise pragma control, no async runtime coupling, small dependency tree | Blocking API; requires `spawn_blocking` discipline or a dedicated thread pool |
| `sqlx` (SQLite) | Async, compile-time query checking, migrations tooling | Additional abstraction layer; dynamic queries can bypass compile-time checks; pulls a large dependency graph |
| `libsql` | SQLite fork with replication | Fork-specific behaviour, larger surface, replication we do not need on one host |
| `tokio-rusqlite` on top of `rusqlite` | Async ergonomics with `rusqlite` underneath | One more layer; ownership of the pool decision moves into a crate |

## Evaluation

Build a throwaway spike (documented in `docs/spikes/`, then deleted from `ship` code):

1. Same schema, same five hot queries, prepared once and reused.
2. Read path: 8 read connections, WAL, `busy_timeout` set, 1,000 mixed catalogue reads.
3. Write path: single writer thread with a bounded channel, 100 metadata updates.
4. Capture the dependency tree size and any `unsafe`/native code per option
   (`cargo tree`, `cargo geiger` or `cargo deny` output).

Record: `docs/benchmarks/results/BENCH-sqlite-access-001.md`.

## Decision

**Accepted: `rusqlite` 0.43 with a bounded `spawn_blocking` read pool and one writer
thread.**

Evidence: every statement is static text in `crates/lectern-database/src/queries.rs`, and
all six hot plans are captured in `docs/database.md` §3 with `USING INDEX` or rowid access
and no `SCAN books`. The pool is ~60 lines with one permit per query; the writer is one
thread with a bounded `tokio::mpsc` queue and a oneshot reply.

A `sqlx` spike was not run. That is a deviation from this ADR's own evaluation plan, and it
is recorded in `docs/gates/phase-0.md`: the deciding factor was reviewability of the exact
SQL and plans, which `N-8` and the query-plan test depend on, not a throughput claim.

## Consequences

- All SQL is static text with bound parameters; no runtime string assembly from user
  input.
- Blocking calls never run on the async runtime's core threads.
- Migration tooling must be chosen or written; `rusqlite` provides none. Decision goes
  into `docs/database.md`.
- Connection count becomes an explicit configuration value with a documented ceiling.

## Revisit if

- Migration or query-checking ergonomics cost more engineering time than the abstraction
  saves.
- A required SQLite feature (for example a newer FTS tokenizer) is unavailable in the
  bundled version.
