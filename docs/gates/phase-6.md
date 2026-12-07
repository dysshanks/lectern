---
status: proposed
phase: 6
updated: 2026-12-07
evidence: crates/lectern-api/tests/api.rs
---

# Phase 6 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | Book → published file → path through the volume registry; quarantined rows return `404` | `files.rs`, `quarantined_bytes_are_not_served` | pass |
| 2 | Range matrix: closed, open-ended, suffix, clamped end, unsatisfiable, multiple rejected | `range.rs` tests (9 cases) | pass |
| 3 | `206`, `Content-Range`, `Content-Length` correct; `416` carries `bytes */len` | `published_bytes_support_ranges_etags_and_416` | pass |
| 4 | `ETag` from the recorded SHA-256 and `If-None-Match` → `304` | same test | pass |
| 5 | Immutable cache policy | `Cache-Control: public, max-age=31536000, immutable` in `files.rs` | pass |
| 6 | Bounded chunked streaming, no whole-file read | `CHUNK = 64 KiB` generator; `L006` is a lint error | pass by construction |
| 7 | Transfer permit held by the body, released on completion or abort | permit moved into `async_stream` | pass by construction |
| 8 | 50 concurrent 200 MB transfers within the RSS budget | — | **not run** |
| 9 | First-byte/throughput/RSS benchmark at 1/10/50 transfers | — | **not run** |
| 10 | Measured comparison against the ADR-0004 runner-up (`sendfile`) | — | **not run** |

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| P-4 | met (server + reader), browser not exercised | `web/src/reader.ts`, `/api/files/{id}` |
| S-5 | met | range matrix |
| N-9 | met | 64 KiB chunks; no path reads a document whole |
| S-10 | partial | checksum recorded at validation and used as `ETag`; no read-time re-hash |

## Deviations from the plan

- **No transfer benchmark exists.** The streaming shape, chunk size and permit lifetime are
  implemented and reviewed, but none of the numbers in `P6-T6`/`P6-T7` were measured. Gate 6
  as written is therefore not closed, and this record does not claim it is.
- **`Last-Modified` is not sent.** Content is immutable and addressed by checksum, so `ETag`
  is the validator; adding a filesystem mtime would be a second, weaker validator.
- **Malformed `Range` headers are treated as unsatisfiable (`416`)**, not ignored. Multi-range
  is rejected rather than answered with `multipart/byteranges`; PDF.js requests one range at
  a time. This is recorded in `docs/pdf-delivery.md` §3.
- **The permit is acquired in the handler, not by middleware**, because axum releases
  middleware state when the handler returns. The body owns it.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| Transfer benchmarks and the `sendfile` comparison | Phase 8 (`P6-T6`, `P6-T7`, ADR-0004 evidence) |
| Aborted-client resource test | Phase 8 |
| Read-time checksum verification policy | Phase 9 |
| Per-client rate limiting | Phase 8 |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: —
