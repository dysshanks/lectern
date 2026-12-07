---
status: draft
phase: 3
updated: 2026-12-07
evidence: docs/deployment.md
---

# Runbook

## 1. Signals

| Signal | Behaviour |
| --- | --- |
| `SIGTERM` (systemd stop/restart) | Stop accepting, drain in-flight requests, writer checkpoints WAL, exit 0. `TimeoutStopSec=30` |
| `SIGINT` (Ctrl-C) | Same path |
| `SIGKILL` (timeout exceeded) | WAL is durable; recovery happens on next open. Investigate why draining took >30 s |

## 2. Health

```bash
systemctl status lectern-server --no-pager
curl -fsS http://127.0.0.1:8080/healthz    # process alive
curl -fsS http://127.0.0.1:8080/readyz     # database reachable
journalctl -u lectern-server -n 100 --no-pager
```

`/readyz` failing while `/healthz` succeeds means the database or the read pool, not the
HTTP stack. Check disk space first: SQLite reports a full disk as a write error, and a full
disk during checkpointing is the one failure worth preventing rather than diagnosing.

## 3. Database operations

```bash
# is it actually in WAL mode?
sqlite3 /srv/lectern/db/lectern.sqlite 'PRAGMA journal_mode;'
# how big is the WAL?
ls -l /srv/lectern/db/
# fold the WAL back in (requires a quiet moment; the service does this on shutdown)
sqlite3 /srv/lectern/db/lectern.sqlite 'PRAGMA wal_checkpoint(TRUNCATE);'
# integrity (takes a lock; expect a latency blip)
sqlite3 /srv/lectern/db/lectern.sqlite 'PRAGMA quick_check;'
```

WAL growth that does not shrink after readers stop means a long-lived read transaction is
being held somewhere. That is a bug (`S-13`), not a tuning problem.

## 4. Migrations

```bash
systemctl stop lectern-server
/usr/local/bin/lectern migrate        # applies pending migrations, then checkpoints
systemctl start lectern-server
```

Migrations run in the writer thread before the listener binds, so a failed migration never
serves traffic from a half-migrated database. Take a copy of `db/` before a migration on a
machine holding data you cannot recreate.

## 5. Capacity checks

```bash
df -h /srv/lectern
du -sh /srv/lectern/published /srv/lectern/db
ss -s                      # socket pressure
systemctl show lectern-server -p MemoryCurrent -p TasksCurrent
```

Compare against `docs/performance-budget.md`. Do not "fix" capacity by raising
`LECTERN_MAX_CATALOGUE_REQUESTS` on a hunch; measure first (Phase 8).

## 6. Drills (run once, record the result)

| Drill | Procedure | Pass condition |
| --- | --- | --- |
| Restart | `systemctl restart lectern-server` | healthy in < 5 s, no data loss |
| Reboot | `reboot`, wait for tunnel | healthy without manual steps |
| Kill -9 | `systemctl kill -s SIGKILL lectern-server`, then start | starts, `quick_check` passes |
| WAL checkpoint | stop, checkpoint, start | WAL file ~0 bytes |
| Disk full | fill a scratch volume, not `/srv` | upload/write fails with a clear error, reads continue |

Results belong in `docs/gates/phase-N.md`, not in a chat log.

## 7. Escalation

If the service crash-loops, read `journalctl -u lectern-server --since -10m` before
changing configuration. The startup errors are designed to name the exact key or SQL
statement that failed.
