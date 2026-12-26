# Self-hosted relay — deploy and run

`orrery-relay` on its own: for a relay run apart from Orrery Cloud's one image (`cloud/Dockerfile`
already carries a relay behind the cloud's Caddy; you do not need this to run Orrery Cloud). Use it to
put a relay closer to your machines, or on hardware you control. What the relay is: platform plan
[02](../../../docs/plans/02-relay.md), harness decision 0045; it keeps nothing but routing, speaks TLS
and is trusted ([decision 0008](../../../docs/decisions/0008-sign-in-network-relay.md) §3).

| File | What |
|---|---|
| `Dockerfile` | static musl `orrery-relay` on `distroless/static` (nonroot); amd64 + arm64 |
| `compose.yml` | the relay + Caddy (TLS, port 443 only) |
| `Caddyfile` | TLS-ALPN-01 certificate, tokens dropped from the access log |
| `.env.example` | the settings |
| `orrery-relay.service` | systemd unit for a machine without Docker (hardened, `DynamicUser`) |

The image is `ghcr.io/kouji-dev/orrery-relay:<version>` (also `:<major.minor>` and `:latest`), built from a
`harness-v*` tag, the same commit as the CLI release, by `.github/workflows/relay.yml`. A tag does not start it: after
a harness release, run it by hand with that tag and `push` on.

- It is a private package until its owner makes it public on GitHub: `docker login ghcr.io` with a token that may read
  packages, or build it here (`docker compose up -d --build`, or the command at the top of the `Dockerfile`).
- A version whose workflow was not run has no image: `docker compose pull` answers "not found".

## Settings

| Variable | Required | What |
|---|---|---|
| `RELAY_DOMAIN` | yes (compose) | Public host name; Caddy's certificate |
| `CLOUD_URL` | yes | The Orrery Cloud origin the relay asks about tokens and tells about presence (`/api/v1` is added) |
| `RELAY_TOKEN` | yes | The control plane's `RELAY_TOKEN`, exactly. Guards the cloud's `/relay/*` hooks and the relay's `/hint` and `/revoke` |
| `RELAY_PUBLIC_CLOUD_URL` | no | The cloud URL `GET /info` tells clients, when `CLOUD_URL` is a private address (the one-image compose sets it to the public origin); default `CLOUD_URL` |
| `RELAY_LISTEN` | no | `0.0.0.0:8790` in the image, `127.0.0.1:8790` for the bare binary |
| `RELAY_TLS_CERT`, `RELAY_TLS_KEY` | no | PEM files: the relay serves TLS itself (no Caddy) |
| `RELAY_CONFIG` | no | A TOML file with the same keys (`listen`, `cloud_url`, `relay_token`, `tls_cert`, `tls_key`, and a `[limits]` table, below); flags and variables win |
| `ACME_EMAIL` | yes (compose) | Let's Encrypt contact |
| `ORRERY_RELAY_TAG` | no | Image tag; pin a version in production |
| `RUST_LOG` | no | `orrery_relay=info` (default), `debug` to trace routing |

### Limits

Every limit is a flag, a variable, and a key under `[limits]` in `RELAY_CONFIG`; `0` turns a count
or a rate off. `GET /info` shows the ones in force (`limits`). A socket closed for breaking one gets a
close frame whose reason names the limit and the variable that moves it.

