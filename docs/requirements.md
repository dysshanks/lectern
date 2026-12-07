---
status: draft
phase: 9
updated: 2026-12-07
evidence: docs/gates/phase-9.md
---

# Requirement register

Every piece of work must trace to an ID here. If you cannot name the ID, you are not
supposed to be doing the work. Verification methods are defined in
[testing.md](testing.md); `ADR` means the evidence lives in a decision record.

Status values: `open` (not started), `met` (proven by linked evidence),
`blocked` (reason given), `dropped` (reason given, human-approved).

## Status after Phase 9 (2026-12-07)

| ID | Status | Evidence |
| --- | --- | --- |
| C-1…C-7 | unchanged | capacity arithmetic in `docs/storage.md` §5: 10,000 books at 200 MB does not fit 290 GB |
| P-1 | met | catalogue listing, deterministic ordering, pagination test |
| P-2 | met (title prefix) | prefix search; author and category listings; FTS5 deferred to Phase 5 |
| P-3 | met | detail endpoint + `web/src/book.ts` |
| P-4 | met (server + reader); no browser run | `/api/files/{id}`, PDF.js reader |
| P-5…P-8 | met | bearer auth, streamed upload, metadata patch, publish/unpublish tests |
| P-9 | met | drafts invisible by id, listing and search |
| P-10 | open | tables exist, no route |
| P-11 | met | author and category listing tests |
| P-12 | open | worker validates only; no metadata extraction, covers or thumbnails |
| N-1 | partial | SQL cost measured (30 µs/page); no HTTP load test yet |
| N-2 | partial | loopback TTFB p99 4.52 ms at 50 concurrent; not through the tunnel |
| N-3 | open | link capacity not measured; loopback only |
| N-5 | open | CPU per MB not measured |
| N-4 | partial | 18,080 KiB peak with ten 200 MB streams on loopback; no load test |
| N-6 | open | no load test run |
| N-7 | open | worker exists; A/B latency not measured |
| N-8 | met | keyset only; benchmark |
| N-9 | met | 64 KiB streamed chunks; `L006` forbids whole-file reads |
| N-10 | met (catalogue + transfers) | two semaphores; 503 + Retry-After test; permit held by the body |
| S-1 | met | `forbid(unsafe_code)` in every crate |
| S-2, S-3 | met (local) | `cargo deny` clean; `cargo audit` 0 vulnerabilities; CI wiring open |
| S-4 | met | `StorageKey` traversal tests; delivery resolves only by book id |
| S-5 | met | range matrix (9 cases) + 206/416 integration test |
| S-6 | partial | worker process + limits; no seccomp/namespaces |
| S-7 | partial | nftables + loopback bind written, not applied to a host |
| S-8 | met | bounded queues, 503 test |
| S-9 | met | admin middleware; 401/401/503 tests |
| S-10 | partial | SHA-256 recorded at validation and used as `ETag`; no read-time re-hash |
| S-11 | met | publication transaction + test |
| S-12 | met | uploads and downloads stream in bounded chunks |
| S-13 | met | short reads, no transaction across a request |
| S-14 | met | `Content-Length` + counted stream + staging cleanup |
| S-15 | open | fuzz targets added; no campaign run |
| V-1…V-3 | met (pagination) | `lake build`, sorry audit, conformance test |
| V-4 | partial | deterministic unit tests; `proptest` not yet added |
| V-5 | partial | publication state machine tested; fuzzing in Phase 9 |
| V-6 | open | no 25–500 user load test |
| V-7 | met | every performance claim links a benchmark record |
| O-1 | partial | server and worker units written, not installed |
| O-2 | partial | verified backup/restore + tests; no clean-VM timed restore |
| O-3 | open | documented expansion path, no second volume |
| O-4 | partial | structured logs + health/ready; no metrics export |
| O-5 | met | SIGTERM smoke test, exit 0 |
| O-6 | met | WAL mode and checkpoint tests |
| O-7 | met | startup validation and tests |

## Constraints — `C-`

| ID | Requirement | Verification |
| --- | --- | --- |
| C-1 | Total storage budget is 500 GB until additional local disks are added. | `docs/storage.md`, `O-3` |
| C-2 | Content lives on local VM storage; no NAS, no network filesystem for PDFs or SQLite. | `docs/storage.md` |
| C-3 | Recurring software cost is €0. | `docs/adr/` |
| C-4 | Hosted on Proxmox, self-managed, single host. | `docs/deployment.md` |
| C-5 | Public catalogue and reading are anonymous; uploads are admin-only. | `S-7`, `S-9` |
| C-6 | Collection size is 1,000–10,000 documents over its lifetime. | benchmark datasets |
| C-7 | Typical document is a 50–200 MB PDF. | benchmark datasets |

## Product — `P-`

