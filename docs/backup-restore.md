---
status: active
phase: 9
updated: 2026-12-07
evidence: crates/lectern-backup/src/lib.rs
---

# Backup and restore

`lectern backup` produces a self-describing, checksummed snapshot:

```text
backup/
├── manifest.txt
├── db/lectern.sqlite        # VACUUM INTO snapshot, WAL folded in
└── published/<storage_key>  # every row with state = 'published'
```

The manifest is text, written last:

```text
lectern-backup 1
db <sha256> <bytes>
file <sha256> <bytes> <volume> <key>
```

Only published artefacts are included. Quarantine and staging are deliberately excluded:
they are not part of the library, and copying a half-uploaded file into a backup would make
the backup look more complete than it is.

## 1. Create

```bash
# server may stay up: VACUUM INTO takes a consistent snapshot
lectern backup --to /backup/2026-12-07
```

The command refuses nothing on an existing target directory; it writes files beside old
ones and replaces `manifest.txt` at the end. Use a fresh directory per backup.

On an installed host, `lectern-backup.timer` runs this daily at 03:15 UTC and keeps 14
days under `/var/backups/lectern` (`deploy/lectern-backup-run.sh`). The timer is a
convenience, not an off-host backup.

To keep the backup off the machine:

```bash
tar -C /backup/2026-12-07 -czf /backup/lectern-2026-12-07.tar.gz .
# or restic/borg over the directory; the manifest is a plain file
```

A copy on the same disk is not a backup. `O-2` requires an off-host copy and a restore on a
clean VM.

## 2. Restore

```bash
systemctl stop lectern-server lectern-worker
lectern restore --from /backup/2026-12-07 --force
systemctl start lectern-server lectern-worker
curl -fsS http://127.0.0.1:8080/readyz
sqlite3 /srv/lectern/db/lectern.sqlite 'PRAGMA quick_check;'
```

Rules the command enforces:

- `LECTERN_DB` must be `<LECTERN_STORAGE_ROOT>/db/lectern.sqlite`; a restore replaces a
  whole root, not an arbitrary database path.
- Every file hash and the database hash are verified **before** anything is written. A
  corrupt backup changes nothing.
- An existing database is refused unless `--force` is given.
- The database is written to a temporary file and renamed last, after all content files.

## 3. What is tested

| Test | Checks |
| --- | --- |
| `round_trip_restores_database_and_content` | backup → restore into a new root; file bytes, catalogue row and database are usable |
| `restore_refuses_an_existing_database_without_force` | second restore fails; forced restore succeeds |
| `a_corrupt_backup_writes_nothing` | a tampered content file is detected; target database is not created |

Run with `cargo test -p lectern-backup`.

## 4. What is not tested

- **A full timed restore on a clean VM has not been performed.** The local tests use
  kilobyte files and a temporary directory; they prove the mechanism, not the capacity
  arithmetic or the four-hour window a 290 GB restore implies.
- No encryption at rest. Use an encrypted backup target (restic, LUKS, or the provider's
  encryption); the manifest contains hashes, not content, but the database contains the
  audit log and all metadata.
- No retention policy or scheduling. A timer and pruning are deployment choices, not
  application features.
- Backup of `web/`, configuration and the binary is out of scope; they are reproducible
  from the repository and the environment file.

`O-2` therefore remains **open** until the clean-VM restore is timed and recorded in
`docs/gates/phase-9.md`.
