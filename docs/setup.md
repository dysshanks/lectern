---
status: active
phase: 8
updated: 2026-12-07
evidence: Dockerfile
---

# Setup

Four supported paths. All of them need exactly one admin credential; without one the
admin API answers `503` and the public catalogue still works.

| Path | Use when | Credential source |
| --- | --- | --- |
| Proxmox LXC | the target host is Proxmox | `scripts/install.sh` generates it |
| Docker Compose | simplest host install | `.env` from `scripts/setup.sh` |
| NixOS module | the host is already NixOS | `environmentFile`, mode 0600 |
| Bare binary | systemd on Debian, or development | `lectern init` writes `.env` |

The Proxmox path has a full command-by-command guide in
[proxmox-ct.md](proxmox-ct.md). `scripts/install.sh` is the common host installer: it
installs packages, the service user, storage layout, binary, web assets, both units, the
daily verified backup timer and (optionally) Tailscale/Funnel. It is idempotent and never
overwrites an existing credential file.

## 0. Get the source (all paths)

Run the commands in this guide from a root shell. The Proxmox host and container consoles
already are root; on a normal machine, switch with `su -`.

Install Git, then clone the repository and stay at its root for the commands below:

```bash
# Debian / Ubuntu / Proxmox
apt-get update && apt-get install -y git

git clone https://github.com/dysshanks/lectern.git
cd lectern

# verify
git --version
git remote -v
```

macOS: `xcode-select --install` installs Git with the command-line tools, or use
`brew install git`. Windows: install [Git for Windows](https://git-scm.com/download/win)
and run the commands from Git Bash. An existing checkout works too: `cd /path/to/lectern`.

Source builds need Rust 1.88 or newer. The Docker path builds inside its image, and the Nix
path provides the toolchain through its dev shell.

## 1. Docker Compose

### 1.1 Install Docker (once)

Docker is **not** installed by `scripts/setup.sh`. Install Docker Engine and the Compose
plugin from Docker's apt repository on the host:

```bash
apt-get update
apt-get install -y ca-certificates curl
install -m 0755 -d /etc/apt/keyrings
curl -fsSL https://download.docker.com/linux/debian/gpg \
  -o /etc/apt/keyrings/docker.asc
chmod a+r /etc/apt/keyrings/docker.asc

echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] \
https://download.docker.com/linux/debian $(. /etc/os-release && echo "$VERSION_CODENAME") stable" \
  | tee /etc/apt/sources.list.d/docker.list >/dev/null

apt-get update
apt-get install -y docker-ce docker-ce-cli containerd.io \
  docker-buildx-plugin docker-compose-plugin
systemctl enable --now docker
```

Verify the daemon:

```bash
docker run --rm hello-world
docker compose version
docker info
```

Compose now works as root. To use it from a non-root account, add that account to the
root-equivalent `docker` group, then start a new login session:

```bash
usermod -aG docker your-user
```

On Ubuntu, use `linux/ubuntu` for **both** the GPG key URL and the repository URL. On a
Proxmox LXC, Docker also needs `nesting=1,keyctl=1` and is slower and less isolated than the
native path in [proxmox-ct.md](proxmox-ct.md); prefer the native installer there.

### 1.2 Start Lectern

```bash
bash scripts/setup.sh        # writes .env (0600) with a 48-hex admin password
docker compose up --build
```

`setup.sh` never overwrites an existing `.env` unless you run `FORCE=1 bash scripts/setup.sh`.
It prints the password once; it is also the only credential line in `.env`.

The compose file runs two services from one image and one volume:

- `server` — public catalogue, PDF delivery, admin API on `127.0.0.1:8080`
- `worker` — validation queue, separate process, no published port

The container entrypoint applies migrations on first start. Data lives in the
`lectern-data` volume (`/srv/lectern` inside the container): `db/`, `published/`,
`staging/`, `quarantine/`.

Public exposure is deliberately not configured. Put Tailscale Funnel or a TLS reverse proxy
in front of `127.0.0.1:8080`; do not publish the port on `0.0.0.0`. Tailscale install,
Funnel vs tailnet-only access, and reader/admin connection steps are in
[tailscale.md](tailscale.md).

First upload:

```bash
TOKEN='the password printed by setup.sh'
ID=$(curl -fsS -X POST http://127.0.0.1:8080/api/admin/uploads \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"title":"Example","authors":["Ada Lovelace"]}' | sed -E 's/.*"book_id":([0-9]+).*/\1/')
curl -fsS -X PUT "http://127.0.0.1:8080/api/admin/uploads/$ID/content" \
  -H "Authorization: Bearer $TOKEN" --data-binary @book.pdf
curl -fsS -X POST "http://127.0.0.1:8080/api/admin/books/$ID/publish" \
  -H "Authorization: Bearer $TOKEN"
```

The worker has to pick the validation job up before publish succeeds; watch
`docker compose logs -f worker`.

## 2. NixOS

```nix
{
  imports = [ inputs.lectern.nixosModules.default ];

  services.lectern = {
    enable = true;
    environmentFile = "/run/keys/lectern.env"; # LECTERN_ADMIN_PASSWORD=...
    # staticDir = "/srv/lectern/web";          # after scripts/build-web.sh
  };
}
```

The module creates the service account, the storage layout under
`/var/lib/lectern`, and two hardened units (`lectern-server`, `lectern-worker`). It does
not put a credential in the Nix store: create the environment file yourself with mode 0600,
for example:

```bash
install -d -m 0750 /run/keys
printf 'LECTERN_ADMIN_PASSWORD=%s\n' "$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')" \
  > /run/keys/lectern.env
chmod 0600 /run/keys/lectern.env
```

`nix develop` provides Rust, Lean, Node/TypeScript, `sqlite3` and `curl`.

## 3. Bare binary

```bash
bash scripts/build-web.sh
cargo build --release -p lectern-cli

# non-root or Docker-less development: keep data under ./data
./target/release/lectern init --storage-root ./data --env-file .env
set -a; . ./.env; set +a
./target/release/lectern server
```

`lectern init` creates the storage layout, migrates the database, and writes an environment
file with mode 0600 containing a generated 64-hex token. The token is not printed; read it
from the file (or from the systemd `EnvironmentFile`). Pass
`--admin-password 'a long passphrase'` (12+ characters) instead if you prefer a memorable
credential; it is written to the same file. `--force` replaces an existing file.

```bash
lectern init --storage-root /srv/lectern --env-file /etc/lectern/lectern.env --admin-password '...'
systemctl enable --now lectern-server lectern-worker
```

## 4. What is verified

- `lectern init` is executed by the test plan on a temporary directory: layout, migrations,
  file mode 0600, and a working credential.
- `scripts/install.sh --dry-run` is exercised in this repository; shell syntax is checked.
  It has **not** been run against a real Proxmox CT or systemd host.
- The Dockerfile and Compose file are written but **not built here** (no Docker daemon on
  this machine). Treat the image as unverified until `docker compose up --build` has run.
- The flake is written but **not evaluated here** (no Nix). `nix flake check` is the first
  thing to run on a Nix host.