| ID | Requirement | Verification |
| --- | --- | --- |
| P-1 | Anonymous visitors can browse the catalogue with deterministic ordering. | integration |
| P-2 | Search by title, author, category and title prefix; results paginated. | integration + `V-2` |
| P-3 | A book detail page shows all published metadata and a link to read. | integration |
| P-4 | Visitors can read a published PDF in the browser via PDF.js. | manual + e2e smoke |
| P-5 | Administrators authenticate before any write action. | integration |
| P-6 | Administrators can upload a PDF with metadata. | integration |
| P-7 | Administrators can edit metadata; changes are auditable. | integration |
| P-8 | Administrators can publish and unpublish a document. | integration + `V-5` |
| P-9 | Unpublished or quarantined documents are never retrievable, by ID or by path. | security tests |
| P-10 | Collections group books and are browsable. | integration |
| P-11 | Author and category pages list their books, paginated. | integration |
| P-12 | Covers and thumbnails are generated by the worker and served statically. | integration |

## Performance — `N-`

Numeric targets are **not invented here**. They are set in `docs/performance-budget.md`
during Phase 0 with justification, and must be concrete before Phase 8 measurement.

| ID | Requirement | Verification |
| --- | --- | --- |
| N-1 | Catalogue and detail endpoints meet their p99 latency budget under target load. | load test |
| N-2 | PDF first-byte latency meets its budget after the storage key is resolved. | load test |
| N-3 | PDF throughput approaches measured link capacity rather than the application being the limit. | load test + link measurement |
| N-4 | Resident memory stays within the configured budget at peak concurrency. | RSS sampling under load |
| N-5 | CPU cost per transferred megabyte is measured and recorded. | benchmark |
| N-6 | Error rate is near zero at the documented concurrency levels. | load test |
| N-7 | Worker activity does not measurably degrade reader latency. | A/B load test |
| N-8 | Catalogue pagination uses keyset cursors; no unbounded `OFFSET`. | query review + benchmark |
| N-9 | No request path buffers an entire PDF. | code review + RSS test |
| N-10 | Concurrency is bounded per class (catalogue, transfers, DB reads, jobs, uploads, per client). | load test + config review |

## Safety and security — `S-`

| ID | Requirement | Verification |
| --- | --- | --- |
| S-1 | Application crates deny `unsafe` code. | CI grep + clippy |
| S-2 | Dependencies using `unsafe` or native code are documented and audited. | `cargo deny`, `docs/dependency-log.md` |
| S-3 | Dependency advisories fail CI. | `cargo audit` |
| S-4 | Storage access rejects path traversal and untrusted path components. | security tests |
| S-5 | `Range` handling is correct for open, closed, suffix and unsatisfiable ranges. | unit matrix |
| S-6 | PDF parsing runs only in the worker, with size, time and memory limits. | code review + fuzz |
| S-7 | Admin surface is not reachable through the public entry point. | deployment test |
| S-8 | Bounded queues and backpressure reject excess work predictably instead of exhausting memory. | load test |
| S-9 | Authorisation checks happen server-side on every admin route. | security tests |
| S-10 | Content is addressed by generated storage IDs with SHA-256 checksums verified on read and publish. | integration |
| S-11 | A publication transition never exposes an unvalidated file. | `V-5` + failure-injection test |
| S-12 | No unbounded buffering of request or file bodies. | review + RSS test |
| S-13 | Read transactions are short; none is held during streaming. | code review + WAL test |
| S-14 | Uploads enforce configured size limits before and during transfer. | integration |
| S-15 | Malformed input cannot crash the API. | fuzzing |

## Verification — `V-`

| ID | Requirement | Verification |
| --- | --- | --- |
| V-1 | All Lean modules compile in CI. | `lake build` |
| V-2 | No `sorry` outside an explicitly approved list. | CI script |
| V-3 | Rust behaviour is checked against formally specified reference behaviour. | conformance tests |
| V-4 | Property tests cover parser, pagination, cursor and storage-key invariants. | `proptest` |
| V-5 | Publication and pagination state machines have invariant tests. | property + failure injection |
| V-6 | Load results at 25/50/100/250/500 users are documented or the stopping point is justified. | `docs/performance.md` |
| V-7 | Every performance claim links to a benchmark record. | ADR + gate review |

## Operational — `O-`

| ID | Requirement | Verification |
| --- | --- | --- |
| O-1 | Server and worker run as systemd units with restart policy and resource limits. | `docs/deployment.md` |
| O-2 | Backup procedure exists and a full restore has been performed and timed. | `docs/backup-restore.md` |
| O-3 | Adding a second local volume is documented and exercised without changing the public API. | test + doc |
| O-4 | Structured logs and health/metrics endpoints expose the documented signals. | `docs/runbook.md` |
| O-5 | Graceful shutdown drains in-flight requests and finishes or requeues jobs. | test |
| O-6 | WAL size and checkpoint behaviour are observable and alarmed. | `docs/runbook.md` |
| O-7 | Configuration is documented and validated at startup; invalid config fails fast. | unit |
