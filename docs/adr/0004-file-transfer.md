---
status: accepted
phase: 0
updated: 2026-12-07
evidence: docs/network.md
---

# ADR-0004 — File transfer path: async chunked streaming vs `sendfile`

**Status:** accepted (2026-12-07) — A/B measurement lands with Phase 6
**Requirement IDs:** N-2, N-3, N-5, N-9, N-10, C-7

## Context

Documents are 50–200 MB. Transfer is almost certainly the dominant cost, and the public
link is almost certainly the ceiling. Two questions must be separated:

1. Is the application the bottleneck, or the link?
2. If the application, does `sendfile(2)` help, given the actual stack?

`sendfile` can avoid a userspace copy, but TLS termination, the tunnel path and the HTTP
library's internals decide whether the zero-copy path is real. Assuming it helps is
exactly the kind of unmeasured claim this project forbids.

## Options

| Option | Strength | Cost / risk |
| --- | --- | --- |
| Async chunked streaming with bounded buffers | Portable, works with any TLS/transport, simple to reason about, easy to bound memory | Copies through userspace; CPU per MB higher |
| `sendfile` via a compatible stack | Potential throughput gain and lower CPU per MB | Depends on TLS layer; harder to instrument; may be unavailable through the tunnel |
| Dedicated static file server in front | Mature range/conditional handling | Two processes, two configs, another thing to secure |

## Evaluation

Both variants serve a 200 MB file over the real public path (Tailscale Funnel), because
that is where the claim matters. Measure:

- First-byte latency (p50/p95/p99).
- Sustained throughput per connection with 1, 10, 50 concurrent transfers.
- CPU seconds per megabyte transferred.
- Peak RSS of the server process during the run.
- Achieved fraction of measured link capacity in `docs/network.md`.

Record: `docs/benchmarks/results/BENCH-transfer-001.md`.

The comparison is only valid if the link is measured at the same time; otherwise a
network flake will be reported as a framework win.

## Decision

**Accepted: async chunked streaming first; `sendfile` only on measured evidence.**

No Phase 3 code path serves PDF bytes yet, so this is a decision about order of work, not a
measured result — and saying so is the point. Measuring on loopback would be meaningless:
TLS terminates in the tunnel, which decides whether a zero-copy path exists at all
(`docs/network.md` §5).

The implementation obligations are fixed now regardless of the winner: `Range`, `206`,
`Content-Range`, `ETag`, conditional requests, bounded chunk size, a per-transfer permit
held for the life of the body (`P6-T4`), and CPU-seconds-per-MB recorded in
`docs/performance-budget.md`.

## Consequences

- Whichever wins, the PDF endpoint must support `Range`, `206`, `Content-Range`,
  `ETag` and conditional requests (`S-5`, `P-4`).
- Chunk size and in-flight byte limits become configuration, tuned by measurement.
- CPU per MB is recorded in `docs/performance-budget.md` either way.

## Revisit if

- TLS or tunnel termination changes such that the zero-copy path becomes available.
- Link capacity increases enough that the application becomes the ceiling.
