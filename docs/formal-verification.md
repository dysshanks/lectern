---
status: active
phase: 4
updated: 2026-12-07
evidence: conformance/pagination.json
---

# Formal verification (Lean 4)

Lean 4 is used for two things here, and neither is "proving Rust is fast":

1. **Correctness** of algorithms whose edge cases we would otherwise only sample.
2. **Cost bounds** under an explicit, stated mathematical model.

Everything else — implementation speed on real hardware — comes from benchmarks.

## Non-goals

- Proving the Rust implementation equals the Lean specification. That gap is closed
  by conformance vectors ([testing.md](testing.md) §3), and only narrowed further by
  verified code generation or translation validation if we ever justify it.
- Proving absence of logical races, deadlocks or resource exhaustion.
- Proving performance on a specific CPU.
- Proving anything about third-party crates.

## Module layout

```text
formal/
├── lakefile.toml
├── lean-toolchain              # pinned to leanprover/lean4:v4.36.0
├── Lectern.lean                # root import
├── Main.lean                   # conformance JSON emitter (`lake exe conformance`)
├── sorry-allowlist.txt         # empty; check-sorry.sh enforces it
└── Lectern/
    ├── Basic.lean              # Entry, select, takeN, membership lemmas
    ├── Pagination.lean         # page bounds, membership, disjointness
    ├── Search.lean             # prefix soundness and completeness
    ├── Cache.lean              # capacity under arbitrary inserts
    ├── Storage.lean            # publication transition system
    └── Complexity.lean         # linear-scan comparison bound
```

The plan sketched one directory per family; the actual modules are one file each because
the proofs are small and the directories added imports without clarity. The task IDs are
unchanged.

## Proof targets

### A. Pagination (`Pagination/`)

- `noDuplicates`: consecutive pages of a stable ordered snapshot share no element.
- `noGaps`: the union of pages up to termination covers the snapshot exactly.
- `deterministic`: identical snapshot + identical parameters ⇒ identical page.
- `bounded`: `page.length ≤ pageSize`.
- `progress`: the cursor strictly advances, so traversal terminates.

### B. Search and indexing (`Search/`, `Index/`)

- `lookupMatchesFilter`: index lookup result equals filtering the full list by the
  predicate, as multisets and as ordered lists where order is defined.
- `prefixComplete`: every element whose key starts with the prefix is returned.
- `sortPerm`: sorting preserves the multiset.
- `dedupeExactlyOne`: deduplication keeps exactly one representative per key.

### C. Cache (`Cache/`)

- `capacity`: the entry count never exceeds the bound after any sequence of
  operations.
- `evictionOrder`: the evicted element is the least recently used one.

### D. Storage and publication (`Storage/`)

- `uniqueKey`: a published document maps to exactly one storage key.
- `noCollision`: distinct documents never claim the same key.
- `publishNeverExposesUnvalidated`: the published state is reachable only through
  the validation transition.
- `monotone`: unpublish/re-publish transitions preserve the key-mapping invariant.

### E. Complexity (`Complexity/`)

`Model.lean` defines a cost measure (step counter, and comparisons as a separate
count) — no wall-clock claims. Then:

| Algorithm | Bound to prove | Assumption to state |
| --- | --- | --- |
| Linear search | `≤ n` comparisons | none |
| Binary search | `≤ ⌈log₂(n+1)⌉` comparisons | sorted input; chosen midpoint rule |
| Balanced tree search | `≤ height` | tree height bound supplied as hypothesis |
| Merge sort | `≤ n·⌈log₂ n⌉` comparisons (or the chosen tighter bound) | none beyond list length |
| Keyset pagination | `≤ pageSize + 1` row visits per page | index ordered consistently with the cursor |
| LRU cache lookup | `O(1)` model steps | hash map model with constant-cost lookup |

Every theorem that depends on an assumption must name it in the statement or in a
docstring immediately above it. Assumptions live in code, not in prose elsewhere.

## `sorry` policy

- Default: zero `sorry` in `formal/`.
- An exception is allowed only via `formal/sorry-allowlist.txt`, one entry per line:
  `<module>:<theorem> — <reason> — <task ID that removes it>`.
- CI runs `scripts/check-sorry.sh`: it fails on any `sorry` not present in the
  allowlist, and fails if an allowlisted entry no longer contains a `sorry` (stale
  entries hide regressions).
- `admit`, `native_decide` on unproven computable statements, and new axioms all
  require explicit review and are recorded in `docs/dependency-log.md`-adjacent notes
  in this file.

## Conformance with Rust

1. `formal/Main.lean` produces `conformance/pagination.json`:
   `{ "case": "...", "input": ..., "expected": ... }`.
2. `crates/lectern-database/tests/conformance.rs` seeds real rows from the vector and
   asserts the ids match. A mismatch is a Rust bug, not a vector to regenerate.
3. Adding a vector requires regenerating and reviewing the diff.
4. A Rust change that breaks conformance is a correctness bug, not a vector update.

## CI

```bash
cd formal && lake build
cd formal && lake exe conformance > ../conformance/pagination.json
bash ../scripts/check-sorry.sh
```

Failures block merge. Toolchain upgrades are a separate change with a build-time
record, because a Lean upgrade can turn a slow proof into an unbearable one.

## Reporting

Each proof target gets one row in this file's status table, updated when the theorem
lands:

| Target | Theorem / module | Status | Assumptions |
| --- | --- | --- | --- |
| page bound | `pageOf_length_le` (Pagination) | proved | — |
| page membership | `pageOf_mem` (Pagination) | proved | — |
| cursor dominance | `pageOf_after` (Pagination) | proved | — |
| noDuplicates | `pages_disjoint` (Pagination) | proved | the next cursor dominates the previous page (supplied by sorting) |
| prefix soundness | `prefixSelect_sound` (Search) | proved | character-wise prefix |
| prefix completeness | `prefixSelect_complete` (Search) | proved | character-wise prefix |
| capacity | `capacity_preserved`, `insert_cap`, `insert_length_le` (Cache) | proved | initial cache within bound |
| publishNeverExposesUnvalidated | `publish_requires_validated` (Storage) | proved | transition table is the whole API |
| no direct publish | `no_direct_publish` (Storage) | proved | — |
| unpublish reversible | `unpublish_returns_validated` (Storage) | proved | — |
| linear scan bound | `linearComparisons_le_length` (Complexity) | proved | comparison-count model |
| binarySearchBound | — | not started | sorted, midpoint rule |
| sortingBound | — | not started | — |
| keyset traversal bound | — | not started | — |
| evictionOrder (LRU) | — | not started | eviction is modelled, order is not proved |
| conformance coverage | `Main.lean` | pagination only | search/cache/storage vectors not emitted |
