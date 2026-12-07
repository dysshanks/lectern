---
status: draft
phase: 9
updated: 2026-12-07
evidence: docs/gates/phase-9.md
---

# Implementation plan

Ten phases. Each phase has tasks, a deliverable set (markdown + code), and an exit
gate that a human signs in `docs/gates/phase-N.md`. **No phase starts before the
previous gate record exists.** Task IDs are stable; refer to them in commits and
reports.

Legend: `→` deliverable, `⊘` blocked by, `✔` gate condition.

## Progress (2026-12-07)

| Phase | State | Evidence |
| --- | --- | --- |
| 0 | implemented, gate proposed | `docs/gates/phase-0.md`; ADRs 0001–0005 accepted, three with deferred A/B measurement and explicit revisit triggers |
| 1 | artefacts complete, host execution not run | `docs/gates/phase-1.md`; unit, nftables and runbook written, nothing installed |
| 2 | implemented and verified | `docs/gates/phase-2.md`; 31 tests, clippy clean, smoke test, SIGTERM drain |
| 3 | implemented and verified | `docs/gates/phase-3.md`; plans captured, keyset benchmark, WAL and publication tests |
| 4 | implemented; conformance vector committed | `docs/gates/phase-4.md`; `lake build` clean, no `sorry`, Rust matches the pagination vector |
| 5 | pages and build complete; no-JS and browser checks not met | `docs/gates/phase-5.md`; `scripts/build-web.sh` passes |
| 6 | delivery implemented; benchmarks not run | `docs/gates/phase-6.md`; range/ETag/416 matrix passes |
| 7 | admin and worker implemented; sandbox partial | `docs/gates/phase-7.md`; upload → validate → publish → serve tested |
| 8 | delivery benchmarked on loopback; load test not run | `docs/gates/phase-8.md`; `BENCH-pdf-001` |
| 9 | audits and backup implemented; fuzzing, clean-VM restore and external review not run | `docs/gates/phase-9.md`; `deny.toml`, `crates/lectern-backup` |

The phase order was waived once, at the user's instruction, to implement through Phase 3
before the Phase 0 gate was signed. Gate records state that explicitly.

---

## Phase 0 — Research and architecture decisions

Goal: replace every guess with a recorded decision and a measurement plan. No
production code. Spikes are allowed and must be deleted or left under
`docs/spikes/` as described (not shipped).

| ID | Task | Deliverable | Blocked by |
| --- | --- | --- | --- |
| P0-T1 | Pin toolchains: `rust-toolchain.toml`, `formal/lean-toolchain`, Node version for the frontend. | config + `docs/architecture.md` stub | — |
| P0-T2 | Baseline requirement register and traceability rules. | `docs/requirements.md` | — |
| P0-T3 | Resolve ADR-0001 (Axum vs minimal Hyper/Tower). | `docs/adr/0001-http-stack.md` | P0-T1 |
| P0-T4 | Resolve ADR-0002 (`rusqlite` vs `sqlx` vs `libsql`). | `docs/adr/0002-sqlite-access.md` | P0-T1 |
| P0-T5 | Resolve ADR-0003 (SQLite WAL vs PostgreSQL). | `docs/adr/0003-database-engine.md` | P0-T1 |
| P0-T6 | Resolve ADR-0004 (async streaming vs `sendfile`). | `docs/adr/0004-file-transfer.md` | P0-T1 |
| P0-T7 | Resolve ADR-0005 (Lean 4 verification scope and non-goals). | `docs/adr/0005-verification-scope.md` | P0-T2 |
| P0-T8 | Numeric performance budget: latency, RSS, CPU/MB, concurrency levels, and the link-capacity measurement method. | `docs/performance-budget.md` | P0-T3..T6 |
| P0-T9 | Draft schema, query inventory and index plan, with expected access paths per query. | `docs/database.md` (design section only) | P0-T4, T5 |
| P0-T10 | Storage layout, volume registry concept, ID and checksum scheme, capacity allocation against `C-1`. | `docs/storage.md` | P0-T5 |
| P0-T11 | Threat model: trust boundaries, assets, abuse cases, and which requirement each mitigates. | `docs/security.md` | P0-T2 |
| P0-T12 | Benchmark methodology and dataset generator design (realistic title/author distributions, clustered and uniform sets, 1k/5k/10k sizes). | `docs/testing.md` §5–6, `tests/fixtures/README.md` | P0-T8 |
| P0-T13 | Reproducible baseline harness plan: what is measured first, on what hardware, with what controls. | `docs/performance-budget.md` §baseline | P0-T12 |
| P0-T14 | Inspect Proxmox storage backend and record available disks, filesystem, alignment and snapshot capability. | `docs/storage.md` §host | — |
| P0-T15 | Research the actual public entry path (Tailscale Funnel limits, TLS termination point) and record measured expectations. | `docs/network.md` | — |
| P0-T16 | Establish the lint gate: `clippy.toml`, `tools/policy-lint`, `docs/lint-policy.md`, self-test fixtures. Add rules as crates land. | `docs/lint-policy.md` | — |

