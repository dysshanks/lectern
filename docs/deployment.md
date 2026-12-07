---
status: draft
phase: 1
updated: 2026-12-07
evidence: infrastructure/systemd/lectern-server.service
---

# Deployment

Phase 1 delivers the host shape and the service definition. It has **not** been executed
on the target Proxmox host from this repository — treat every command as a runbook to
follow, not as a record of a completed deployment.

Container and NixOS alternatives are documented in [setup.md](setup.md); the Proxmox LXC
path is [proxmox-ct.md](proxmox-ct.md). The Dockerfile, Compose file, flake and
`scripts/install.sh` are written but have not been built/evaluated/run on a real host here.

All commands below assume a checkout of
<https://github.com/dysshanks/lectern.git>; install Git and clone it first, as shown in
[setup.md §0](setup.md).

## 1. VM specification

| Setting | Value |
| --- | --- |
| Name | `lectern` |
| OS | Debian 13 minimal |
| vCPU | 4, type `host` |
| RAM | 8 GB |
| Machine | q35 |
| Disk | 40 GB OS + 290 GB content + growth headroom per `docs/storage.md` |
| Network | VirtIO, one bridge interface |
| Filesystem | ext4 for `/srv` (no exotic mount options; SQLite and the page cache want the default) |

Do not thin-provision the database volume without monitoring: a full disk during a WAL
checkpoint is a corruption risk, not a performance problem.

## 2. Provision

```bash
# as root on the fresh VM
apt update && apt install -y --no-install-recommends ca-certificates curl nftables tailscale
useradd --system --home /srv/lectern --shell /usr/sbin/nologin lectern
install -d -o lectern -g lectern -m 0750 \
  /srv/lectern/{db,published,staging,quarantine,covers,thumbnails,temporary,manifests,web}
install -d -m 0755 /etc/nftables.d
```

## 3. Build and install the binary

Built on the workstation or in CI, copied to the VM. Do not install a Rust toolchain in
production just to compile.

```bash
cargo build --release -p lectern-cli
install -m 0755 target/release/lectern /usr/local/bin/lectern
```

## 4. Service

```bash
install -m 0644 infrastructure/systemd/lectern-server.service /etc/systemd/system/
install -m 0644 infrastructure/systemd/lectern-worker.service /etc/systemd/system/

# Secrets are not committed to the units. Create this file as root, mode 0600, and let
# both units read it via EnvironmentFile=-/etc/lectern/lectern.env.
install -d -m 0750 /etc/lectern
cat > /etc/lectern/lectern.env <<'EOF'
LECTERN_ADMIN_TOKEN=replace-with-at-least-16-characters
LECTERN_MAX_UPLOAD_BYTES=209715200
EOF
chmod 0600 /etc/lectern/lectern.env

systemctl daemon-reload
systemctl enable --now lectern-server lectern-worker
systemctl status lectern-server lectern-worker --no-pager
```

The unit is hardened (`ProtectSystem=strict`, `MemoryDenyWriteExecute`, `NoNewPrivileges`,
`ReadWritePaths` limited to `db/` and `temporary/`) and capped at 512 MB. If it needs more
than that, the budget in `docs/performance-budget.md` was wrong or a leak exists; find out
which before raising it.

## 5. Public access

```bash
tailscale up --ssh
tailscale funnel 8080        # public HTTPS on the tailnet's funnel hostname
nft -f infrastructure/nftables/lectern.nft
```

There is deliberately no public port 80/443 rule: Funnel owns the public entry and
forwards over the tailnet. `tests` cannot verify this from inside the VM — verification is
an external `curl` against the funnel hostname, recorded in `docs/network.md`.

Full setup, the private Serve alternative, and how readers/admins connect from other
machines: [tailscale.md](tailscale.md).

## 6. Verification checklist (Gate 1, and again after every deploy)

| Check | Command | Expected |
| --- | --- | --- |
| Service running | `systemctl is-active lectern-server` | `active` |
| Liveness | `curl -fsS http://127.0.0.1:8080/healthz` | `{"status":"ok",...}` |
| Readiness (database) | `curl -fsS http://127.0.0.1:8080/readyz` | `{"status":"ready",...}` |
| Public path | `curl -fsS https://<funnel>/healthz` | same body |
| Admin surface not public | `nmap -p 8080 <public-ip>` | filtered/closed |
| Restart survival | `systemctl restart lectern-server` | healthy within 5 s, data intact |
| Reboot survival | `reboot`, wait, re-check | healthy without manual steps |
| Database on local disk | `df /srv/lectern/db`, `mount` | local ext4, not network |
| WAL mode | `sqlite3 /srv/lectern/db/lectern.sqlite 'PRAGMA journal_mode;'` | `wal` |
| Admin fails closed | `curl -s -o /dev/null -w '%{http_code}' -X POST http://127.0.0.1:8080/api/admin/uploads` | `401`, or `503` when no token is configured |
| Worker idle | `systemctl is-active lectern-worker` | `active` |

## 7. Not yet deployed

| Artefact | Owner |
| --- | --- |
| Backup timer and restore drill | Timer/service units exist and the installer enables them; no timer has run on a host, and off-host copy + clean-VM restore are still manual |
| Metrics export and alerting | Phase 8 |
| Seccomp/namespace sandbox for the worker | Phase 9 |

The worker unit is installed above but has never run on the target host, and the frontend
build has not been copied to `/srv/lectern/web` in a deployment.
