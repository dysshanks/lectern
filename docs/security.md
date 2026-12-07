---
status: active
phase: 3
updated: 2026-12-07
evidence: docs/lint-policy.md
---

# Security model

Scope of this document: what is implemented through Phase 3, what is deliberately not
yet defended, and which requirement each control answers. Phase 9 must extend it with
fuzzing results, a dependency audit and an external review of the public surface.

## 1. Trust boundaries

| Boundary | Inside | Outside | Crossing control |
| --- | --- | --- | --- |
| Public internet → tunnel | nothing | tunnel | TLS terminated by Tailscale Funnel; only 443 exposed |
| Tunnel → VM | loopback HTTP | remote clients | listener on `127.0.0.1:8080`; nftables drops everything else |
| VM → tailnet | admin, SSH | operator | tailnet identity; no public SSH |
| API → database | process memory | local file | read-only connections for reads; one writer thread |
| API → content (Phase 6) | storage root | published files | storage key validated by type, not by string cleanup |
| Worker → untrusted PDF (Phase 7) | sandbox | upload | resource limits, no network, no script execution |

## 2. Threats and current controls

| Threat | Control | Requirement | Status |
| --- | --- | --- | --- |
| SQL injection through query assembly | All SQL static, bound parameters, `format!`-built SQL is a lint error (`L009`) | `S-1`, `V-3` | implemented |
| Path traversal into content | `StorageKey` type rejects separators, `..`, absolute paths, leading dots; test covers nine hostile inputs | `S-4` | implemented (type); file serving in Phase 6 |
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

## 4. Not yet defended (and therefore not claimed)

| Gap | Owner |
| --- | --- |
| Administrator authentication and authorisation | Phase 7 (`P-5`, `S-9`) |
| Upload size limits and streaming write | Phase 7 (`S-14`) |
| PDF parsing, malware surface, worker sandbox | Phase 7 (`S-6`) |
| Range-request abuse (many small ranges, aborted streams) | Phase 6 (`S-5`) |
| Rate limiting per client | Phase 6/8 (`N-10`) |
| Fuzzing campaigns and corpus retention | Phase 9 (`V-5`) |
| `cargo deny` / `cargo audit` in CI | Phase 9 (`S-2`, `S-3`) |
| Backup confidentiality and restore verification | Phase 9 (`O-2`) |

Anyone reading this list should conclude the same thing we did: **the public surface is
read-only JSON today.** That is the only reason the missing controls are not urgent, and
it stops being true the moment Phase 6 serves bytes or Phase 7 accepts uploads.
