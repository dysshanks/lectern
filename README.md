---
status: active
phase: 9
updated: 2026-12-07
evidence: docs/gates/phase-9.md
---

# Lectern

A self-hosted public digital library: anonymous visitors browse a catalogue and read large
PDFs; only administrators upload. Rust + SQLite in WAL mode, a TypeScript/PDF.js frontend
later, and a lint gate that treats unsafe, slow or hacky patterns as build failures.

**Status: phases 0–9 implemented as artefacts; gate records proposed pending human review.**
Catalogue reads, keyset pagination, Lean proofs, the static frontend, range delivery,
bearer-authenticated admin uploads, the separate validation worker, verified backup/restore,
Docker/Nix setup and one-command credential initialisation all work and are tested. **Not
done:** a 25–500-user load test, tunnel/cold-cache measurements, a fuzzing campaign, a
clean-VM timed restore, an external security review, and a full worker sandbox. Each gate
record states its own gaps; per-requirement status is in
[docs/requirements.md](docs/requirements.md).

## Quick start (development)

Install Git and Rust stable (1.88+), then clone the repository:

```bash
# Debian/Ubuntu, as root — skip if `git --version` already works
apt-get update && apt-get install -y git

git clone https://github.com/dysshanks/lectern.git
cd lectern
```

Package installs above assume a root shell; on a normal account, switch with `su -`.
macOS: `xcode-select --install` (or `brew install git`). Windows: install
[Git for Windows](https://git-scm.com/download/win) and use Git Bash. All remaining
commands run from the repository root; full prerequisites are in
[docs/setup.md](docs/setup.md) §0.

```bash
cargo test --workspace                 # 62 tests
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/lint.sh                   # policy lints (+ fmt/clippy when a workspace exists)
bash scripts/lint-selftest.sh          # proves every rule still fires
cargo deny check                       # advisories, licences, bans, sources
cargo audit                            # RustSec advisories
bash scripts/build-web.sh              # TypeScript -> web/dist (pinned compiler, no npm)
bash scripts/bench-delivery.sh         # local PDF delivery record (BENCH-pdf-001)

# Lean proofs and conformance vectors
export ELAN_HOME="$PWD/tools/.elan" PATH="$PWD/tools/.elan/bin:$PATH"
(cd formal && lake build && lake exe conformance > ../conformance/pagination.json)
bash scripts/check-sorry.sh

# First run: layout + database + .env (mode 0600) with a generated admin token
cargo run -p lectern-cli -- init --storage-root /tmp/lectern --env-file /tmp/lectern.env
set -a; . /tmp/lectern.env; set +a
cargo run -p lectern-cli -- seed --books 500
cargo run -p lectern-cli -- server     # http://127.0.0.1:8080
cargo run -p lectern-cli -- worker     # separate process; drains the job queue
cargo run -p lectern-cli -- backup --to /tmp/lectern-backup

# Or, containerised: bash scripts/setup.sh && docker compose up --build
```

| Endpoint | Purpose |
| --- | --- |
| `GET /healthz`, `/readyz` | liveness, database readiness |
| `GET /api/catalogue?limit&cursor` | published books, keyset paginated |
| `GET /api/search?q&limit&cursor` | title prefix search |
| `GET /api/books/{id}` | published detail with authors and categories |
| `GET /api/authors/{id}/books`, `/api/categories/{slug}/books` | paginated listings |
| `GET /api/files/{id}` | published PDF: ranges, ETag/304, `206`/`416` |
| `POST /api/admin/uploads`, `PUT …/{id}/content` | admin metadata then streamed bytes |
| `GET /api/admin/books`, `GET …/{id}` | list/inspect all books, including unpublished |
| `PATCH /api/admin/books/{id}`, `POST …/{id}/publish`, `…/unpublish` | metadata, publication |

## Layout

```text
crates/lectern-core       config, ids, cursors, sort keys
crates/lectern-database   schema, read pool, writer, SQL, cache, seed
crates/lectern-api        routes, range parsing, admin auth, streaming delivery
crates/lectern-storage    layout, generated keys, atomic promotion
crates/lectern-worker     upload validation (separate process)
crates/lectern-backup     verified snapshot and restore
crates/lectern-cli        one binary: init | server | worker | migrate | seed | backup | restore
web/                      static pages + TypeScript sources; web/dist is generated
formal/                   Lean 4 proofs and the conformance emitter
conformance/              committed conformance vectors
fuzz/                     cargo-fuzz targets (not yet run)
scripts/                  installer, setup, lint gate, self-test, sorry audit, web build, benchmark
deploy/                   container entrypoint
Dockerfile, docker-compose.yml, flake.nix, nix/
                          container and NixOS packaging (not built here)
infrastructure/           systemd units (server, worker), nftables rules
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
| [docs/frontend.md](docs/frontend.md) | Pages, TypeScript build, PDF.js, accessibility gaps |
| [docs/pdf-delivery.md](docs/pdf-delivery.md) | Range rules, validators, streaming, limits |
| [docs/administration.md](docs/administration.md) | Admin auth, upload flow, worker pipeline, sandbox gaps |
| [docs/setup.md](docs/setup.md) | Docker, NixOS and bare-binary setup, admin credential |
| [docs/proxmox-ct.md](docs/proxmox-ct.md) | Command-by-command Proxmox LXC install and updates |
| [docs/tailscale.md](docs/tailscale.md) | Tailscale setup, Funnel vs tailnet-only, client access |
| [docs/backup-restore.md](docs/backup-restore.md) | Backup manifest, restore procedure, what is unproven |
| [docs/performance.md](docs/performance.md) | Measured delivery cost, what is not measured |
| [docs/security-review.md](docs/security-review.md) | Internal review findings (not an external audit) |
| [docs/storage.md](docs/storage.md) | Layout, volume registry, capacity arithmetic |
| [docs/security.md](docs/security.md) | Trust boundaries, threats, unsafe inventory, gaps |
| [docs/deployment.md](docs/deployment.md), [docs/runbook.md](docs/runbook.md) | VM, systemd, tunnel, operations |
| [docs/dependency-log.md](docs/dependency-log.md) | Every dependency, its reason, its `unsafe` and native surface |
| [docs/gates/phase-9.md](docs/gates/phase-9.md) | Latest gate record; phases 0–8 sit beside it |
| [docs/adr/](docs/adr/) | Accepted decisions with revisit triggers |
| [docs/benchmarks/results/BENCH-db-001.md](docs/benchmarks/results/BENCH-db-001.md) | Keyset vs `OFFSET`, measured |
| [docs/benchmarks/results/BENCH-pdf-001.md](docs/benchmarks/results/BENCH-pdf-001.md) | Loopback PDF delivery, measured |

## Fixed decisions

| Area | Choice |
| --- | --- |
| Backend | Rust, Tokio + Hyper + Axum + Tower |
| Database | SQLite WAL, `rusqlite`, one writer, bounded read pool |
| Frontend | Semantic HTML + minimal CSS + TypeScript, vendored PDF.js |
| Verification | Lean 4 proofs + pagination conformance vectors + conventional tests |
| Deployment | Debian 13 + systemd, Docker Compose, or NixOS; Tailscale Funnel public |
| Storage | Local filesystem under `/srv/lectern/`, 500 GB initial budget |

## Rule of the project

Use the lowest-complexity implementation that achieves the required performance and safety.
Prove what can be proved, benchmark what must be measured, and avoid unsafe shortcuts.

That sentence is not a slogan here: `docs/lint-policy.md` turns it into `error[L0xx]`
findings with a reason and a corrected pattern, and `scripts/lint-selftest.sh` fails if a
rule silently stops firing.
