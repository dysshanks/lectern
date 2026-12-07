#!/usr/bin/env bash
# Lectern host installer for Debian 12/13 and Proxmox LXC containers.
#
#   sudo bash scripts/install.sh --binary target/release/lectern --web-dir web
#
# It installs packages, the service user, the storage layout, the binary and web assets,
# the two hardened units, the daily verified backup timer and (optionally) Tailscale +
# Funnel. It is idempotent: an existing /etc/lectern/lectern.env is never overwritten.
#
# What it deliberately does NOT do:
#   - create the Proxmox container (docs/proxmox-ct.md does that on the host);
#   - authenticate Tailscale for you (needs an auth key or an interactive login);
#   - apply nftables inside an unprivileged LXC (no CAP_NET_ADMIN) — it warns and skips;
#   - copy backups off-host. A backup on the same disk is not a backup.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

ROOT=/srv/lectern
SVC_USER=lectern
SVC_GROUP=lectern
BIN_DST=/usr/local/bin/lectern
ENV_FILE=/etc/lectern/lectern.env
BACKUP_DIR=/var/backups/lectern
BACKUP_KEEP_DAYS=14

BINARY=""
WEB_DIR="$REPO_ROOT/web"
ADMIN_PASSWORD=""
ADMIN_TOKEN=""
WITH_TAILSCALE=0
TAILSCALE_AUTHKEY=""
TAILSCALE_USERSPACE=0
FUNNEL=0
FIREWALL=0
BACKUP_TIMER=1
SKIP_PACKAGES=0
DRY_RUN=0

FRESH_CREDENTIAL=""
FRESH_CREDENTIAL_KIND=""

usage() {
  cat <<'EOF'
Usage: install.sh [options]

  --binary PATH            lectern binary (default: target/release/lectern or PATH)
  --web-dir DIR            directory containing index.html + dist/ (default: ./web)
  --root DIR               storage root (default: /srv/lectern)
  --user NAME              service user (default: lectern)
  --admin-password PW      admin password (>=12 chars); mutually exclusive with token
  --admin-token TOKEN      admin token (>=16 chars); generated when neither is given
  --env-file PATH          credential env file (default: /etc/lectern/lectern.env)
  --with-tailscale         install Tailscale and enable tailscaled
  --tailscale-authkey KEY  run `tailscale up` with this key (implies --with-tailscale)
  --tailscale-userspace    tailscaled --tun=userspace-networking (no /dev/net/tun)
  --funnel                 run `tailscale funnel --bg 8080` (implies --with-tailscale)
  --firewall               install and load the nftables ruleset (not in an LXC)
  --no-backup-timer        do not enable the daily backup timer
  --skip-packages          do not run apt-get
  --dry-run                print the plan, change nothing
  -h, --help               this text
EOF
}

log() { printf '\n== %s ==\n' "$*"; }
warn() { printf 'WARNING: %s\n' "$*" >&2; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

run() {
  if [ "$DRY_RUN" = 1 ]; then
    printf '+ %s\n' "$*"
  else
    "$@"
  fi
}

while [ $# -gt 0 ]; do
  case "$1" in
    --binary) BINARY="${2:?--binary needs a value}"; shift 2 ;;
    --web-dir) WEB_DIR="${2:?--web-dir needs a value}"; shift 2 ;;
    --root) ROOT="${2:?--root needs a value}"; shift 2 ;;
    --user) SVC_USER="${2:?--user needs a value}"; SVC_GROUP="$SVC_USER"; shift 2 ;;
    --admin-password) ADMIN_PASSWORD="${2:?--admin-password needs a value}"; shift 2 ;;
    --admin-token) ADMIN_TOKEN="${2:?--admin-token needs a value}"; shift 2 ;;
    --env-file) ENV_FILE="${2:?--env-file needs a value}"; shift 2 ;;
    --with-tailscale) WITH_TAILSCALE=1; shift ;;
    --tailscale-authkey) TAILSCALE_AUTHKEY="${2:?--tailscale-authkey needs a value}"; WITH_TAILSCALE=1; shift 2 ;;
    --tailscale-userspace) TAILSCALE_USERSPACE=1; WITH_TAILSCALE=1; shift ;;
    --funnel) FUNNEL=1; WITH_TAILSCALE=1; shift ;;
    --firewall) FIREWALL=1; shift ;;
    --no-backup-timer) BACKUP_TIMER=0; shift ;;
    --skip-packages) SKIP_PACKAGES=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown option: $1 (see --help)" ;;
  esac