✔ **Gate 0:** ADR-0001…0005 all `accepted` with linked evidence; `performance-budget.md`
contains numbers with justification; no requirement in `docs/requirements.md` left as
`open` without an owning phase; `docs/spikes/` contains no code that ships;
`scripts/lint.sh` exits 0 and `scripts/lint-selftest.sh` proves every rule fires.

---

## Phase 1 — Minimal infrastructure

| ID | Task | Deliverable |
| --- | --- | --- |
| P1-T1 | Debian 13 minimal VM per the spec (4 vCPU, 8 GB, VirtIO, host CPU type), documented as reproducible steps. | `docs/deployment.md` §provision |
| P1-T2 | Filesystem layout under `/srv/lectern/` with ownership and permissions. | `docs/deployment.md` §layout |
| P1-T3 | systemd units for server and worker with hardening (`ProtectSystem`, `NoNewPrivileges`, `PrivateTmp`, memory limits). | `infrastructure/systemd/*` |
| P1-T4 | Tailscale Funnel for the public entry point; admin access only over the tailnet. | `docs/deployment.md` §access |
| P1-T5 | Host firewall: only the tunnel agent and SSH from the tailnet are reachable. | `docs/deployment.md` §firewall |
| P1-T6 | Log rotation, journald configuration, basic resource monitoring and disk alerts. | `docs/runbook.md` |
| P1-T7 | Reboot and failure drill: service returns, data intact, tunnel re-establishes. | `docs/runbook.md` §drills |

✔ **Gate 1:** a static health response is reachable over the public tunnel; the admin
port is unreachable publicly and reachable over the tailnet; after `reboot` the service
and tunnel return without manual steps; drill recorded.

---

## Phase 2 — Core server skeleton

| ID | Task | Deliverable |
| --- | --- | --- |
| P2-T1 | Workspace layout per spec (`crates/*`), `#![forbid(unsafe_code)]`, shared error type, config loading with fail-fast validation (`O-7`). | `docs/architecture.md` |
| P2-T2 | Axum/Hyper/Tower app: routing, middleware stack, request IDs, structured `tracing`. | `docs/architecture.md` §request |
| P2-T3 | Static file serving for the frontend bundle with correct caching headers. | `docs/frontend.md` stub |
| P2-T4 | Health and readiness endpoints; version/build metadata. | `docs/runbook.md` |
| P2-T5 | Graceful shutdown: stop accepting, drain in-flight, bounded deadline (`O-5`). | integration test |
| P2-T6 | Concurrency limit layer per request class with predictable rejection (`S-8`, `N-10`). | `docs/architecture.md` §limits |
| P2-T7 | Panic and error containment: no request can take down the process. | fuzz-lite test |
| P2-T8 | Wire the gate into tests: `tests/policy.rs` runs policy-lint over the workspace, and the `clippy.toml` entries are verified against real crates. | `tests/policy.rs`, CI |

✔ **Gate 2:** `cargo test`/`clippy`/`deny` clean; shutdown drains under load; limits
reject with a documented status instead of queueing unboundedly; no `unsafe` in the
workspace; policy lints run inside `cargo test`, so a shortcut fails the test suite
and not only the CI script.

---

## Phase 3 — SQLite catalogue

