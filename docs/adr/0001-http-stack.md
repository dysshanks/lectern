---
status: accepted
phase: 0
updated: 2026-12-07
evidence: docs/architecture.md
---

# ADR-0001 — HTTP stack: Axum on Hyper/Tower vs a minimal Hyper service

**Status:** accepted (2026-12-07) — transfer-path measurement deferred to Phase 6
**Requirement IDs:** N-1, N-10, S-8, N-9, C-3

## Context

The public surface is small: a handful of catalogue routes, static assets, a range-based
PDF endpoint, and a private admin surface. Most bytes leave through the file path, not
through JSON serialisation. That makes router overhead almost irrelevant to throughput
and makes *middleware composition, body streaming and concurrency limiting* the
deciding factors.

Written by hand, routing and extractor logic would be a permanent maintenance cost for
a saving we have not measured. The question is therefore not "which is fastest" in the
abstract but "which adds the least machinery we would have to verify ourselves".

## Options

| Option | Strength | Cost / risk |
| --- | --- | --- |
| Axum 0.8+ on Hyper/Tower | Extractor ergonomics, `tower-http` static files/compression/timeouts, mature, wide usage | Macro-based routing hides some types; extractor behaviour must be understood, not guessed |
| Raw Hyper 1.x service + `tower` layers | Smallest surface, explicit request types | Hand-written routing and matching; more code to review; easy to get body-limit and path-decoding details wrong |
| `actix-web` | Very high raw throughput in public benchmarks | Different runtime model (actix-rt), more machinery, larger dependency tree than needed here |
| `axum` + `hyper-util` server only, no `tower-http` | Fewer layers | Reimplementing static serving, timeouts, compression |

## Evaluation

Both finalists serve the same two workloads from the same handler code:

1. `GET /catalogue?limit=20` returning prepared JSON from SQLite (metadata path).
2. `GET /files/{id}` streaming 200 MB with a typical PDF.js range pattern (byte path).

Measure: requests/second, p99 latency, peak RSS, and **bytes/second on the file path**.
The file path is expected to dominate; if the two options differ by less than the
measurement noise there, choose on maintainability and state that explicitly.

Record: `docs/benchmarks/results/BENCH-http-001.md`.

## Decision

**Accepted: Axum 0.8.9 on Hyper/Tower.**

The implemented router is six routes plus a static fallback; `tower-http` supplies
`ServeDir` and `TraceLayer`, and the concurrency limit is 40 lines of `from_fn` middleware
(`crates/lectern-api/src/limits.rs`). A raw Hyper service would reimplement exactly those
pieces and then own their edge cases.

No speed advantage is claimed. Routing cost is microseconds against a workload whose cost
is a 50–200 MB transfer, so the deciding factor is how much untested code we avoid. The
throughput comparison that could overturn this belongs to Phase 6, where a PDF path exists
to measure; it is a revisit trigger, listed below.

## Consequences

- The chosen stack's body-limit, timeout and decompression layers must be configured
  explicitly; defaults are not a security policy.
- Concurrency limits (`N-10`) are implemented as a Tower layer with per-class permits,
  whatever the framework.
- Routing must be reviewed for path-decoding edge cases regardless of framework.

## Revisit if

- Measured file-path overhead differs by more than 10 % between options.
- A framework upgrade changes body or extractor semantics in a security-relevant way.
