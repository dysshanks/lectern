---
status: active
phase: 9
updated: 2026-12-07
evidence: docs/proxmox-ct.md
---

# Tailscale and public access

Lectern binds to `127.0.0.1:8080` and serves plain HTTP. Tailscale provides both the
private tailnet path and the public HTTPS entry point; there is no certificate or reverse
proxy to manage on the host.

## 1. Choose an access model

| Model | Server command | Who can read | Tailscale account |
| --- | --- | --- | --- |
| Private tailnet | `tailscale serve --bg 8080` | your tailnet members and shared users | yes |
| Public Funnel | `tailscale funnel --bg 8080` | anyone with the URL | no |

Funnel is public and also reachable by tailnet members, so do not enable both on port 443.
The admin API is on the same listener as the catalogue in both models; only the bearer
credential separates them.

## 2. Install and authenticate on the server

Run these commands as root on the server; the Proxmox host and container consoles already
are root.

If you used the installer, rerun it with Tailscale (it keeps the existing credential):

```bash
/path/to/lectern/scripts/install.sh \
  --binary /opt/lectern/target/release/lectern \
  --with-tailscale
```

Manual install on Debian/Ubuntu:

```bash
curl -fsSL https://tailscale.com/install.sh | sh
systemctl enable --now tailscaled
tailscale up
```

`tailscale up` prints a login URL. Open it, sign in to the account that owns the tailnet,
and approve the machine. Check it:

```bash
tailscale status
tailscale ip -4
```

`--ssh` is optional (`tailscale up --ssh`); it enables Tailscale SSH only if your ACL
allows it and is not needed for the library.

### Enable MagicDNS and HTTPS

In the Tailscale admin console, open **DNS** and enable:

- **MagicDNS** — gives the machine a name like `lectern.tailnet-name.ts.net`;
- **HTTPS Certificates** — lets Serve/Funnel obtain a certificate.

Funnel also has to be enabled for the tailnet. If it is off, `tailscale funnel` prints the
exact console URL to enable it. Wait until `tailscale cert` would succeed before exposing
the service; the first certificate can take a minute.

## 3. Publish Lectern

### Public: Funnel

```bash
tailscale funnel --bg 8080
tailscale funnel status
```

The status output contains the public URL, normally:

```text
https://lectern.tailnet-name.ts.net
```

Funnel terminates TLS and forwards to `127.0.0.1:8080`; do **not** open 80/443 on the
router or host firewall. Funnel only publishes on 443, 8443 or 10000; the local backend can
still be 8080. `--bg` keeps the mapping after you log out.

### Private: Serve

Use this when the library is only for your tailnet and should not have a public URL:

```bash
tailscale serve --bg 8080
tailscale serve status
```

Tailnet members then use `https://lectern.tailnet-name.ts.net` with Tailscale connected.
A direct `http://100.x.y.z:8080` request does **not** work, because the server is bound to
loopback; Serve is the proxy that makes it reachable.

## 4. How readers connect

### Public readers (Funnel)

Send them the Funnel URL. They need no Tailscale account or client:

```bash
curl -fsS https://lectern.tailnet-name.ts.net/healthz
```

Open the URL in a browser to browse and read. Test from a phone on cellular data, not from
the server or the same LAN, to prove the public path.

### Tailnet readers (Serve)

1. In the admin console, invite the reader under **Users → Invite external users**.
2. They install Tailscale from <https://tailscale.com/download> (or, on Linux, run
   `curl -fsSL https://tailscale.com/install.sh | sh` and `tailscale up` as root).
3. They sign in, accept the invite/share, and confirm `tailscale status` lists `lectern`.
4. They open `https://lectern.tailnet-name.ts.net` while Tailscale is connected.

The reader's client must be online; there is no cached/offline copy.

### Admin access

The admin API uses the same URL plus a bearer credential. Use whichever is configured in
`/etc/lectern/lectern.env`: `LECTERN_ADMIN_PASSWORD` or `LECTERN_ADMIN_TOKEN`.

