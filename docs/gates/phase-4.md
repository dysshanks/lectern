---
status: proposed
phase: 4
updated: 2026-12-07
evidence: conformance/pagination.json
---

# Phase 4 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | Pinned Lean toolchain, project builds with no Mathlib | `formal/lean-toolchain`, `lake build` (25 jobs) | pass |
| 2 | Pagination: bounded page, membership, cursor dominance, disjointness | `formal/Lectern/Pagination.lean`: `pageOf_length_le`, `pageOf_mem`, `pageOf_after`, `pages_disjoint` | pass |
| 3 | Search: soundness and completeness of prefix filtering | `formal/Lectern/Search.lean`: `prefixSelect_sound`, `prefixSelect_complete` | pass |
| 4 | Cache: capacity invariant under arbitrary insert sequences | `formal/Lectern/Cache.lean`: `insert_cap`, `insert_length_le`, `capacity_preserved` | pass |
| 5 | Storage/publication: no publication without validation, unpublish returns to validated | `formal/Lectern/Storage.lean`: `publish_requires_validated`, `no_direct_publish`, `unpublish_returns_validated` | pass |
| 6 | Complexity: linear-scan comparison bound under an explicit model | `formal/Lectern/Complexity.lean`: `linearComparisons_le_length` | pass |
| 7 | Zero unapproved `sorry` | `bash scripts/check-sorry.sh` → clean; empty `formal/sorry-allowlist.txt` | pass |
| 8 | Lean-emitted vectors consumed by Rust | `lake exe conformance` → `conformance/pagination.json`; `rust_pagination_matches_the_lean_vectors` | pass |
| 9 | Assumptions stated next to the theorems | module docstrings in `formal/Lectern/*.lean` | pass |

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| V-1 | met | `lake build` |
| V-2 | met | `scripts/check-sorry.sh`, empty allowlist |
| V-3 | met (pagination) | conformance vector + Rust test |

## Deviations from the plan

- **Module layout is consolidated.** The plan sketched `Lectern/Search/Linear.lean` etc.;
  the actual project uses one file per proof family because each family is small and the
  directory split added imports without adding clarity. The task IDs are unchanged.
- **Conformance vectors cover pagination only.** `Main.lean` also pins the cache capacity
  and the publication precondition as scalar values, but there are no Rust-side vector
  checks for search, cache eviction order or storage keys. The theorems exist; the
  cross-language check does not. Listed below as carried work rather than implied.
- **Complexity has one theorem, not the table in `formal-verification.md`.** Linear scan is
  proved; binary search, merge sort and keyset traversal bounds are not. The model is
  deliberately absent rather than half-defined.
- **No property tests yet.** `V-4` remains partial; `proptest` is not a dependency.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| Binary search, sorting and keyset cost bounds | Phase 8 (if a cost claim needs them) |
| Conformance vectors for search/cache/storage | Phase 8/9 |
| `proptest` properties (`V-4`) | Phase 9 |
| Proofs are about the model, not the Rust code | conformance only narrows this |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: —
