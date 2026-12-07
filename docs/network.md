---
status: draft
phase: 1
updated: 2026-12-07
evidence: none
---

# Network and public entry path

## 1. What is claimed

Only this: the listener binds to `127.0.0.1:8080`, and Tailscale Funnel is the intended
public entry point. Nothing below has been measured yet — this file exists so the
measurement is done before any capacity claim is made.

## 2. Why the tunnel is measured first

The application can only be as fast as the path it sits behind. A 200 MB PDF at 100 Mbps
uplink is ~16 s of transfer no matter how efficient the server is. If the tunnel terminates
TLS, adds its own queueing or throttles, that is the ceiling and the server's numbers are
irrelevant to the user's experience.

Measure the tunnel **with a static file**, before any application code is blamed:

```bash
# from a host outside the tailnet
curl -o /dev/null -w '%{time_starttransfer} %{speed_download}\n' https://<funnel-host>/probe-200mb
```

## 3. Measurements

| Item | Value | Method | Date |
| --- | --- | --- | --- |
| Uplink capacity | not measured | `speedtest` or a known-size upload, repeated 3× | — |
| Funnel throughput (single connection) | not measured | 200 MB static file via Funnel, 3× | — |
| Funnel throughput (10 concurrent) | not measured | `k6` range scenario | — |
| Funnel first-byte latency | not measured | `time_starttransfer`, p50/p95 | — |
| TLS termination point | assumed Funnel | `curl -v` on the public host | — |
| Observed bottleneck at 25 users | not measured | Phase 8 | — |

Until these rows are filled, `docs/performance-budget.md` must not quote a user count as
achieved capacity.

## 4. Planning ceilings (arithmetic, not measurement)

| Uplink | Theoretical | Planning figure (~75 %) |
| --- | --- | --- |
| 50 Mbps | 6.25 MB/s | ~4.7 MB/s |
| 100 Mbps | 12.5 MB/s | ~9.4 MB/s |
| 200 Mbps | 25 MB/s | ~19 MB/s |
| 500 Mbps | 62.5 MB/s | ~47 MB/s |
| 1 Gbps | 125 MB/s | ~94 MB/s |

At 75 % of 100 Mbps, a 200 MB document takes ~21 s. Twenty-five simultaneous readers of
that document need 5 GB of transfer: the link, not the CPU, decides when they finish.

## 5. Deployment note

`tailscale funnel 8080` exposes the local listener. The systemd unit and nftables rules in
`infrastructure/` assume Funnel terminates TLS, so no certificate is managed on the VM.
Setup, tailnet-only Serve, and client access: [tailscale.md](tailscale.md).
If that assumption changes, ADR-0004's transfer comparison must be re-run: TLS placement
decides whether a zero-copy path exists at all.