```bash
export LECTERN_URL=https://lectern.tailnet-name.ts.net
export LECTERN_ADMIN_PASSWORD='the value from /etc/lectern/lectern.env'

curl -fsS "$LECTERN_URL/healthz"

curl -fsS -X POST "$LECTERN_URL/api/admin/uploads" \
  -H "Authorization: Bearer $LECTERN_ADMIN_PASSWORD" \
  -H 'Content-Type: application/json' \
  -d '{"title":"Example","authors":["Ada Lovelace"]}'
```

Upload and publish follow the flow in [setup.md](setup.md) §1.2 / [administration.md](administration.md).
Do not share the admin credential with readers: on the Funnel path the admin endpoints are
reachable from the internet and are protected only by that bearer credential. Rotate it by
editing the env file and restarting both units.

## 5. Verify end to end

On the server:

```bash
curl -fsS http://127.0.0.1:8080/readyz
tailscale status
tailscale funnel status      # or: tailscale serve status
```

From a machine outside the tailnet (phone hotspot is ideal):

```bash
curl -fsS https://lectern.tailnet-name.ts.net/healthz
curl -fsS 'https://lectern.tailnet-name.ts.net/api/catalogue?limit=1'
```

From a tailnet-only client:

```bash
tailscale ping lectern
curl -fsS https://lectern.tailnet-name.ts.net/healthz
```

Expected: `200` with the same JSON body as the local `/healthz`. A certificate warning or
`502` means Serve/Funnel is not configured or the local service is down, not that the
catalogue is broken.

## 6. Proxmox LXC

Inside an unprivileged container, Tailscale needs `/dev/net/tun` passed through from the
host, or userspace networking. The complete host-side commands, the two device lines and the
userspace fallback are in [proxmox-ct.md](proxmox-ct.md) §5.

## 7. Troubleshooting

| Symptom | Check / fix |
| --- | --- |
| `Funnel is not enabled` | Open the console URL printed by the command; enable Funnel for the tailnet |
| `HTTPS is not enabled` | Admin console → DNS → enable HTTPS Certificates and MagicDNS |
| Funnel URL returns `502` | `curl -fsS http://127.0.0.1:8080/readyz`; check `lectern-server` |
| Funnel URL returns `404` | The mapping is for a different local port; rerun `tailscale funnel --bg 8080` |
| `tailscale up` never completes | Outbound UDP 41641 and DNS; run `tailscale netcheck` |
| Machine is offline in `tailscale status` | Check `systemctl status tailscaled`; check time sync |
| Tailnet client gets connection refused | You used `http://100.x:8080`; use the Serve HTTPS URL (`tailscale serve status`) |
| Serve/Funnel conflict on 443 | Use one model per port; remove the previous mapping before switching |
| CT has no `/dev/net/tun` | Apply the Proxmox device passthrough and restart the CT, or use userspace mode |
| Admin returns `503` | No credential configured; env file missing/unreadable |
| Admin returns `401` | Wrong credential; both token and password set, or the unit was not restarted |

## 8. Security notes

- Funnel publishes the listener to the internet; Tailscale ACLs do not restrict public
  Funnel traffic. The catalogue is meant to be public, but the admin API is on the same
  listener and relies on the bearer credential.
- Use a long generated token/password, keep `/etc/lectern/lectern.env` at mode 0600, and
  rotate if it may have leaked.
- Do not change `LECTERN_BIND` to `0.0.0.0` to "make Tailscale work"; Serve/Funnel already
  reaches loopback. If you do, firewall the port to `tailscale0` only.
- TLS terminates at Tailscale. There is no certificate on the host and no port 80/443 to
  open.
- Throughput through Funnel has not been measured; do not use `BENCH-pdf-001` as a public
  network claim (`docs/network.md`).

## 9. What is not verified here

The commands in this guide are the documented Tailscale workflow, but Funnel/Serve and a
real tailnet were not exercised in this repository's test environment. The first real
deployment should record the external `curl` results and the Funnel hostname in
`docs/network.md`.
