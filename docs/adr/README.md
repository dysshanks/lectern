---
status: active
phase: 0
updated: 2026-12-07
evidence: none
---

# Decision records

One file per decision that is expensive to reverse. A decision is `accepted` only when
its **Evidence** section contains real links (benchmark record, upstream documentation,
measured throughput). "It is the popular choice" is not evidence.

## Phase 0 queue — all five must be accepted before Gate 0

| ADR | Decision | Runner-up that must be measured | Owner |
| --- | --- | --- | --- |
| [0001](0001-http-stack.md) | HTTP stack: Axum vs minimal Hyper/Tower | the loser of the comparison | Phase 0 |
| [0002](0002-sqlite-access.md) | SQLite access: `rusqlite` vs `sqlx` vs `libsql` | same | Phase 0 |
| [0003](0003-database-engine.md) | Engine: SQLite WAL vs PostgreSQL | PostgreSQL | Phase 0 |
| [0004](0004-file-transfer.md) | File transfer: async chunked streaming vs `sendfile` | same | Phase 0 |
| [0005](0005-verification-scope.md) | Lean 4 scope, targets and non-goals | "no formal verification" | Phase 0 |

## Rules

- Number sequentially; never reuse a number.
- Superseding a decision creates a new ADR that references the old one and sets the
  old one's `status: superseded`.
- An ADR records the decision, the rejected alternatives, and what would make us
  revisit it. The last part is what stops re-litigating settled questions.
- Keep benchmarks in `docs/benchmarks/results/`; ADRs link, they do not paste tables
  of raw numbers without interpretation.

Template: [0000-template.md](0000-template.md).