done

[ -n "$ADMIN_PASSWORD" ] && [ -n "$ADMIN_TOKEN" ] && die "set only one of --admin-password / --admin-token"
if [ "$FIREWALL" = 1 ] && [ "$WITH_TAILSCALE" = 0 ]; then
  die "--firewall allows SSH only over tailscale0; pass --with-tailscale (or apply the ruleset manually)"
fi
if [ -n "$ADMIN_PASSWORD" ] && [ "${#ADMIN_PASSWORD}" -lt 12 ]; then
  die "--admin-password must be at least 12 characters"
fi
if [ -n "$ADMIN_TOKEN" ] && [ "${#ADMIN_TOKEN}" -lt 16 ]; then
  die "--admin-token must be at least 16 characters"
fi

if [ -z "$BINARY" ]; then
  for candidate in "$REPO_ROOT/target/release/lectern" /usr/local/bin/lectern; do
    if [ -x "$candidate" ]; then BINARY="$candidate"; break; fi
  done
fi
[ -n "$BINARY" ] && [ -x "$BINARY" ] || die "no lectern binary; build one or pass --binary PATH"
BINARY="$(cd "$(dirname "$BINARY")" && pwd)/$(basename "$BINARY")"

[ -f "$WEB_DIR/index.html" ] && [ -d "$WEB_DIR/dist" ] || die "$WEB_DIR/index.html or $WEB_DIR/dist missing; run scripts/build-web.sh"
WEB_DIR="$(cd "$WEB_DIR" && pwd)"

if [ "$DRY_RUN" != 1 ]; then
  [ "$(id -u)" -eq 0 ] || die "run as root (or use --dry-run)"
  command -v systemctl >/dev/null || die "systemd is required"
  is_lxc() {
    [ -f /run/systemd/container ] && [ "$(cat /run/systemd/container)" = "lxc" ]
  }
else
  is_lxc() { return 1; }
fi

log "plan"
printf '  binary:      %s\n' "$BINARY"
printf '  web:         %s\n' "$WEB_DIR"
printf '  root:        %s\n' "$ROOT"
printf '  service:     %s:%s\n' "$SVC_USER" "$SVC_GROUP"
printf '  env file:    %s\n' "$ENV_FILE"
printf '  backups:     %s (keep %s days, timer=%s)\n' "$BACKUP_DIR" "$BACKUP_KEEP_DAYS" "$BACKUP_TIMER"
printf '  tailscale:   %s (funnel=%s, userspace=%s)\n' "$WITH_TAILSCALE" "$FUNNEL" "$TAILSCALE_USERSPACE"
printf '  firewall:    %s\n' "$FIREWALL"
printf '  dry run:     %s\n' "$DRY_RUN"

if [ "$SKIP_PACKAGES" != 1 ]; then
  log "packages"
  if [ "$DRY_RUN" = 0 ]; then
    command -v apt-get >/dev/null || die "only Debian/Ubuntu (apt-get) is supported; use --skip-packages"
  fi
  run apt-get update
  run apt-get install --yes --no-install-recommends ca-certificates curl sqlite3
  if [ "$FIREWALL" = 1 ]; then
    run apt-get install --yes --no-install-recommends nftables
  fi
fi

if [ "$WITH_TAILSCALE" = 1 ] && ! command -v tailscale >/dev/null 2>&1; then
  log "tailscale package (vendor script)"
  # Tailscale's official installer selects the right Debian repository for this release.
  # It is an explicit opt-in because it executes a remote script.
  run sh -c 'curl -fsSL https://tailscale.com/install.sh | sh'
