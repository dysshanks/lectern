---
status: accepted
phase: 0
updated: 2026-12-07
evidence: docs/formal-verification.md
---

# ADR-0005 — Lean 4 verification scope

**Status:** accepted (2026-12-07)
**Requirement IDs:** V-1, V-2, V-3, V-7

## Context

Lean 4 is in scope because correctness and cost bounds are worth proving where they are
cheap to prove, not because a proof makes software fast. The risk is scope creep in both
directions: proving nothing (decoration) or attempting to prove the whole system
(never shipping).

This ADR fixes what is proved, what is explicitly not, and how the gap between proof and
implementation is closed.

## Options

| Option | Strength | Cost / risk |
| --- | --- | --- |
| Targeted proofs + conformance vectors (proposed) | Proves edge cases we would otherwise sample; keeps spec and code in sync mechanically | Requires maintaining a reference model and a vector pipeline |
| No formal verification | Zero cost | Loses the edge-case guarantees; keyset pagination and publication state are exactly where subtle bugs live |
| Verified code generation (for example a verified extractor/generator) | Stronger guarantee | Heavy toolchain coupling, unfamiliar stack, large time cost for this project |
| Full refinement proof of the Rust implementation | Strongest | Not feasible at this size; would dominate the project |

## Evaluation

Not a benchmark. Assess:

- Which invariants have bitten real systems of this shape (pagination duplicates/gaps,
  cache capacity, publication exposing partial state).
- Cost per theorem in engineering hours, estimated from a trial proof
  (`Pagination/bounded` and `Cache/capacity` as the pilot).
- Whether the conformance pipeline can be built in under a day.

Outcome recorded here with the pilot proof's size and build time.

## Decision

**Accepted: targeted proofs plus conformance vectors.**

Scope: pagination invariants (no duplicates, no gaps, bounded page, terminating cursor),
index/search equivalence, cache capacity, storage/publication state invariants, and
comparison-count bounds under an explicit cost model. Non-goals are listed in
`docs/formal-verification.md`: no refinement proof of the Rust implementation, no
wall-clock claims, no proofs about dependencies.

The Rust side is already shaped for the bridge: query functions are pure over a
connection, the cursor codec round-trips and is tested, and pagination is a total function
over an ordered snapshot. Phase 4 builds the pilot (`Cache/Capacity`, `Pagination/bounded`)
first and measures the cost in engineering time before committing to the full target set.

## Consequences

- `formal/` is a first-class build target; a broken proof blocks merge (`V-1`).
- Every theorem states its assumptions; assumptions are not buried in prose.
- The Rust reference behaviour must be expressible as data (vectors), which constrains
  some APIs to be pure and deterministic — a benefit, but a constraint to accept.
- Complexity proofs are about operation counts, never wall-clock time (`V-7`).

## Revisit if

- The pilot proofs cost more than the bugs they plausibly prevent.
- Conformance vectors prove too coarse to catch real divergence, in which case narrow the
  claims rather than overstate them.