| Variable | Default | Broken: |
|---|---|---|
| `RELAY_MAX_MESSAGE_BYTES` | `16777216` (16 MiB) | close `1009`; over twice that the connection is cut |
| `RELAY_MAX_CLIENT_RATE` | `100` messages/s per client socket (bursts of 200) | close `4429` |
| `RELAY_MAX_NODE_RATE` | `2000` messages/s per node socket | close `4429` |
| `RELAY_MAX_CLIENTS_PER_SESSION` | `32` per (machine, session) | the attach is refused, saying so |
| `RELAY_MAX_SESSIONS_PER_NODE` | `64` sessions open on one node | the attach is refused, saying so |
| `RELAY_MAX_CONNECTIONS_PER_IP` | `64` open sockets per address | `429` before the upgrade |
| `RELAY_MAX_CONNECTS_PER_MINUTE` | `120` new sockets a minute per address (bursts of the same), refused ones included | `429` with `Retry-After`, before the upgrade |
| `RELAY_HELLO_TIMEOUT_SECS` | `10`: a client's `Hello`, a node's answer to the challenge | close `4408` |
| `RELAY_IDLE_TIMEOUT_SECS` | `90`: nothing heard, not even a pong (the relay pings every 25 s) | close `4408` |
| `RELAY_REVERIFY_SECS` | `300`: how often each open socket's token is checked with the cloud again (`0` off; a relay ticket is not re-checked) | close `4401`, reason `token_revoked: …`, when the cloud refuses it, or it now names another account or machine; an unreachable cloud closes nothing |
| `RELAY_TRUST_FORWARDED` | off | — set to `1` behind a proxy that writes `X-Forwarded-For` (both compose files do): addresses are then the last hop, not the proxy |

Token checks are cached for 60 s, refusals included (a junk token costs the cloud one call a minute),
never past the token's own `expires_at`; the cache holds 10 000 answers, least recently used evicted
first. A relay ticket that opened a socket is refused from then on. Addresses are counted by
themselves for IPv4 and by their `/64` for IPv6; new-socket buckets are held for at most 50 000
addresses, least recently used evicted first.

**Revocation.** The cloud calls `POST /revoke` (bearer `RELAY_TOKEN`) with any of
`{"token_hash": "<SHA-256 hex of the token>", "machine_id": "…", "account_id": "…"}`; the relay closes
every matching open socket now with `4401 token_revoked` (a machine: its node and the clients
attached to it), drops their cached answers, and answers `{"closed": n}`. `400` without a field,
`401` without the relay token. Between calls, the re-check above catches what was missed.
`/hint` and `/revoke` compare `RELAY_TOKEN` in constant time.

### Capacity

Measured 2026-10-13 with the load tool against the real `orrery-relay` (release build, default
limits, plain `ws://` on loopback; i7-12700H, Windows 11). Fake nodes speak the node protocol (key
challenge, multiplexed channels) and stream AG-UI frames (`TEXT_MESSAGE_START`, 50 × `CONTENT` of
64 bytes, `END` per turn); clients attach through `/client/<machine>/<session>` from many loopback
addresses so the per-address limits hold as they would for real people.

```bash
cargo build --release -p orrery-relay --bin orrery-relay --example load
target/release/examples/load --nodes 20 --clients 500 --turns 10 --and-limits   # spawns the relay next to it
target/release/examples/load --limits                                           # only the limit checks (~2.5 min)
target/release/examples/load --relay ws://<host:port> --relay-pid <pid> --cloud-listen 0.0.0.0:8799
#   a relay you started: CLOUD_URL=http://<this host>:8799 RELAY_TOKEN=load-relay-token
```

| Run | Attach p50 / p95 / p99 | First frame p50 / p95 | Frames/s | Relay memory |
|---|---|---|---|---|
| 20 nodes × 500 clients × 10 turns (5 sessions a node) | 10 / 18 / 20 ms | 688 / 701 ms | 41 400 (nodes paced at 1 800/s each) | 8.6 MiB idle → 25.7 MiB attached, 28 MiB peak |
| At the limits: 4 nodes × 64 sessions × 32 clients = 8 192 clients | 26 / 54 / 1 029 ms | 10.6 / 20.9 s | 8 100 (4 nodes × 1 950/s) | 151.5 MiB (≈ 17.5 KiB a client) |
| Ceiling: 20 × 500 × 10, `--max-node-rate=0`, nodes unpaced | 35 / 44 / 54 ms | 91 / 153 ms | 233 000 | 22 MiB |
| One node socket, 25 clients, unpaced | 29 / 35 / 40 ms | 140 / 156 ms | 84 000 | 12.5 MiB |

