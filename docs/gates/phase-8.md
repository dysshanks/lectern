---
status: proposed
phase: 8
updated: 2026-12-07
evidence: docs/benchmarks/results/BENCH-pdf-001.md
---

# Phase 8 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | Profile the real workload (CPU, allocation, syscalls, contention) | — | **not run** (no profiler) |
| 2 | Load test at 25/50/100/250/500 users, recording p50/p95/p99, RSS, CPU, errors, bandwidth | — | **not run** (no k6) |
| 3 | Name the limiting resource with evidence | `BENCH-pdf-001` | **partial**: host-side delivery measured; production link not |
| 4 | Apply only measured improvements, each with a record and revert criterion | none applied | pass by absence |
| 5 | Verify worker impact on reader latency (`N-7`) | — | **not run** |
| 6 | Update the numeric budget with achieved values and remaining headroom | `docs/performance.md` §5 | partial |
| 7 | Delivery stays bounded: 50 concurrent ranges, RSS | `BENCH-pdf-001`: 4.52 ms p99 TTFB, 18 MB peak | pass (loopback) |
| 8 | 50 concurrent **200 MB** transfers within RSS budget | only 10 full downloads run | **not run** |
| 9 | `sendfile` comparison (ADR-0004) | — | **not run** |

Gate 8 is **not closed**: the central task was a load test and a profiled bottleneck, and
neither happened.

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| N-2 | partial | loopback p99 4.52 ms at 50 concurrent; no tunnel |
| N-4 | partial | 18,080 KiB peak with ten 200 MB streams |
| N-5 | open | no CPU per MB measurement |
| N-9 | met | 64 KiB chunks, 18 MB RSS |
| V-7 | met | every claimed number links `BENCH-pdf-001` |

## Deviations from the plan

- **No load test.** k6 is not installed and no simulated-user harness exists. The script
  measures delivery only, with `curl`.
- **The fixture is a generated 200 MB file**, not a real PDF, and the row is inserted with
  `sqlite3`. It exercises the byte path; it does not exercise upload or parsing.
- **No profiler run.** "Where time goes" is bounded by the measurements, but allocation
  counts, syscall counts and CPU cycles are not recorded.
- **No `sendfile` A/B.** The ADR-0004 revisit trigger is still open; the local loopback
  numbers would not settle it anyway.
- The first version of the benchmark hung because `wait` also waited for the server
  process; fixed in `scripts/bench-delivery.sh` before recording.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| 25–500-user load test, mixed scenario | operations / Phase 10 |
| CPU profile and syscall accounting | Phase 10 |
| `sendfile` comparison | ADR-0004 revisit |
| Cold-cache and tunnel measurements | Phase 10 |
| Worker/reader A/B | Phase 10 |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: —
