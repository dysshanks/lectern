---
status: proposed
phase: 0
updated: 2026-12-07
evidence: docs/adr/0003-database-engine.md
---

# Phase 0 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | ADR-0001 HTTP stack accepted | `docs/adr/0001-http-stack.md` | pass, with deferred measurement (see deviations) |
| 2 | ADR-0002 SQLite access accepted | `docs/adr/0002-sqlite-access.md` | pass |
| 3 | ADR-0003 engine accepted | `docs/adr/0003-database-engine.md`, `docs/benchmarks/results/BENCH-db-001.md` | pass, SQLite measured; PostgreSQL comparison deferred |
| 4 | ADR-0004 transfer path accepted | `docs/adr/0004-file-transfer.md` | pass as a decision; the A/B measurement belongs to Phase 6 |
| 5 | ADR-0005 verification scope accepted | `docs/adr/0005-verification-scope.md`, `docs/formal-verification.md` | pass |
| 6 | Numeric performance budget with justification | `docs/performance-budget.md` | pass |
| 7 | Every requirement has an owning phase | `docs/requirements.md` | pass |
| 8 | No shipping code in `docs/spikes/` | no spikes were needed | pass |
| 9 | Lint gate exists and self-tests | `scripts/lint-selftest.sh` | pass (13 rules, fixtures) |
| 10 | Proxmox storage inspected, disks recorded | — | **not run**: no access to the host from the build environment |
| 11 | Public entry path researched and measured | `docs/network.md` | partial: method written, no measurement |

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| N-8 | met | ADR-0003, BENCH-db-001: keyset 30 µs/page vs OFFSET 152 µs at depth |
| V-7 | met | every performance claim links a benchmark record |

## Deviations from the plan

- **Phases 1–3 were implemented before this gate was signed.** The user instructed
  implementation through Phase 3 directly. The gate is therefore retrospective; the
  plan's ordering rule was knowingly waived once, not abandoned.
- **ADR-0001, ADR-0003 and ADR-0004 were accepted without the A/B benchmarks their
  templates ask for.** Reasons: the transfer path (0004) cannot be measured before Phase 6
  serves bytes; PostgreSQL (0003) would be measured against a requirement set that has no
  second writer; the raw-Hyper comparison (0001) would measure routing overhead that is
  orders of magnitude below the transfer cost. Each ADR keeps an explicit revisit trigger,
  which is where the measurement obligation now lives.
- A-14 and A-15 (storage inspection, tunnel measurement) remain open and are carried into
  Phases 1 and 8.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| Proxmox disk layout not inspected on hardware | P0-T14, still open |
| Tunnel throughput not measured | P0-T15 / Phase 8 |
| PostgreSQL benchmark not run | ADR-0003 revisit trigger |
| `sendfile` comparison not run | P6-T7 |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: — (pending human review; conditions above must be read as recorded)