fi

log "service user and layout"
if ! getent group "$SVC_GROUP" >/dev/null 2>&1; then
  run groupadd --system "$SVC_GROUP"
fi
if ! id -u "$SVC_USER" >/dev/null 2>&1; then
  run useradd --system --home "$ROOT" --shell /usr/sbin/nologin --gid "$SVC_GROUP" "$SVC_USER"
fi
run install -d -m 0750 /etc/lectern
for dir in db published staging quarantine covers thumbnails temporary manifests web; do
  run install -d -o "$SVC_USER" -g "$SVC_GROUP" -m 0750 "$ROOT/$dir"
done
run install -d -o "$SVC_USER" -g "$SVC_GROUP" -m 0750 "$BACKUP_DIR"

log "binary and web assets"
run install -m 0755 "$BINARY" "$BIN_DST"
run cp -a "$WEB_DIR/." "$ROOT/web/"
run chown -R "$SVC_USER:$SVC_GROUP" "$ROOT/web"

log "credential"
if [ -f "$ENV_FILE" ]; then
  warn "$ENV_FILE exists; keeping it (delete it deliberately to rotate)"
else
  if [ -n "$ADMIN_PASSWORD" ]; then
    credential_line="LECTERN_ADMIN_PASSWORD=$ADMIN_PASSWORD"
    FRESH_CREDENTIAL="$ADMIN_PASSWORD"
    FRESH_CREDENTIAL_KIND="password"
  else
    token="${ADMIN_TOKEN:-$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')}"
    credential_line="LECTERN_ADMIN_TOKEN=$token"
    FRESH_CREDENTIAL="$token"
    FRESH_CREDENTIAL_KIND="token"
  fi
  if [ "$DRY_RUN" = 1 ]; then
    echo "+ (umask 077; write $ENV_FILE with the admin credential and max upload size)"
  else
    (umask 077; printf '%s\nLECTERN_MAX_UPLOAD_BYTES=209715200\n' "$credential_line" > "$ENV_FILE")
    chmod 0600 "$ENV_FILE"
    chown root:root "$ENV_FILE"
  fi
fi

log "systemd units"
install_unit() {
  local name="$1"
  local source="$REPO_ROOT/infrastructure/systemd/$name"
  [ -f "$source" ] || die "missing $source (run from the repository checkout)"
  if [ "$DRY_RUN" = 1 ]; then
    echo "+ install $source -> /etc/systemd/system/$name (paths templated for $ROOT)"
  else
    sed -e "s#/srv/lectern#$ROOT#g" \
        -e "s#User=lectern#User=$SVC_USER#" \
        -e "s#Group=lectern#Group=$SVC_GROUP#" \
        "$source" > "/etc/systemd/system/$name"
    chmod 0644 "/etc/systemd/system/$name"
  fi
}
for unit in lectern-server.service lectern-worker.service lectern-backup.service lectern-backup.timer; do
  install_unit "$unit"
done
[ -f "$REPO_ROOT/deploy/lectern-backup-run.sh" ] || die "missing deploy/lectern-backup-run.sh"
run install -m 0755 "$REPO_ROOT/deploy/lectern-backup-run.sh" /usr/local/bin/lectern-backup-run

log "migrate"
run runuser -u "$SVC_USER" -- env \
  LECTERN_DB="$ROOT/db/lectern.sqlite" \
  LECTERN_STORAGE_ROOT="$ROOT" \
  "$BIN_DST" migrate

log "services"
run systemctl daemon-reload
run systemctl enable lectern-server.service lectern-worker.service
# restart (not just enable) so re-running the installer picks up a replaced binary/env.
run systemctl restart lectern-server.service lectern-worker.service
if [ "$BACKUP_TIMER" = 1 ]; then
  run systemctl enable --now lectern-backup.timer
fi

