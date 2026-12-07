---
status: active
phase: 0
updated: 2026-12-07
evidence: none
---

# Phase gate record — template

Copy to `docs/gates/phase-N.md` at the end of the phase. An agent fills the evidence
column and proposes acceptance; **a human sets `status: accepted`**.

A gate with `evidence: none`, or with a row whose evidence is a claim rather than a
link, is invalid and must not be accepted.

```markdown
---
status: proposed
phase: N
updated: YYYY-MM-DD
evidence: none
---

# Phase N gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | (copy from docs/plan.md gate) | docs/benchmarks/results/... | pass / fail / not run |
| 2 | | | |

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| N-8 | met | docs/database.md#pagination, BENCH-db-004 |

## Deviations from the plan

Decisions made during the phase that differ from `docs/plan.md`, with the reason.

## Known gaps carried forward

Anything deliberately deferred, with the task ID that now owns it. Deferrals are fine;
silent ones are not.

## Acceptance

- Proposed by: agent, YYYY-MM-DD
- Accepted by: human, YYYY-MM-DD
- Conditions on acceptance: (for example "re-run the load test after the kernel upgrade")
```
