---
status: proposed
phase: 9
updated: 2026-12-07
evidence: deny.toml
---

# Security review (internal)

Scope: the public read surface, the admin API, the worker and the deployment artefacts, as
implemented through Phase 9. This is a **self-review by the authoring agent**. It is not an
external review, and `P9-T5` is not satisfied by it.

## 1. Method

- Read every request path (`crates/lectern-api`), the worker (`crates/lectern-worker`),
  storage resolution (`crates/lectern-storage`) and the backup format.
- Ran `cargo audit` (0 vulnerabilities against the RustSec database, 107 crates) and
  `cargo deny check` (advisories and licences clean; `bans` reports the duplicate-version
  inventory shown in `docs/dependency-log.md`).
- Checked the policy lints (`L001`–`L013`) and the tests that cover auth, ranges, upload
  limits, publication and backups.
- No fuzzing campaign was run; the targets exist under `fuzz/` and have never been
  executed (`cargo-fuzz` is not installed here).

## 2. Findings

| # | Severity | Finding | Status |
| --- | --- | --- | --- |
| 1 | medium | Admin routes share the public listener. A bearer token is required, but the path is reachable from the public internet if the tunnel forwards `/api/admin/*`. | open; network/tunnel exclusion is `S-7` (Phase 9 deployment) |
| 2 | medium | The worker has process-level isolation (`PrivateNetwork`, `MemoryMax`, unprivileged user) but no seccomp, namespaces, or per-job CPU/time limits. | open; `S-6` partial |
| 3 | low | The admin credential is a long-lived bearer value in an environment file. No rotation, expiry or audit of credential use beyond the action's `audit_log` row. | accepted for a single-operator design; rotate by restart |
| 4 | low | `LECTERN_ADMIN_PASSWORD` is compared as a plaintext bearer value. It is not stored hashed because there is no user database; anyone who can read the environment file can already read the token. | accepted, documented in `docs/administration.md` |
| 5 | low | Delivery does not re-hash content on read. Silent bit rot would be served with a valid `ETag` derived from the originally recorded checksum. | open; Phase 9 follow-up (`S-10`) |
| 6 | low | No per-client rate limiting. A client can consume all transfer permits, denying other readers (`503`), though not exhausting memory. | open; `N-10`, Phase 8/9 |
| 7 | low | Backup contains the audit log and all metadata unencrypted. | operational: use an encrypted target (`docs/backup-restore.md` §4) |
| 8 | info | `rusqlite`/`libsqlite3-sys` is the only native/`unsafe` dependency; it compiles bundled SQLite. | accepted, documented |
| 9 | info | Range parsing accepts only one range and rejects malformed input with `416`; fuzz target exists but has not run. | mechanism tested; fuzzing pending |
| 10 | info | Admin upload writes the body to staging, enforces a counted limit, and removes partial files on every error path. | tested (`oversized_upload_is_rejected_before_a_file_is_kept`) |

## 3. Positive controls verified

- Path traversal is unrepresentable: `StorageKey` is a validated single component, and
  delivery resolves only a numeric book id through the database.
- Quarantined bytes are unreachable: `published_file` filters state, and the test asserts
  `404` before publication.
- Publication cannot expose an unvalidated file: the database transition requires
  `validated`, and the handler moves bytes only for that state. A missing file leaves the
  book unpublished (`publishing_with_missing_bytes_stays_unpublished`).
- Overload rejects with `503` and `Retry-After`; no unbounded queue or spawn.
- No SQL is assembled from input; all statements are static and bound.
- `unsafe` is forbidden in every crate and by the workspace lint.
- Backups verify every hash before writing; a corrupt backup writes nothing.

## 4. Not covered

- External penetration test or review (`P9-T5`).
- Fuzzing campaign and corpus retention (`V-5`).
- Disk-full, OOM and tunnel-loss drills (`P9-T3`).
- Restore on a clean VM, including backup confidentiality (`O-2`).
- Browser-side risks in the vendored PDF.js build (version 4.10.38, not audited here).

## 5. Verdict

No critical or high-severity issue was found in the implemented surface. The two medium
findings are deployment/isolation gaps that the documentation names rather than hides.
This review supports proceeding to an external review; it does not replace one.
