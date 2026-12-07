---
status: draft
phase: 3
updated: 2026-12-07
evidence: docs/benchmarks/results/BENCH-db-001.md
---

# Performance budget

Numbers with a reason. A target without a basis is a wish, and Phase 8 is not allowed to
"discover" that the targets were never meaningful.

## 1. Targets

| ID | Measurement | Target | Basis |
| --- | --- | --- | --- |
| N-1 | Catalogue page, p99 at 25 concurrent | ≤ 25 ms | 30 µs of SQL per page; the rest is scheduling, JSON and (in production) TLS. 25 ms leaves two orders of magnitude of headroom for the tunnel |
| N-1 | Catalogue page, p99 at 100 concurrent | ≤ 60 ms | 8 read connections, bounded queue; the limit is latency, not throughput |
| N-1 | Book detail, p99, cache hit | ≤ 5 ms | 0.1 µs measured; the budget is HTTP overhead |
| N-2 | PDF first byte, p99 at 25 concurrent | ≤ 200 ms | The delivery path exists; this has **not** been measured (Phase 8) |
| N-3 | Single-stream PDF throughput | ≥ 90 % of measured link capacity | Below that, the server is the bottleneck and has work to do |
| N-4 | Server RSS, steady state at 25 users | ≤ 256 MB | No full-document buffering; bounded cache (2048 entries) and bounded queues |
| N-4 | Server RSS, hard cap | 512 MB | `MemoryMax=512M` in the unit; exceeding it is a defect, not a tuning event |
| N-5 | CPU seconds per MB transferred | measure, then freeze | Not measured; no honest number exists yet |
| N-6 | Error rate at documented load | < 0.1 % | Anything higher is a bug, not capacity |
| N-7 | Reader p99 with worker active vs idle | ≤ +10 % | Phase 7 provides the worker; Phase 8 measures |
| N-10 | Rejections under overload | 503 with `Retry-After`, never queue growth | Implemented; verified by an API test |

## 2. Process budget

| Process | Budget | Reason |
| --- | --- | --- |
| `lectern server` | 512 MB cap, 256 MB expected | Bounded cache + queues; any file-sized allocation is a bug (`L006`) |
| `lectern worker` | 1 GB cap (unit) | Largest allocation is a 64 KiB buffer; the cap is a backstop, not a target |
| SQLite page cache | default, measured not tuned | 4,792,320-byte database for 10k books fits the page cache entirely; tuning it now would be measuring nothing |

## 3. Achieved (Phase 3, dev workstation)

| Measurement | Result | Variance |
| --- | --- | --- |
| Bulk insert, 10k rows | 171 ms median (58.6k rows/s) | 169–173 ms across 3 runs |
| Keyset page of 50, 10k rows | 30 µs median | 29–31 µs |
| `OFFSET 9000` page of 50 | 152 µs median | 151–163 µs |
| 1 MiB range, 50 concurrent, TTFB p99 (loopback) | 4.52 ms | 3.64 ms p95; `BENCH-pdf-001` |
| 200 MB single stream (loopback, warm cache) | 0.027 s (7,463 MB/s) | `BENCH-pdf-001` |
| Server peak RSS, ten 200 MB streams | 18,080 KiB | `BENCH-pdf-001` |
| Prefix search page of 50 | 8 µs median | 7–10 µs |
| Detail, cache hit | 0.1 µs | stable |
| Database size, 10k books + 10k file rows | 4.79 MB | — |

Environment: Ryzen 7 9800X3D, 64 GB, Linux 7.2.10, Rust 1.96.1, release profile,
local NVMe, warm page cache. **This is not the target VM and not through the tunnel**; it
establishes the application's cost, not the user's experience.

## 4. What is deliberately not claimed

- No concurrency number is claimed for the public path: `docs/network.md` has no measurement.
- No PDF first-byte latency, throughput or CPU per MB: not measured (Phase 8).
- No concurrent-transfer RSS: not measured (Phase 8).
- No claim that the tunnel can serve 25 concurrent 200 MB readers: arithmetic says a
  100 Mbps uplink delivers ~9.4 MB/s, so 25 readers share ~0.38 MB/s each. That is a link
  limit, and pretending otherwise would be the exact failure this document exists to prevent.

## 5. How a budget change is made

1. Measure with the protocol in `docs/testing.md` §5.
2. If the new number is worse, the change that caused it is reverted or justified in an ADR.
3. Update this table and the benchmark record in the same change.
4. Never raise a limit because a test failed; that is how budgets become decoration.
