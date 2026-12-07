---
status: draft
phase: 0
updated: 2026-12-07
evidence: none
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
├── lean-toolchain              # pinned; toolchain upgrades are their own change
├── Conformance/
│   └── Main.lean               # emits JSON vectors for the Rust tests
└── Lectern/
    ├── Search/
    │   ├── Linear.lean         # reference implementation
    │   ├── Binary.lean         # candidate
    │   └── Correctness.lean    # equality of results
    ├── Pagination/
    │   ├── Cursor.lean
    │   └── Invariants.lean
    ├── Index/
    │   ├── OrderedIndex.lean
    │   └── Lookup.lean
    ├── Cache/
    │   ├── LRU.lean
    │   └── Capacity.lean
    ├── Storage/
    │   ├── Allocation.lean
    │   └── Publication.lean
    └── Complexity/
        ├── Model.lean
        ├── SearchBounds.lean
        └── SortingBounds.lean
```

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

1. `formal/Conformance/Main.lean` produces `formal/conformance/*.json`:
   `{ "case": "...", "input": ..., "expected": ... }`.
2. `tests/integration/conformance.rs` reads each file and asserts the Rust
   implementation matches.
3. Adding a vector requires regenerating and reviewing the diff.
4. A Rust change that breaks conformance is a correctness bug, not a vector update.

## CI

```bash
cd formal && lake build
cd formal && lake exe conformance   # writes vectors
bash ../scripts/check-sorry.sh
```

Failures block merge. Toolchain upgrades are a separate change with a build-time
record, because a Lean upgrade can turn a slow proof into an unbearable one.

## Reporting

Each proof target gets one row in this file's status table, updated when the theorem
lands:

| Target | Module | Status | Assumptions |
| --- | --- | --- | --- |
| noDuplicates | Pagination/Invariants | not started | ordered snapshot |
| bounded | Pagination/Invariants | not started | configured page size |
| lookupMatchesFilter | Index/Lookup | not started | unique keys |
| capacity | Cache/Capacity | not started | — |
| uniqueKey | Storage/Allocation | not started | generated IDs unique |
| publishNeverExposesUnvalidated | Storage/Publication | not started | worker validates before transition |
| binarySearchBound | Complexity/SearchBounds | not started | sorted, midpoint rule |
