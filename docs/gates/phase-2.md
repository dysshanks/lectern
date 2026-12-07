---
status: proposed
phase: 2
updated: 2026-12-07
evidence: crates/lectern-api/tests/api.rs
---

# Phase 2 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | Workspace, `forbid(unsafe_code)`, shared errors, fail-fast config | `Cargo.toml`, `crates/lectern-core/src/config.rs` | pass |
| 2 | Axum/Hyper/Tower app with tracing and request lifecycle | `crates/lectern-api/src/lib.rs` | pass |
| 3 | Static file serving with a safe fallback | `crates/lectern-api/src/lib.rs` (`ServeDir` fallback) | pass (404 when absent) |
| 4 | Health and readiness endpoints | smoke test below | pass |
| 5 | Graceful shutdown drains and exits 0 | smoke test below | pass |
| 6 | Per-class concurrency limit with predictable rejection | `crates/lectern-api/src/limits.rs`, `exhausted_capacity_is_rejected_with_503_and_retry_after` | pass |
| 7 | No request can take down the process | no `unwrap`/`panic!` in production paths (`L004`, `L005`), typed errors | pass by construction; fuzzing is Phase 9 |
| 8 | `cargo fmt`, `clippy -D warnings`, tests clean | verification log | pass |
| 9 | Policy lints run inside `cargo test` | `crates/lectern-api/tests/policy.rs` | pass |

## Evidence: end-to-end smoke test

```text
seed exit=0
healthz: {"status":"ok","version":"0.1.0"}
readyz:  {"status":"ready","version":"0.1.0"}
catalogue: {"items":[…],"next_cursor":"656c656374726963206669656c64.25"}
search:    {"items":[],"next_cursor":null}      # dataset has no "the…" titles; not a fault
bad limit: 400
unknown:   404
server exit after SIGTERM=0
log: "lectern listening" → "shutdown signal received" → "shutdown complete"
```

Test suite: 31 tests passed, 0 failed. Clippy: 0 findings with `-D warnings`.

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| O-5 | met | SIGTERM smoke test, exit 0, drain log |
| O-7 | met | config validation unit tests |
| S-1 | met | `forbid(unsafe_code)` in every crate + workspace lint |
| S-8 | met | 503 + `Retry-After` test |
| V-7 | met | policies are measured/recorded, not asserted |

## Deviations from the plan

- The concurrency permit is released when the handler returns, which is correct for JSON
  but not yet for streamed bodies. Recorded in `docs/architecture.md` §9 and assigned to
  P6-T4 rather than silently accepted.
- Graceful shutdown was verified by hand (smoke script), not by an automated test. An
  automated restart test needs a supervisor; Phase 9's drills own that.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| Frontend bundle not served (no `web/dist` yet) | Phase 5 |
| No rate limiting per client | Phase 6/8 |
| `cargo deny` / `audit` not wired | Phase 9 |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: —