What this says:

- **The relay is not the bottleneck; a node's message rate is.** A node socket may send 2 000
  messages a second (`RELAY_MAX_NODE_RATE`), and the node sends one message per frame *per attached
  client*. 25 clients each streaming a 52-frame turn at once is 1 300 messages, so the last of them
  sees its first frame ~0.7 s later; at 64 sessions × 32 clients a node needs ~11 s to deliver one
  22-frame turn to everyone. With the limit off the same relay moves 233 000 frames/s (84 000
  through one node socket) with no client dropped for backlog. Raise `RELAY_MAX_NODE_RATE` for a
  machine many people watch; the default is sized for one person's devices.
- **Memory is ~17.5 KiB per attached client** plus ~0.2 MiB per node over an 8.6 MiB base: 8 192
  clients fit in 152 MiB.
- **Attach is ~10–35 ms** including the token check (cached 60 s). A burst of 8 192 attaches
  (200 at a time) gives a 1 s p99: TCP connection retries on the loopback listener, not the relay's
  work (p95 54 ms).
- **Every limit trips as documented** (`--limits`, defaults): message size `1009`, client rate and
  node rate `4429`, the 33rd client on a session and the 65th session on a node refused naming the
  setting, the 65th socket from one address `429`, the 121st new socket in a minute `429` +
  `Retry-After: 1`, no Hello in 10 s `4408`, a client that stops answering pings closed `4408` at
  90–115 s (the idle check runs at each 25 s ping).

## Deploy (Docker)

You need a Linux host with Docker Compose v2 and **only port 443/tcp open** inbound. The relay
dials nothing but `CLOUD_URL`; nodes and clients dial it.

1. **DNS.** An `A` (and `AAAA` if you have IPv6) record `relay.example.com` → the host.
2. **Token.** On the cloud side, `RELAY_TOKEN` already exists (`cloud/.env`). Copy it; never make a
   second one.
3. **Settings.** In this directory: `cp .env.example .env`, fill in `RELAY_DOMAIN`, `ACME_EMAIL`, `CLOUD_URL`,
   `RELAY_TOKEN`, and pin `ORRERY_RELAY_TAG`.
4. **Start.** `docker compose up -d`. Caddy obtains the certificate on start over TLS-ALPN-01
   (port 443 only; port 80 stays closed).
5. **Point the cloud at it.** In `cloud/.env` set `CLOUD_RELAY_URL=wss://relay.example.com` (what
   nodes and instances dial) and `CLOUD_RELAY_HTTP_URL=https://relay.example.com` (where the cloud
   sends `/hint`), then restart the cloud. New joins get the new relay; joined nodes keep the relay
   they joined with until they re-join (`orrery node join https://relay.example.com`).
6. **Check.**
   ```bash
   curl -fsS https://relay.example.com/health   # {"ok":true}
   curl -fsS https://relay.example.com/info     # {"cloud_url":"https://cloud.example.com","version":"…"}
   orrery node join https://relay.example.com   # on a machine: device code, then online in the web app
   ```

Routes, all on 443:

| Path | Who |
|---|---|
| `GET /node` (WebSocket) | a node, with its node token, then a signed challenge |
| `GET /client/<machine>[/<session>]` (WebSocket) | a client (TUI, desktop app), with a client token |
| `POST /hint` | the control plane, with `RELAY_TOKEN` |
| `GET /health`, `GET /info` | anyone |

`/hint` must stay reachable from the cloud (it is token-guarded). To also restrict it to the cloud's
address, add to the site block in `Caddyfile`:

```caddy
@hint_outside {
	path /hint
	not remote_ip 203.0.113.10/32
}
respond @hint_outside 404
```