if [ "$WITH_TAILSCALE" = 1 ]; then
  log "tailscale"
  if [ "$TAILSCALE_USERSPACE" = 1 ] && [ "$DRY_RUN" = 0 ]; then
    if ! grep -q 'userspace-networking' /etc/default/tailscaled 2>/dev/null; then
      printf 'FLAGS="--tun=userspace-networking"\n' >> /etc/default/tailscaled
    fi
  fi
  run systemctl enable --now tailscaled.service
  if [ -n "$TAILSCALE_AUTHKEY" ]; then
    run tailscale up --authkey "$TAILSCALE_AUTHKEY" --ssh
  elif [ "$DRY_RUN" = 0 ]; then
    warn "Tailscale is not authenticated yet; run: tailscale up --ssh"
  fi
  if [ "$FUNNEL" = 1 ]; then
    if [ -n "$TAILSCALE_AUTHKEY" ]; then
      run tailscale funnel --bg 8080
    elif [ "$DRY_RUN" = 0 ]; then
      warn "Funnel not enabled: authenticate with 'tailscale up --ssh', then run 'tailscale funnel --bg 8080'"
    fi
  fi
fi

if [ "$FIREWALL" = 1 ]; then
  log "firewall"
  if is_lxc; then
    warn "LXC detected: nftables needs CAP_NET_ADMIN and would fail here; skipping."
    warn "Use the Proxmox firewall and Tailscale instead (docs/proxmox-ct.md §7)."
  else
    run install -d -m 0755 /etc/nftables.d
    run install -m 0644 "$REPO_ROOT/infrastructure/nftables/lectern.nft" /etc/nftables.d/lectern.nft
    if [ ! -f /etc/nftables.conf ]; then
      if [ "$DRY_RUN" = 1 ]; then echo "+ create /etc/nftables.conf including /etc/nftables.d/*.nft"; else
        printf 'include "/etc/nftables.d/*.nft"\n' > /etc/nftables.conf
      fi
    elif ! grep -q 'nftables.d' /etc/nftables.conf; then
      if [ "$DRY_RUN" = 1 ]; then echo "+ append include to /etc/nftables.conf"; else
        printf '\ninclude "/etc/nftables.d/*.nft"\n' >> /etc/nftables.conf
      fi
    fi
    run nft -f /etc/nftables.d/lectern.nft
    run systemctl enable --now nftables.service
    warn "this ruleset allows SSH only over tailscale0; keep an existing session open until verified"
  fi
fi

if [ "$DRY_RUN" = 0 ]; then
  log "health"
  healthy=0
  for _ in $(seq 1 30); do
    if curl -fsS http://127.0.0.1:8080/readyz >/dev/null 2>&1; then healthy=1; break; fi
    sleep 1
  done
  if [ "$healthy" = 1 ]; then
    printf 'readyz: ok\n'
  else
    warn "readyz did not answer within 30 s; check: journalctl -u lectern-server -n 50 --no-pager"
  fi
fi

log "done"
printf '  storage:  %s\n' "$ROOT"
printf '  units:    lectern-server, lectern-worker, lectern-backup.timer\n'
printf '  env:      %s (0600)\n' "$ENV_FILE"
if [ -n "$FRESH_CREDENTIAL" ] && [ "$DRY_RUN" = 0 ]; then
  printf '  admin %s: %s\n' "$FRESH_CREDENTIAL_KIND" "$FRESH_CREDENTIAL"
  printf '            (shown once; also in %s)\n' "$ENV_FILE"
elif [ "$DRY_RUN" = 1 ]; then
  printf '  admin credential: would be written to %s (not shown in dry run)\n' "$ENV_FILE"
else
  printf '  admin credential unchanged in %s\n' "$ENV_FILE"
fi
if [ "$WITH_TAILSCALE" = 0 ]; then
  printf '  public:   install Tailscale later: --with-tailscale [--funnel]\n'
fi
printf '\nNext: docs/proxmox-ct.md §8 for verification, first upload and off-host backups.\n'
