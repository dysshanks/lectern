---
status: proposed
phase: 1
updated: 2026-12-07
evidence: infrastructure/systemd/lectern-server.service
---

# Phase 1 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | Reproducible VM provisioning steps | `docs/deployment.md` §1–2 | pass (documented, not executed) |
| 2 | Filesystem layout with ownership | `docs/storage.md` §1, deployment §2 | pass (documented) |
| 3 | Hardened systemd unit | `infrastructure/systemd/lectern-server.service` | pass (written) |
| 4 | Public entry via tunnel, admin over tailnet only | `infrastructure/nftables/lectern.nft`, `docs/deployment.md` §5 | pass by configuration; **not verified live** |
| 5 | Firewall drops everything except tunnel and tailnet admin | `infrastructure/nftables/lectern.nft` | pass by configuration; **not loaded on a host** |
| 6 | Logging, journald, disk monitoring | `docs/runbook.md` §2–5 | pass (documented) |
| 7 | Reboot drill: service and tunnel return unattended | `docs/runbook.md` §6 | **not run** |

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| O-1 | partial | unit file exists and is hardened; not installed on a real VM |
| O-7 | met | config validated at startup, fail-fast (see Phase 2 tests) |

## Deviations from the plan

The phase's deliverables are text and configuration, and they exist. Its gate is about
observing a host, and no host was available from this environment. The gate therefore
cannot honestly be more than `proposed`, and the live rows are explicitly `not run`.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| Install and boot on the Proxmox VM | operator, following deployment §2–4 |
| Apply nftables and verify with an external port scan | operator, deployment §6 |
| Record tunnel throughput | docs/network.md §3 |
| Worker unit | Phase 7 |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: — (requires a host; do not accept on these artefacts alone)
