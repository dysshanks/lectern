---
status: active
phase: 3
updated: 2026-12-07
evidence: docs/gates/phase-3.md
---

# Lectern

A self-hosted public digital library: anonymous visitors browse a catalogue and read large
PDFs; only administrators upload. Rust + SQLite in WAL mode, a TypeScript/PDF.js frontend
later, and a lint gate that treats unsafe, slow or hacky patterns as build failures.

**Status: Phases 0–3 implemented; gate records proposed pending human review.** Catalogue
reads, keyset pagination, the publication state machine and the lint gate work. PDF
delivery (Phase 6) and the admin/worker surface (Phase 7) do not exist yet. Per-requirement
status is in [docs/requirements.md](docs/requirements.md).

## Quick start (development)

```bash
cargo test --workspace                 # 31 tests
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/lint.sh                   # policy lints (+ fmt/clippy when a workspace exists)
bash scripts/lint-selftest.sh          # proves every rule still fires

export LECTERN_DB=/tmp/lectern/db.sqlite LECTERN_STORAGE_ROOT=/tmp/lectern
cargo run -p lectern-cli -- migrate
cargo run -p lectern-cli -- seed --books 500
cargo run -p lectern-cli -- server     # http://127.0.0.1:8080
```

| Endpoint | Purpose |
| --- | --- |
| `GET /healthz`, `/readyz` | liveness, database readiness |
| `GET /api/catalogue?limit&cursor` | published books, keyset paginated |
| `GET /api/search?q&limit&cursor` | title prefix search |
| `GET /api/books/{id}` | published detail with authors and categories |
| `GET /api/authors/{id}/books`, `/api/categories/{slug}/books` | paginated listings |

## Layout

```text
crates/lectern-core       config, ids, cursors, sort keys
crates/lectern-database   schema, read pool, writer, SQL, cache, seed
crates/lectern-api        routes, validation, limits, errors
crates/lectern-cli        one binary: server | migrate | seed
tools/policy-lint         dependency-free lint gate (13 project rules)
scripts/lint.sh           the gate; scripts/lint-selftest.sh proves it works
infrastructure/           systemd unit, nftables rules
docs/                     plan, gates, ADRs, benchmarks, runbook
```

## Plan documents

| Document | Contents |
| --- | --- |
| [AGENTS.md](AGENTS.md) | Operating contract: rules, output format, per-task protocol |
| [docs/requirements.md](docs/requirements.md) | Requirement IDs, verification method and current status |
| [docs/plan.md](docs/plan.md) | Phases 0–9, task IDs, exit gates, progress |
| [docs/architecture.md](docs/architecture.md) | Process shape, request/write paths, limits, failure behaviour |
| [docs/database.md](docs/database.md) | Schema, pragmas, captured query plans, pagination semantics |
| [docs/performance-budget.md](docs/performance-budget.md) | Numeric targets, achieved values, what is not claimed |
| [docs/lint-policy.md](docs/lint-policy.md) | The 13 banned shortcuts, each with a reason and a fix |
| [docs/testing.md](docs/testing.md) | Test layers, datasets, benchmark and load protocol |
| [docs/formal-verification.md](docs/formal-verification.md) | Lean 4 targets, `sorry` policy, conformance vectors |
| [docs/storage.md](docs/storage.md) | Layout, volume registry, capacity arithmetic |
| [docs/security.md](docs/security.md) | Trust boundaries, threats, unsafe inventory, gaps |
| [docs/deployment.md](docs/deployment.md), [docs/runbook.md](docs/runbook.md) | VM, systemd, tunnel, operations |
| [docs/dependency-log.md](docs/dependency-log.md) | Every dependency, its reason, its `unsafe` and native surface |
| [docs/gates/phase-3.md](docs/gates/phase-3.md) | Latest gate record; earlier ones sit beside it |
| [docs/adr/](docs/adr/) | Accepted decisions with revisit triggers |
| [docs/benchmarks/results/BENCH-db-001.md](docs/benchmarks/results/BENCH-db-001.md) | Keyset vs `OFFSET`, measured |

## Fixed decisions

| Area | Choice |
| --- | --- |
| Backend | Rust, Tokio + Hyper + Axum + Tower |
| Database | SQLite WAL, `rusqlite`, one writer, bounded read pool |
| Frontend | Semantic HTML + minimal CSS + TypeScript, PDF.js (Phase 5/6) |
| Verification | Lean 4 proofs + conformance vectors + conventional tests (Phase 4) |
| Deployment | Debian 13, systemd, Tailscale Funnel, Proxmox VM |
| Storage | Local filesystem under `/srv/lectern/`, 500 GB initial budget |

## Rule of the project

Use the lowest-complexity implementation that achieves the required performance and safety.
Prove what can be proved, benchmark what must be measured, and avoid unsafe shortcuts.

That sentence is not a slogan here: `docs/lint-policy.md` turns it into `error[L0xx]`
findings with a reason and a corrected pattern, and `scripts/lint-selftest.sh` fails if a
rule silently stops firing.
