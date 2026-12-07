---
status: proposed
phase: 9
updated: 2026-12-07
evidence: deny.toml
---

# Phase 9 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | `cargo deny` clean (advisories, licences, bans, sources) | `deny.toml`; run 2026-12-07: `advisories ok, bans ok, licenses ok, sources ok` | pass |
| 2 | `cargo audit` clean | 107 crates, 1,627 advisories loaded, no vulnerabilities | pass |
| 3 | `unsafe` inventory complete | `docs/security.md` §3; every crate `forbid(unsafe_code)` | pass |
| 4 | Fuzzing campaign with retained corpus | `fuzz/` targets for range, cursor, storage key | **not run** (cargo-fuzz absent) |
| 5 | Malformed uploads fail cleanly | worker tests: missing signature, missing trailer; upload 413 test | pass |
| 6 | Failure-injection sweep (disk full, DB locked, tunnel down, OOM) | only corrupt-backup and missing-file publish | **partial** |
| 7 | Verified backup exists and restores | `lectern-backup`; 3 tests including corruption | pass (mechanism) |
| 8 | Full timed restore on a clean VM | — | **not run** |
| 9 | External review of the public surface | `docs/security-review.md` is internal | **not run** |
| 10 | Launch checklist | `docs/gates/release.md` does not exist | **not run** |

Gate 9 / release is **not closed**. Conditions 4, 8, 9 and 10 are the substantive ones and
none of them happened.

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| S-2 | met (local) | `cargo deny` clean; native surface documented |
| S-3 | met (local) | `cargo audit`: 0 vulnerabilities; CI wiring open |
| S-1 | met | workspace lint + `forbid(unsafe_code)` |
| O-2 | partial | backup/restore command + tests; no clean-VM restore |
| V-5 | partial | failure tests for corruption and missing bytes; no fuzzing |

## Deviations from the plan

- **No fuzzing campaign.** Targets exist and are excluded from the workspace by their own
  `[workspace]` table; `cargo fuzz run …` has never been executed.
- **The security review is self-authored.** It found no critical/high issues, but that is
  not an external review and does not satisfy `P9-T5`.
- **Backup is verified, restore-on-clean-VM is not.** The tests use kilobyte files and a
  temporary directory; they do not prove a 290 GB restore or a four-hour window.
- **No disk-full or OOM drill.** SQLite's failure mode and the staging cleanup are reasoned
  about, not observed.
- `cargo deny` initially failed on workspace-internal path dependencies being treated as
  wildcards; the fix was `publish = false` on the internal crates (accurate, not a
  suppression) plus `allow-wildcard-paths`.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| Fuzzing campaign and corpus | Phase 10 / operations |
| External security review | `P9-T5` |
| Clean-VM timed restore, backup encryption | `O-2` |
| Disk-full / OOM / tunnel-loss drills | `P9-T3` |
| Launch checklist (`docs/gates/release.md`) | release |
| Worker seccomp/namespace sandbox | `S-6` follow-up |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: —