## Deploy (systemd, no Docker)

As root:

```bash
curl -fsSL https://getorrery.dev/install.sh | sh   # the orrery binary only
orrery install relay --yes                          # the relay extension, in ~/.orrery/extensions/relay
install -m 0755 ~/.orrery/extensions/relay/orrery-relay /usr/local/bin/orrery-relay
install -m 0644 orrery-relay.service /etc/systemd/system/
install -d -m 0750 /etc/orrery
printf 'CLOUD_URL=%s\nRELAY_TOKEN=%s\nRELAY_LISTEN=127.0.0.1:8790\n' https://cloud.example.com '<token>' \
  | install -m 0600 /dev/stdin /etc/orrery/relay.env
systemctl daemon-reload && systemctl enable --now orrery-relay
```

The installer downloads the `orrery` binary only; `ORRERY_WITH_RELAY=1` runs the same `orrery install relay`. The relay is a hidden extension (`relay-<v>-<target>-rust.zip` on the harness release), installed at the running Orrery's version (`orrery ext show relay` prints its folder). The service runs a copy in `/usr/local/bin`: its unit sets `ProtectHome=yes`, so it cannot read a program in a home folder.

Limits: it needs the network and a zip for this target; the copy does not follow an upgrade, so copy it again (see Upgrade).

Put a TLS proxy on 443 in front of `127.0.0.1:8790` (the `Caddyfile` here works with
`reverse_proxy 127.0.0.1:8790`; add `RELAY_TRUST_FORWARDED=1` to `relay.env`), or use built-in TLS: uncomment the five lines in the unit, set
`RELAY_LISTEN=0.0.0.0:443`, and renew the certificate with your ACME client (then
`systemctl restart orrery-relay`). Built-in TLS is not yet exercised by a test.

## Logs

```bash
docker compose logs -f relay          # the relay (stderr, one line per event)
docker compose logs -f caddy          # access log; query `token`, Authorization and cookies removed
journalctl -u orrery-relay -f         # systemd install
```

The relay logs connections, presence changes and refusals; never tokens, message bodies or
session content. Compose rotates container logs at 20 MB × 5.

## Upgrade

```bash
# compose: pin the new version, then
sed -i 's/^ORRERY_RELAY_TAG=.*/ORRERY_RELAY_TAG=0.3.0/' .env
docker compose pull relay && docker compose up -d relay
# systemd:
curl -fsSL https://getorrery.dev/install.sh | ORRERY_VERSION=0.3.0 sh   # a relay installs at the running orrery's version
orrery install relay --force --yes
install -m 0755 ~/.orrery/extensions/relay/orrery-relay /usr/local/bin/orrery-relay
systemctl restart orrery-relay
```

A restart drops every socket: nodes reconnect with backoff (seconds), clients re-attach with
`since` and replay what they missed. Nothing is stored, so there is nothing to migrate or back up.
Roll back by pinning the previous tag.

## Rotate RELAY_TOKEN

The cloud and every relay must agree. Order: generate, set on the relay(s), set on the cloud,
restart both within a minute (a relay with the wrong token cannot verify clients or report presence
in the gap; nodes stay connected). Full procedure: [`docs/operations.md`](../../../docs/operations.md).

## Troubleshooting

| Symptom | Look at |
|---|---|
| `orrery node join` says the relay does not answer | DNS, port 443, `curl https://<domain>/info` |
| Every client refused | `RELAY_TOKEN` differs from the cloud's; `CLOUD_URL` unreachable from the relay (`docker compose exec relay` has no shell: check from the host with `curl $CLOUD_URL/readyz`) |
| Machines show offline after a relay restart | they reconnect with backoff; `orrery node status` on the machine, its `~/.orrery/node/node.log` |
| Certificate not issued | port 443 reachable from the internet, `RELAY_DOMAIN` resolves to this host, `docker compose logs caddy` |