| ID | Task | Deliverable |
| --- | --- | --- |
| P3-T1 | Schema and migrations (books, authors, book_authors, categories, book_categories, collections, files/volumes, publication state, audit). | `docs/database.md` §schema |
| P3-T2 | WAL configuration, `busy_timeout`, synchronous mode, page size decision with measurement. | `docs/database.md` §pragmas |
| P3-T3 | Bounded read pool + single write coordinator with a bounded queue (`S-13`, `N-10`). | `docs/database.md` §concurrency |
| P3-T4 | Prepared statements for every catalogue query; no N+1; no full scans on hot paths. | `docs/database.md` §queries |
| P3-T5 | Keyset pagination with deterministic ordering and a stable cursor (`N-8`, `V-4`). | integration + benchmark |
| P3-T6 | `EXPLAIN QUERY PLAN` capture for each hot query, committed and reviewed. | `docs/database.md` §plans |
| P3-T7 | Benchmarks: keyset vs offset, index coverage, cache size/page size sweep on the generated dataset. | `docs/benchmarks/results/*` |
| P3-T8 | In-memory metadata cache for immutable published records, with a bounded entry count and explicit budget. | `docs/architecture.md` §cache |
| P3-T9 | WAL growth and checkpoint behaviour observed under long reads (`O-6`, `S-13`). | `docs/runbook.md` |

✔ **Gate 3:** every hot query has a captured plan with no `SCAN` on the catalogue;
keyset pagination matches reference results exactly and is benchmarked against
`OFFSET`; concurrent readers tested during writes; WAL behaviour documented with
numbers; crash/recovery test passes.

---

## Phase 4 — Formal verification

| ID | Task | Deliverable |
| --- | --- | --- |
| P4-T1 | Lean project bootstrap per [formal-verification.md](formal-verification.md); CI builds all modules. | `formal/` |
| P4-T2 | Search correctness: ordered index lookup equals reference linear filter; prefix completeness; sort and dedupe properties. | `formal/Lectern/Search.lean` |
| P4-T3 | Pagination: cursor monotonicity, no duplicates, no gaps under a fixed snapshot, bounded page size, termination. | `formal/Lectern/Pagination.lean` |
| P4-T4 | Cache: capacity invariant and eviction correctness. | `formal/Lectern/Cache.lean` |
| P4-T5 | Storage/publication: unique storage-key mapping, no exposure of unvalidated file, monotone publish state machine. | `formal/Lectern/Storage.lean` |
| P4-T6 | Complexity: comparison-count bounds for linear and binary search, sorting bound, keyset traversal bound — with stated assumptions. | `formal/Lectern/Complexity.lean` |
| P4-T7 | Conformance harness: Lean-emitted golden vectors consumed by Rust tests (`V-3`). | `formal/Main.lean`, `conformance/`, `crates/lectern-database/tests/conformance.rs` |
| P4-T8 | `sorry` audit script wired into CI with an explicit allowlist file and justification per entry. | `scripts/check-sorry.sh` |

✔ **Gate 4:** `lake build` clean; zero `sorry` outside the justified allowlist;
conformance tests fail if Rust diverges from the specification; each theorem's
assumptions written down next to it.

---

## Phase 5 — Catalogue frontend

| ID | Task | Deliverable |
| --- | --- | --- |
| P5-T1 | Static HTML templates and minimal CSS; semantic markup, no SPA runtime. | `web/` + `docs/frontend.md` |
| P5-T2 | Catalogue listing with keyset pagination controls. | integration |
| P5-T3 | Search UI (title/author/category/prefix) with empty and error states. | integration |
| P5-T4 | Book detail, author pages, category pages, collections. | integration |
| P5-T5 | Accessibility pass: keyboard navigation, focus order, contrast, labels. | `docs/frontend.md` §a11y |
| P5-T6 | Progressive enhancement: pages work without JavaScript; JS adds only interaction. | manual |
| P5-T7 | TypeScript build pipeline producing small, cache-busted assets. | `docs/frontend.md` §build |

✔ **Gate 5:** all catalogue journeys work against real seeded data with JS disabled;
pagination is deterministic; no layout depends on client-side rendering.

---

## Phase 6 — PDF delivery

