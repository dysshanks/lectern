---
status: active
phase: 3
updated: 2026-12-07
evidence: crates/lectern-api/src/lib.rs
---

# Architecture

## 1. One binary, explicit modes

`lectern` is one executable with modes rather than two programs that drift apart:

| Mode | Purpose | Status |
| --- | --- | --- |
| `lectern server` | Public catalogue and reads | implemented |
| `lectern migrate` | Apply migrations, checkpoint, exit | implemented |
| `lectern seed` | Deterministic dataset for demos and benchmarks | implemented, not exposed publicly |
| `lectern worker` | Upload validation and publication | Phase 7 |

## 2. Crates, and what each must not do

| Crate | Owns | Must not |
| --- | --- | --- |
| `lectern-core` | Config parsing/validation, `BookId`, `StorageKey`, cursor encoding, sort keys | Touch the database, the network or a clock |
| `lectern-database` | Schema/migrations, read pool, writer thread, all SQL, metadata cache | Know about HTTP, spawn tasks per request, or build SQL from input |
| `lectern-api` | Routing, parameter validation, error mapping, concurrency limits | Write SQL or hold a transaction across a response |
| `lectern-cli` | Wiring, signals, seeding | Contain business logic |

Boundaries are by responsibility, not by layer count. `lectern-core` has no async runtime,
so its rules stay testable and modellable in Lean later.

## 3. Read path

```text
TCP (127.0.0.1:8080)
  └─ axum / hyper
      └─ TraceLayer                       structured request logs
          └─ limit middleware             1 permit from the catalogue semaphore
              └─ handler                  validate limit + cursor, one db call
                  └─ Database::catalogue
                      └─ ReadPool         permit, then spawn_blocking
                          └─ prepared statement (WAL snapshot, read-only connection)
                              └─ JSON      no write, no full-table scan
```

Properties this shape buys:

- A request can only fail to acquire a permit **before** it does any work, and the failure
  is a deterministic `503` with `Retry-After`, not a queue (`S-8`).
- SQLite never blocks the async runtime: every query runs on a blocking thread with a
  pooled connection bounded by `LECTERN_READ_CONNECTIONS`.
- Reads run on read-only connections (`PRAGMA query_only = ON`), so an accidental write in
  a read path is a runtime error rather than a surprise.

## 4. Write path

```text
register_upload / publish / unpublish
  └─ bounded mpsc queue (LECTERN_WRITER_QUEUE)
      └─ writer thread (the only writable connection)
          └─ one transaction per operation
              └─ audit_log row + book/file state transition
  └─ after commit: invalidate the metadata cache entry
```

One writer is not a limitation to work around: it is SQLite's model. Making it explicit
means writes are serialised by design, `SQLITE_BUSY` is not part of normal operation, and
`PRAGMA wal_checkpoint` has a single owner.

## 5. Endpoints

| Method | Path | Notes |
| --- | --- | --- |
| `GET` | `/healthz` | Liveness only; no database access |
| `GET` | `/readyz` | `SELECT 1` through the read pool |
| `GET` | `/api/catalogue?limit&cursor` | Published books, keyset paginated |
| `GET` | `/api/search?q&limit&cursor` | Prefix match on the normalised sort key |
| `GET` | `/api/books/{id}` | Published detail; `404` for anything else |
| `GET` | `/api/authors/{id}/books` | Paginated |
| `GET` | `/api/categories/{slug}/books` | Paginated |
| `GET` | * | Static files from `LECTERN_STATIC_DIR`, otherwise `404` |

Errors are uniform: `{"error":{"code":"...","message":"..."}}`. Internal details are
logged, never returned.

## 6. Configuration

Environment only, validated at startup, fail-fast (`O-7`).

| Variable | Default | Constraint |
| --- | --- | --- |
| `LECTERN_BIND` | `127.0.0.1:8080` | loopback by default; public traffic arrives via the tunnel |
| `LECTERN_DB` | `/srv/lectern/db/lectern.sqlite` | local filesystem only (`C-2`) |
| `LECTERN_STORAGE_ROOT` | `/srv/lectern` | content layout root |
| `LECTERN_STATIC_DIR` | `web/dist` | missing directory is a 404, not a crash |
| `LECTERN_READ_CONNECTIONS` | `8` | 1–128 |
| `LECTERN_WRITER_QUEUE` | `64` | 1–4096 |
| `LECTERN_MAX_CATALOGUE_REQUESTS` | `128` | ≥ 1 |
| `LECTERN_MAX_TRANSFERS` | `64` | reserved for Phase 6 |
| `LECTERN_PAGE_SIZE` / `_MAX` | `25` / `100` | `page_size ≤ max ≤ 500` |
| `LECTERN_CACHE_CAPACITY` | `2048` | ≥ 1 |

Invalid values abort startup with the offending key and value. A server that silently
clamps a bad limit is a server whose behaviour nobody can predict.

## 7. Failure behaviour

| Failure | Response |
| --- | --- |
| Bad configuration | Process exits non-zero with a `tracing` error |
| Migration failure | Writer signals failure before the listener binds |
| Read pool exhausted | Requests wait for a permit (bounded queue of futures), never a new connection |
| Catalogue permits exhausted | `503` + `Retry-After: 1` |
| Database error | `500` with a generic body; full error logged with request ID |
| SIGTERM | Stop accepting, drain in flight, writer checkpoints WAL, exit 0 |

## 8. Deliberately absent

| Absent | Why |
| --- | --- |
| ORM | SQL is static and reviewed; an ORM would hide the query plans that Phase 3 exists to inspect |
| Async SQLite wrapper | `rusqlite` + `spawn_blocking` keeps the SQL visible and the dependency tree small (ADR-0002) |
| Cache with TTL | Published metadata is immutable; invalidation is explicit on publish/unpublish |
| Background task per request | Unbounded fan-out is banned (L007) |
| Public bind by default | The tunnel is the only public path (ADR-0004 / deployment) |

## 9. Known limitations (tracked, not hidden)

- The concurrency permit is released when the handler returns, so for Phase 6's streamed
  PDF bodies it must be attached to the body (`P6-T4`).
- No authentication or upload surface yet: those are Phase 7, and until then the only
  write path is the CLI seed harness.
- No PDF storage resolution or range serving yet (`P6-T1`…`T4`).
- `page_size_max` is capped at 500 because that is the largest limit the query-plan test
  asserts; raising it requires re-running `hot_queries_use_indexes_rather_than_scanning_books`.
