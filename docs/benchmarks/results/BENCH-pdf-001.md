---
status: accepted
phase: 8
updated: 2026-12-07
evidence: scripts/bench-delivery.sh
---

# BENCH-pdf-001 — published PDF delivery on loopback

## Question

Does the delivery path stay bounded in memory and responsive under concurrent range
requests, before any tunnel or target-VM measurement?

## Environment

| Item | Value |
| --- | --- |
| CPU / RAM | Ryzen 7 9800X3D, 64 GB |
| Storage / filesystem | local NVMe, ext4 |
| Kernel | Linux 7.2.10 |
| Compiler / profile | Rust 1.96.1, release (`lto = "thin"`, `codegen-units = 1`) |
| Network path | **loopback only**; no Tailscale Funnel, no TLS, no public link |
| Page cache | warm; generated file written immediately before the run |
| SQLite | bundled via `rusqlite` 0.43, WAL, one writer |

## Dataset

`scripts/bench-delivery.sh` generates `SIZE_MB=200` bytes: a `%PDF-1.5` header, zero
bytes, `%%EOF`. It is a transfer fixture, **not** a real PDF: no parser runs, so this
measures the byte path and nothing about PDF decoding. The row is inserted with
`sqlite3` as a benchmark fixture; the real upload path is exercised by the API tests.

## Method

```bash
SIZE_MB=200 ITERATIONS=3 bash scripts/bench-delivery.sh
```

- Range scenario: each request asks for `bytes=0-1048575` (1 MiB), `curl -w` reports
  `time_starttransfer` (TTFB) and `speed_download`. 1, 10 and 50 concurrent requests,
  three rounds each; percentiles are over all samples in the three rounds.
- Full scenario: single stream of the 200 MB file, three runs; then 10 concurrent full
  downloads for the memory peak.
- `VmHWM` is read from `/proc/<server>/status`; the server is a release `lectern server`
  on `127.0.0.1:18080`, `max_transfers = 64`.

## Results

| Concurrent | Requests | TTFB p50 ms | TTFB p95 ms | TTFB p99 ms | Mean MB/s |
| --- | --- | --- | --- | --- | --- |
| 1 | 3 | 0.11 | 0.13 | 0.13 | 3537.7 |
| 10 | 30 | 0.13 | 0.24 | 0.26 | 3053.9 |
| 50 | 150 | 1.59 | 3.64 | 4.52 | 366.3 |

| Full document (209,715,215 B) | Runs | Median time | Mean |
| --- | --- | --- | --- |
| single stream | 3 | 0.027 s | 7463.8 MB/s |
| 10 concurrent | 10 | 0.066 s | 3037.9 MB/s |

| Process point | VmHWM |
| --- | --- |
| after startup | 8,340 KiB |
| after range runs | 18,080 KiB |
| peak after 10 full downloads | 18,080 KiB |

## Interpretation

- **Supports:** the transfer path does not buffer the document. A 200 MB file served ten
  times concurrently kept peak RSS at ~18 MB, which is consistent with 64 KiB chunks plus
  request/task overhead, not file-sized allocation (`N-9`).
- **Supports (locally):** 50 concurrent 1 MiB ranges still answer within single-digit
  milliseconds on this host, with a 4.52 ms p99, and the permit limit was not hit.
- **Does not support:** any statement about `N-2`, `N-3` or `N-5` in production. Loopback
  throughput (3–7 GB/s) is page-cache bandwidth, not a 50–500 Mbps uplink; TTFB through
  Tailscale Funnel, TLS and a real client is unmeasured.
- **Does not support:** 50 concurrent *full* 200 MB transfers. Only 10 concurrent full
  downloads were run; the 50-request scenario used 1 MiB ranges.
- **Does not support:** cold-cache behaviour, CPU seconds per MB, or error rate under a
  sustained load test. No profiler run was done, so "where time goes" remains an
  inference from the numbers, not a profile.
- **Would flip if:** the tunnel or disk becomes the bottleneck, or the chunk size /
  permit count changes; both require a new record.
