---
status: draft
phase: 0
updated: 2026-12-07
evidence: none
---

# Lectern

A self-hosted public digital library. Anonymous visitors browse a catalogue and read
large PDFs; only administrators upload. Built to be lean, measurable and formally
checked where that is cheap.

**Status: Phase 0 — planning.** No application code exists yet. The repository
currently contains the plan agents work from.

## Plan documents

| Document | Contents |
| --- | --- |
| [AGENTS.md](AGENTS.md) | The operating contract: rules, output format, per-task protocol, prohibitions |
| [docs/requirements.md](docs/requirements.md) | Traceable requirement IDs and their verification method |
| [docs/plan.md](docs/plan.md) | Phases 0–9, task IDs, exit gates |
| [docs/testing.md](docs/testing.md) | Test layers, datasets, benchmark and load-test protocol |
| [docs/formal-verification.md](docs/formal-verification.md) | Lean 4 targets, `sorry` policy, conformance with Rust |
| [docs/adr/](docs/adr/) | Decision records; the Phase 0 queue must close first |
| [docs/gates/TEMPLATE.md](docs/gates/TEMPLATE.md) | Phase exit gate record |
| [docs/benchmarks/TEMPLATE.md](docs/benchmarks/TEMPLATE.md) | Benchmark evidence record |

## Fixed decisions

| Area | Choice |
| --- | --- |
| Backend | Rust, Tokio + Hyper + Axum + Tower |
| Database | SQLite in WAL mode (revisited only on measured evidence) |
| Frontend | Semantic HTML + minimal CSS + TypeScript, PDF.js |
| Verification | Lean 4 proofs + conformance vectors + conventional tests |
| Deployment | Debian 13, systemd, Tailscale Funnel, Proxmox VM |
| Storage | Local filesystem under `/srv/lectern/`, 500 GB initial budget |

## First action for an agent

Read `AGENTS.md`, then open `docs/plan.md` and take the lowest-numbered unfinished
Phase 0 task. Phase 0 produces decisions and measurements, not application code.
