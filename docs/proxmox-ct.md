---
status: active
phase: 9
updated: 2026-12-07
evidence: scripts/install.sh
---

# Install in a Proxmox LXC container

Command-by-command, from the Proxmox host shell. Replace `100` with the CT id you want and
`vmbr0`/`local-lvm` with your bridge/storage names.

This guide uses **native systemd inside the CT**, not Docker-in-LXC. The container is
unprivileged; Tailscale gets `/dev/net/tun` passed through (or userspace networking). The
installer skips nftables in an LXC, because an unprivileged container cannot load a ruleset
(`CAP_NET_ADMIN`).

## 1. Host: template and container

```bash
pveam update
pveam available --section system | grep -i debian
pveam download local debian-13-standard_13.1-1_amd64.tar.zst   # use the name listed above
```

```bash
pct create 100 local:vztmpl/debian-13-standard_13.1-1_amd64.tar.zst \
  --hostname lectern \
  --cores 4 \
  --memory 4096 \
  --swap 1024 \
  --rootfs local-lvm:340 \
  --net0 name=eth0,bridge=vmbr0,ip=dhcp \
  --unprivileged 1 \
  --features nesting=1,keyctl=1 \
  --onboot 1 \
  --description "Lectern digital library"
pct start 100
pct status 100
```

`340` GB matches `docs/storage.md` (OS + ~290 GB content + reserve). Thin-provisioned
storage must be monitored: a full disk during a SQLite checkpoint is a corruption risk.

Check the container:

```bash
pct exec 100 -- sh -c 'cat /etc/os-release | head -2; systemctl is-system-running || true'
```

## 2. Host: build the artefacts

Git is only needed on the build host; the CT receives a tarball, not a checkout. On the
Proxmox host (or another Debian build machine), install Git and clone the repository:

```bash
sudo apt-get update && sudo apt-get install -y git
git clone https://github.com/dysshanks/lectern.git
cd lectern
```

