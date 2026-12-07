---
status: active
phase: 3
updated: 2026-12-07
evidence: Cargo.lock
---

# Dependency log

Policy: every dependency needs a reason, and the reason must be better than "it was
convenient". Add an entry in the same change as the dependency (`AGENTS.md` rule 3).

Resolved tree: 204 entries (normal dependencies, whole workspace), 10 direct crates.
Licences below are as declared by the crates; `cargo deny` will verify them mechanically in
Phase 9 (`S-2`).

## Direct dependencies

| Crate | Version | Used by | Purpose | `unsafe` | Native | Licence | `std` alternative? |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `axum` | 0.8.9 | api, cli | HTTP routing and extractors | no | no | MIT | No: writing routing/bodies by hand is more code to audit (ADR-0001) |
| `tokio` | 1.54.1 | all | Async runtime, signals, channels, fs, time | no | no | MIT | No: there is no `std` async I/O |
| `tower-http` | 0.7.1 | api | Static file service, request tracing | no | no | MIT | Partially: `ServeDir` is non-trivial to replace correctly |
| `rusqlite` | 0.43.0 | database | SQLite bindings | no (`unsafe` internals + FFI) | **yes** (`libsqlite3-sys`, bundled C) | MIT | No: SQLite has no `std` equivalent |
| `serde` | 1.0.229 | database, api | JSON serialisation of read models | no | no | MIT/Apache-2.0 | No: hand-written JSON would be a bug farm |
| `thiserror` | 2.0.21 | core, database, cli | Derive `Error` for typed errors | no | no | MIT/Apache-2.0 | Partially: manual `Display` impls, not worth it |
| `tracing` | 0.1.44 | api, cli | Structured logging | no | no | MIT | No |
| `tracing-subscriber` | 0.3.23 | cli | Log filtering and formatting | no | no | MIT | No |

Dev-only: `tower` (0.5, `ServiceExt::oneshot` for router tests), `serde_json` (parsing test
responses). Never compiled into the production binary.

Internal crates are path dependencies (`lectern-core`, `lectern-database`, `lectern-api`),
not published packages.

## The one native dependency

`rusqlite` → `libsqlite3-sys` with the `bundled` feature compiles SQLite's C source into the
binary. This is deliberate:

- No system SQLite version skew between dev and production.
- SQLite is the most widely deployed database engine in existence and is in the public
  domain; its C is not reviewable by us, but it is also not ours to reimplement.
- It is the only `unsafe` boundary in the build. Our crates still `forbid(unsafe_code)`;
  the boundary is the crate's, documented here rather than hidden.

## Explicitly rejected

| Candidate | Why not |
| --- | --- |
| `sqlx` | Async + query macros, but a much larger tree and less direct control over the exact SQL and plans we review (ADR-0002) |
| `diesel` | ORM hides the plans Phase 3 exists to inspect |
| `chrono` / `time` | Not needed: SQLite's `strftime` produces ISO-8601 timestamps and ordering uses ids, not clocks |
| `rand` | The dataset generator uses a 20-line xorshift; a dependency would be larger than the need |
| `anyhow` in library crates | Typed errors are mapped to status codes; `anyhow` erases exactly the information the API needs |
| `tower-http` compression | Not until a measurement shows JSON/brotli matters; PDFs are already compressed |
| `notify` / file watchers | Static assets are deployed, not hot-reloaded |

## Audit status

| Check | Status |
| --- | --- |
| `Cargo.lock` committed and pinned | yes |
| Unsafe usage inventoried | yes (above); `cargo geiger` run deferred to Phase 9 |
| `cargo deny` (advisories, licences, bans, sources) | Phase 9 (`S-2`) |
| `cargo audit` in CI | Phase 9 (`S-3`) |
| Licence compatibility review | Phase 9; declared licences above are all permissive |