| ID | Task | Deliverable |
| --- | --- | --- |
| P6-T1 | Storage resolution: book → published file → path via volume registry, with checksum verification policy. | `docs/pdf-delivery.md` |
| P6-T2 | Range request handling: open, closed, suffix, unsatisfiable, multiple-range rejection; correct `206`, `Content-Range`, `Content-Length`. | unit matrix (`S-5`) |
| P6-T3 | `ETag`/`Last-Modified` and conditional requests, plus cache header policy for immutable content. | integration |
| P6-T4 | Bounded chunked streaming with per-transfer and global concurrency limits (`N-9`, `N-10`). | `docs/pdf-delivery.md` §limits |
| P6-T5 | PDF.js reader integration with page navigation and progress for large files. | `docs/frontend.md` §reader |
| P6-T6 | Benchmark: first-byte latency, throughput, RSS and CPU/MB at 1/10/50 concurrent transfers of a 200 MB file. | `docs/benchmarks/results/*` |
| P6-T7 | Measured comparison of the chosen transfer path against the ADR-0004 runner-up. | `docs/adr/0004-file-transfer.md` §evidence |

✔ **Gate 6:** range matrix passes; 50 concurrent 200 MB transfers stay within the RSS
budget; aborted client connections release resources; no path reads a full PDF into
memory; measured numbers linked from `docs/pdf-delivery.md`.

---

## Phase 7 — Administration and worker

| ID | Task | Deliverable |
| --- | --- | --- |
| P7-T1 | Admin authentication (single operator, strong credential, session or token strategy documented). | `docs/administration.md` §auth |
| P7-T2 | Upload endpoint with streaming write to `staging/`, size and type limits before and during transfer (`S-14`). | integration |
| P7-T3 | Worker pipeline: quarantine → validate → extract metadata/cover → publish, as an explicit state machine with resumability. | `docs/administration.md` §pipeline |
| P7-T4 | Sandboxing: resource limits, timeouts, no network, no script execution (`S-6`). | `docs/security.md` §worker |
| P7-T5 | Publication transaction: atomic state change, checksum recorded, no exposure before validation (`S-11`, `V-5`). | property + failure injection |
| P7-T6 | Metadata editing, unpublish, and audit trail. | integration |
| P7-T7 | Failure injection: kill the worker mid-publish; corrupt a file; verify recovery and no leaked staging. | `docs/runbook.md` §drills |

✔ **Gate 7:** unpublished and quarantined files are unreachable by every route tested;
a killed worker never leaves a half-published record; uploads over the limit are
rejected without buffering; audit trail records every mutation.

---

## Phase 8 — Performance engineering

| ID | Task | Deliverable |
| --- | --- | --- |
| P8-T1 | Profile the real workload (CPU, allocation, syscalls, lock contention) and write down where time goes. | `docs/performance.md` §profile |
| P8-T2 | Load tests at 25/50/100/250/500 simulated users per [testing.md](testing.md) §7, recording p50/p95/p99, RSS, CPU, errors, bandwidth. | `docs/benchmarks/results/*` |
| P8-T3 | Identify the limiting resource (link, TLS/tunnel, disk, CPU, memory) with evidence, not inference. | `docs/performance.md` §bottleneck |
| P8-T4 | Apply only measured improvements; each one gets a record and a revert criterion. | `docs/performance.md` §changes |
| P8-T5 | Verify worker impact on reader latency (`N-7`). | A/B result |
| P8-T6 | Update the numeric budget with achieved values and the remaining headroom. | `docs/performance-budget.md` §achieved |

✔ **Gate 8:** the bottleneck is named with measurements; every claimed improvement has
before/after records on identical hardware and datasets; documented capacity is honest
about the public tunnel and link.

---

## Phase 9 — Security and production

| ID | Task | Deliverable |
| --- | --- | --- |
| P9-T1 | Dependency audit: `cargo deny`/`audit` clean, `unsafe` inventory complete, licences verified. | `docs/dependency-log.md` |
| P9-T2 | Fuzzing campaign for upload handling, metadata parsing and range headers; corpus retained. | `docs/security.md` §fuzzing |
| P9-T3 | Failure injection sweep: disk full, DB locked, tunnel down, OOM under limits. | `docs/runbook.md` §drills |
| P9-T4 | Backup implementation and a full timed restore onto a clean VM (`O-2`). | `docs/backup-restore.md` |
| P9-T5 | External review of the public surface; fix or document every finding. | `docs/security-review.md` |
| P9-T6 | Launch checklist against `docs/gates/release.md`. | gate record |

✔ **Gate 9 / release:** every row in `docs/gates/release.md` passes with linked
evidence, including a restore that was actually performed and a public-surface review.

---

## Traceability rule

At the end of each phase, every requirement touched by that phase must move from
`open` to `met` with an evidence link, or stay `open` with a note naming the next
task. A phase gate record is invalid if it claims a requirement without that link.