On a macOS or Windows build host, install Git first (`xcode-select --install` or
[Git for Windows](https://git-scm.com/download/win)); the clone command is the same.

Do not install a Rust/Node toolchain inside production.

```bash
cargo build --release -p lectern-cli
bash scripts/build-web.sh          # requires tools/.tooling/tsc5 (see docs/frontend.md)

tar -C . -czf /tmp/lectern-ct.tgz \
  target/release/lectern web scripts/install.sh deploy infrastructure
```

## 3. Push into the CT

```bash
pct push 100 /tmp/lectern-ct.tgz /tmp/lectern-ct.tgz
pct exec 100 -- mkdir -p /opt/lectern
pct exec 100 -- tar -xzf /tmp/lectern-ct.tgz -C /opt/lectern
pct exec 100 -- /opt/lectern/scripts/install.sh --help
```

## 4. Install

The installer generates a 48-hex admin token when you do not pass a credential, writes it to
`/etc/lectern/lectern.env` (mode 0600), and prints it once.

```bash
pct exec 100 -- /opt/lectern/scripts/install.sh \
  --binary /opt/lectern/target/release/lectern \
  --web-dir /opt/lectern/web
```

Use a password instead (12+ characters) if you prefer:

```bash
pct exec 100 -- /opt/lectern/scripts/install.sh \
  --binary /opt/lectern/target/release/lectern \
  --admin-password 'a long memorable passphrase'
```

What it did:

- installed `ca-certificates`, `curl`, `sqlite3`;
- created the `lectern` system user and `/srv/lectern/{db,published,staging,quarantine,...}`;
- installed `/usr/local/bin/lectern` and the web assets in `/srv/lectern/web`;
- wrote `/etc/lectern/lectern.env` (0600) and ran `lectern migrate` as `lectern`;
- installed and started `lectern-server`, `lectern-worker`, and `lectern-backup.timer`;
- skipped nftables because this is an LXC.

Check:

```bash
pct exec 100 -- systemctl status lectern-server lectern-worker --no-pager
pct exec 100 -- curl -fsS http://127.0.0.1:8080/healthz
pct exec 100 -- curl -fsS http://127.0.0.1:8080/readyz
pct exec 100 -- systemctl list-timers lectern-backup.timer --no-pager
```

## 5. Tailscale inside the CT

Choose **one** path. For installing Tailscale elsewhere, public Funnel vs private Serve,
and the exact steps readers use, see [tailscale.md](tailscale.md).

### 5a. TUN passthrough (best throughput)

On the host, append to `/etc/pve/lxc/100.conf`:

```bash
cat >> /etc/pve/lxc/100.conf <<'EOF'
lxc.cgroup2.devices.allow: c 10:200 rwm
lxc.mount.entry: /dev/net/tun dev/net/tun none bind,create=file
EOF
pct restart 100
pct exec 100 -- ls -l /dev/net/tun
```

Then run the installer again with Tailscale (it is idempotent and keeps the credential):

```bash
pct exec 100 -- /opt/lectern/scripts/install.sh \
  --binary /opt/lectern/target/release/lectern \
  --with-tailscale
```

Authenticate and expose Funnel:

```bash
pct exec 100 -- tailscale up --ssh
# open the printed URL, approve the machine, then:
pct exec 100 -- tailscale funnel --bg 8080
pct exec 100 -- tailscale funnel status
```

If Funnel is not enabled for the tailnet, Tailscale prints the URL that enables it.

### 5b. Userspace networking (no /dev/net/tun)

For a locked-down unprivileged CT where device passthrough is not allowed:

```bash
pct exec 100 -- /opt/lectern/scripts/install.sh \
  --binary /opt/lectern/target/release/lectern \
  --with-tailscale --tailscale-userspace
pct exec 100 -- tailscale up --ssh
pct exec 100 -- tailscale funnel --bg 8080
```

This drops the TUN device and is slower. It has **not** been verified with this build; run
the funnel check below before relying on it.

### 5c. Tailscale on the host instead

If neither works, run Tailscale on the Proxmox host, set
`LECTERN_BIND=0.0.0.0:8080` in `/etc/lectern/lectern.env`, and proxy/funnel to the CT's
address. That exposes 8080 to the LAN, so add a Proxmox firewall rule limiting it to the
host. This is the least isolated option.

## 6. Verify the public path

From your workstation (not the host):

```bash
curl -fsS https://lectern.<your-tailnet>.ts.net/healthz
curl -fsS https://lectern.<your-tailnet>.ts.net/api/catalogue?limit=1
```

## 7. Proxmox firewall (instead of nftables)

The installer skipped nftables. If the CT has a public/LAN interface, restrict it at the
Proxmox layer: **CT → Firewall → Add**, or CLI:

```bash
pct set 100 -description "Lectern; admin via tailnet only"
# Example only — adjust source addresses before applying:
# pve-firewall localnet ...
```

Do not open 8080 publicly; Funnel terminates TLS and reaches the CT over the tailnet.
The admin API stays on the same listener, protected by the bearer credential.

## 8. First document

Public reading works immediately after seeding; uploads need the admin credential.

Optional smoke data inside the CT:

```bash
pct exec 100 -- runuser -u lectern -- env \
  LECTERN_DB=/srv/lectern/db/lectern.sqlite LECTERN_STORAGE_ROOT=/srv/lectern \
  /usr/local/bin/lectern seed --books 25
```

Upload a real PDF from the host (push it into the CT first):

```bash
pct push 100 ./book.pdf /tmp/book.pdf
pct exec 100 -- bash -lc '
  set -euo pipefail
  . /etc/lectern/lectern.env
  AUTH="Authorization: Bearer ${LECTERN_ADMIN_TOKEN:-$LECTERN_ADMIN_PASSWORD}"
  ID=$(curl -fsS -X POST http://127.0.0.1:8080/api/admin/uploads \
        -H "$AUTH" -H "Content-Type: application/json" \
        -d "{\"title\":\"Example\",\"authors\":[\"Ada Lovelace\"]}" \
        | sed -E "s/.*\"book_id\":([0-9]+).*/\1/")
  curl -fsS -X PUT "http://127.0.0.1:8080/api/admin/uploads/$ID/content" \
       -H "$AUTH" --data-binary @/tmp/book.pdf
  for _ in $(seq 1 30); do
    curl -fsS -X POST "http://127.0.0.1:8080/api/admin/books/$ID/publish" \
         -H "$AUTH" && break
    sleep 1
  done
  echo "book id: $ID"
'
```

A `409` from publish means the worker has not finished validating yet; wait and retry.
`journalctl -u lectern-worker -n 20 --no-pager` shows the reason if it failed.

## 9. Backups

The timer runs daily at 03:15 UTC and keeps 14 days under `/var/backups/lectern`:

```bash
pct exec 100 -- systemctl start lectern-backup.service
pct exec 100 -- ls -lh /var/backups/lectern
pct exec 100 -- journalctl -u lectern-backup.service -n 20 --no-pager
```

Copy backups off the CT (and off the Proxmox host). A snapshot on the same disk is not a
backup:

```bash
pct pull 100 /var/backups/lectern/<timestamp> /backup/lectern-<timestamp> -r
```

Restore procedure, verification rules and what remains unproven: `docs/backup-restore.md`.

## 10. Updates

```bash
# on the build host, in the repository checkout
cd /path/to/lectern
git pull --ff-only
cargo build --release -p lectern-cli
bash scripts/build-web.sh
tar -C web -czf /tmp/web-new.tgz .
pct push 100 target/release/lectern /tmp/lectern-new
pct push 100 /tmp/web-new.tgz /tmp/web-new.tgz

# in the CT
pct exec 100 -- bash -lc '
  set -e
  systemctl stop lectern-server lectern-worker
  install -m 0755 /tmp/lectern-new /usr/local/bin/lectern
  install -d -o lectern -g lectern -m 0750 /srv/lectern/web
  tar -xzf /tmp/web-new.tgz -C /srv/lectern/web
  chown -R lectern:lectern /srv/lectern/web
  runuser -u lectern -- env LECTERN_DB=/srv/lectern/db/lectern.sqlite \
    LECTERN_STORAGE_ROOT=/srv/lectern /usr/local/bin/lectern migrate
  systemctl start lectern-server lectern-worker
  curl -fsS http://127.0.0.1:8080/readyz
'
```

## 11. Troubleshooting

| Symptom | Check / fix |
| --- | --- |
| `readyz` fails | `journalctl -u lectern-server -n 50`; disk space (`df -h /srv/lectern`); DB path in `lectern.env`/unit |
| Admin returns `503` | `LECTERN_ADMIN_TOKEN`/`LECTERN_ADMIN_PASSWORD` missing or unreadable; env file must be 0600 and readable by root/systemd |
| Admin returns `401` | Wrong credential; both token and password set (startup rejects that combination) |
| Upload `413` | Larger than `LECTERN_MAX_UPLOAD_BYTES` (default 200 MiB) |
| Publish `409` | Worker has not validated yet, or the job failed; check `lectern-worker` logs |
| `/dev/net/tun` missing | §5a host lines + `pct restart 100`; or use §5b |
| `tailscale funnel` fails | Funnel not enabled for the tailnet, HTTPS disabled, or no `tailscale up` yet |
| nftables fails in CT | Expected: unprivileged CT has no `CAP_NET_ADMIN`; use Proxmox firewall (§7) |
| Service won't start in CT | Ensure `--features nesting=1,keyctl=1`; check `systemctl status` for sandbox errors |
| Disk grows unexpectedly | staging/quarantine after failed uploads; check `du -sh /srv/lectern/*`; check WAL size |

## 12. What was and was not verified

- `scripts/install.sh --dry-run` is exercised in this repository; shell syntax is checked.
- The installer has **not** been run on a real Proxmox host or CT in this environment.
- The TUN passthrough lines are the standard Proxmox/Tailscale recipe but were not applied
  to a live container here.
- Funnel, firewall and backup-timer behaviour are documented from the units and commands,
  not observed on a Proxmox host.
