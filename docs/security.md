---
status: active
phase: 9
updated: 2026-12-07
evidence: docs/security-review.md
---

# Security model

Scope of this document: what is implemented through Phase 7, what is deliberately not
yet defended, and which requirement each control answers. Phase 9 must extend it with
fuzzing results, a dependency audit and an external review of the public surface.

## 1. Trust boundaries

| Boundary | Inside | Outside | Crossing control |
| --- | --- | --- | --- |
| Public internet → tunnel | nothing | tunnel | TLS terminated by Tailscale Funnel; only 443 exposed |
| Tunnel → VM | loopback HTTP | remote clients | listener on `127.0.0.1:8080`; nftables drops everything else |
| VM → tailnet | admin, SSH | operator | tailnet identity; no public SSH |
| API → database | process memory | local file | read-only connections for reads; one writer thread |
| API → content | storage root | published files | `published_file` lookup, generated key validated by type; only `published/` is read |
| Admin → API | bearer token | operator | constant-time compare; `503` when unset |
| Worker → untrusted PDF | separate process | upload | private network, memory/task caps, signature + trailer + SHA-256 |

## 2. Threats and current controls

| Threat | Control | Requirement | Status |
| --- | --- | --- | --- |
| SQL injection through query assembly | All SQL static, bound parameters, `format!`-built SQL is a lint error (`L009`) | `S-1`, `V-3` | implemented |
| Path traversal into content | `StorageKey` type rejects separators, `..`, absolute paths, leading dots; delivery resolves only a numeric book id | `S-4` | implemented |
| Range-header abuse / aborted streams | Single-range parser rejects multi-range; the transfer permit lives in the body, so an abort releases the slot | `S-5`, `S-8` | implemented; no abuse load test |
| Oversized upload | `Content-Length` check, counted stream, 413, staging file removed | `S-14` | implemented |
| Unauthenticated admin request | Bearer middleware on the admin router; 401; 503 when no token is configured | `S-9` | implemented |
| Malicious PDF | Worker validates signature/trailer/size and hashes; no parser or renderer exists | `S-6` | partial: no OS sandbox |
| Unpublished document exposure | Every read query filters `state = 'published'`; detail returns `404`, never `403`; test asserts drafts are invisible by id, listing and search | `P-9` | implemented |
| Publication exposing an unvalidated file | Publish requires the file row in `validated`; book and file states change in one transaction; order is register → validate → publish | `S-11` | implemented |
| Overload exhausting memory or file descriptors | Bounded read pool, bounded writer queue, per-class semaphore with `503` + `Retry-After`; unbounded `tokio::spawn` is a lint error (`L007`) | `S-8`, `N-10` | implemented |
| Panic crashing a request or the process | `unwrap`/`expect`/`panic!` in production code are lint errors (`L004`, `L005`); error paths return typed errors | `S-15` | implemented (no `panic = "abort"` yet; Phase 9 decides) |
| Malformed input to the API | Query/path parameters validated (`limit`, cursor hex, slug alphabet, id positivity); tests assert `400`/`404` | `S-5` (partially), `S-15` | implemented |
| Cursor forgery | Cursors are only a position hint; the query is parameterised and bounded by `page_size_max`, so a crafted cursor cannot widen a response | `N-8` | implemented |
| Dependency compromise | Pinned `Cargo.lock`, dependency log, no unapproved additions; `cargo deny`/`audit` wiring is Phase 9 | `S-2`, `S-3` | partially |
| Log injection / secrets in logs | Structured `tracing` fields; no request bodies logged; errors logged with detail but responses are generic | `S-9` | implemented informally |

## 3. Unsafe code inventory

- Workspace: `#![forbid(unsafe_code)]` in every crate plus `[workspace.lints.rust]
  unsafe_code = "forbid"`. Zero `unsafe` blocks. Enforced by the compiler, and `unsafe`
  is a lint error in its own right (`L001`, `L002`).
- Dependencies with native code: `rusqlite` → `libsqlite3-sys`, which compiles the bundled
  C SQLite. This is the one native dependency and is recorded in
  `docs/dependency-log.md`.
- No FFI of our own, no custom allocator, no raw pointers, no `transmute` (`L003`).

## 4. Worker

The worker runs as a separate process under `infrastructure/systemd/lectern-worker.service`:
unprivileged, `PrivateNetwork=yes`, `ProtectSystem=strict`, `MemoryMax=1G`, `TasksMax=64`,
writable paths limited to staging, quarantine, published and the database. It never
executes document content and contains no PDF renderer.

This is **containment, not a sandbox**. Missing: seccomp, user/mount namespaces, per-job
CPU/wall-clock limits, and a memory limit inside the process (only the unit's `MemoryMax`).
A parser bug could still exhaust the worker's memory; it could not reach the network or
write outside the storage tree. The gap is recorded rather than described as solved.

## 5. Not yet defended (and therefore not claimed)

| Gap | Owner |
| --- | --- |
| Worker sandbox (seccomp, namespaces, time/CPU limits) | Phase 9 (`S-6`) |
| Read-time checksum re-verification (bit rot) | Phase 9 (`S-10`) |
| Rate limiting per client | Phase 8 (`N-10`) |
| Admin routes excluded from the public tunnel at the network layer | Phase 9 (`S-7`) |
| Upload fuzzing and malicious-PDF corpus | Phase 9 (`V-5`) |
| `cargo deny` / `cargo audit` in CI | Phase 9 (`S-2`, `S-3`) |
| Backup confidentiality and restore verification | Phase 9 (`O-2`) |

The public surface now serves PDF bytes and accepts authenticated uploads, so the gaps in
this list are load-bearing rather than theoretical. In particular, admin routes share the
same listener as public reads; excluding them at the tunnel or reverse-proxy layer is
`S-7` work and has not been done.

## 6. Audits and fuzzing (2026-12-07)

| Check | Result |
| --- | --- |
| `cargo deny check` | advisories, bans, licences and sources all clean (`deny.toml`) |
| `cargo audit` | 0 vulnerabilities across 107 crates (RustSec database, 1,627 advisories) |
| `unsafe` | zero in workspace crates; one native dependency (`rusqlite`/bundled SQLite) |
| Fuzz targets | `fuzz/fuzz_targets/{range_header,cursor,storage_key}.rs`; **never executed** |
| Backup integrity | hashes verified before restore; a corrupt backup writes nothing (test) |
| External review | **not done**; `docs/security-review.md` is self-authored |

Fuzzing is a plan, not a result: `cargo fuzz` is not installed in this environment, and no
corpus is committed. `V-5` and `P9-T2` remain open.
