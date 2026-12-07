---
status: active
phase: 0
updated: 2026-12-07
evidence: none
---

# Benchmark record — template

Copy to `docs/benchmarks/results/BENCH-<area>-<NNN>.md`. Full rules in
[../testing.md](../testing.md#5-benchmark-record-protocol).

```markdown
---
status: accepted
phase: N
updated: YYYY-MM-DD
evidence: none
---

# BENCH-<area>-<NNN> — <what is being compared>

## Question

One sentence: the decision this record supports.

## Environment

| Item | Value |
| --- | --- |
| CPU / RAM | |
| Storage device / filesystem | |
| Kernel / VM vCPU & RAM | |
| Compiler / profile / RUSTFLAGS | |
| Link capacity (measured) | see docs/network.md |
| SQLite version / pragmas | |

## Dataset

Generator + seed + size + distribution; page-cache state (cold/warm) and how it was set.

## Method

Exact command(s), repetitions, warm-up, measurement points.

## Results

| Variant | p50 | p95 | p99 | Throughput | Peak RSS | CPU s/MB | Errors |
| --- | --- | --- | --- | --- | --- | --- | --- |
| | | | | | | | |

Median of N runs. Variance: X %.

## Interpretation

- Supports: ...
- Does not support: ...
- Would flip if: ...
```
