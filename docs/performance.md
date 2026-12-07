---
status: active
phase: 8
updated: 2026-12-07
evidence: docs/benchmarks/results/BENCH-pdf-001.md
---

# Performance

## 1. What was measured

| Area | Record | Result |
| --- | --- | --- |
| SQLite keyset vs `OFFSET` | `BENCH-db-001` | 30 µs vs 152 µs per page at depth |
| PDF delivery, loopback | `BENCH-pdf-001` | 50 × 1 MiB ranges: p99 TTFB 4.52 ms; peak RSS 18 MB; 200 MB single stream 0.027 s |
| Catalogue search / detail | `BENCH-db-001` | 8 µs / 0.1 µs |

Both records are on the development workstation, warm page cache, not the Proxmox VM and
not through the tunnel. They establish application cost, not user experience.

## 2. Where the time is, and is not

- Delivery performs no SQLite work during a transfer: the file row is read once, then 64
  KiB reads are copied into the response body. The measured 3–7 GB/s is memory-copy and
  loopback bandwidth, not disk.
- At 50 concurrent 1 MiB requests the mean per-request throughput falls from ~3.5 GB/s to
  ~366 MB/s while p99 TTFB stays under 5 ms. That is scheduler/copy contention on one host,
  not a queue: the transfer semaphore is 64 and was not exhausted.
- Catalogue cost is dominated by HTTP/JSON overhead, not SQL (30 µs of SQL against a
  millisecond-scale budget).

## 3. What the bottleneck is (and is not)

No production bottleneck is named, because no production measurement exists. The likely
ceiling is the measured uplink through Tailscale Funnel (`docs/network.md`), but the plan's
own rule applies: an inference is not a measurement. `docs/performance-budget.md` already
shows the arithmetic (a 100 Mbps uplink is ~9.4 MB/s for all readers combined); that is a
link limit, not evidence about this server.

The host-side limit could not be isolated: no CPU profile, no `perf` run, no cold-cache
run, and no 25/50/100/250/500-user load test (k6 is not installed here).

## 4. Changes made

None. No optimisation was applied, because none was justified by a measurement. The
delivery shape (64 KiB chunks, permit in the body) predates the benchmark and was validated
by it rather than tuned after it.

## 5. Budget status

| Requirement | Status |
| --- | --- |
| N-1 catalogue p99 | not measured under load |
| N-2 PDF first byte | partial: 4.52 ms p99 at 50 concurrent on loopback |
| N-3 throughput vs link | not measured |
| N-4 RSS | partial: 18 MB local peak, no load test |
| N-5 CPU per MB | not measured |
| N-6 error rate | not measured |
| N-7 worker impact | not measured |

## 6. Next measurements (Phase 10 / operations)

1. Run the same script on the target VM with cold page cache.
2. Put a TLS-terminating proxy/Funnel in front and repeat; record link capacity first.
3. Load test 25/50/100/250/500 users with the mixed scenario in `docs/testing.md`.
4. Profile one 200 MB transfer (`perf stat`/`strace -c`) and record syscall and copy costs.
5. A/B the worker active vs idle on reader latency.
