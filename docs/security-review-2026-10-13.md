# Security review — second reader, 2026-10-13

Review of [`security.md`](security.md) against the code it cites. Read-only: nothing built or run.
Short paths: `server/` = `cloud/server/src/`, `relay/` = `harness/core/crates/orrery-relay/src/`,
`transport/` = `harness/core/crates/orrery-transport/src/`, `runner/` = `harness/core/crates/orrery-runner/src/`,
`cli/` = `harness/core/crates/orrery-cli/src/cmd/`, `web/` = `cloud/web/src/app/`.

## Findings

| id | sev | where | what is wrong | impact | fix |
|---|---|---|---|---|---|
| H1 | High | `transport/listener/ws.rs:134-150`, `transport/listener/http.rs:277-290`, `transport/auth.rs:72-87`, `cli/node.rs:642` | The node listener admits any loopback peer without a token and checks neither `Origin` (WS) nor `Host` (HTTP). | Browser-originated requests on the user's machine are treated as the local user, so the local-trust boundary in §2.9 is wider than documented. | Reject WS upgrades whose `Origin` is present and not allow-listed; reject HTTP whose `Host` is not a loopback literal or the bound address; better, require the `node.json` token on loopback too. |
| H2 | High | `cli/node_sessions.rs:656-667`, `:1890`, `:1912-1921` | The whole user-layer `config.toml` (all delivered provider keys and tokens, decrypted) is mounted into every session container and copied into the container user's home. | Any code running in a session can read every secret of the account; §1 and §2.6 ("secrets go only to node tokens") omit this holder. On a root node the 0600 copy is unreadable by uid 1000 and the `cp` fails silently instead. | Keep keys out of containers (node-side provider proxy, or a short-lived provider-scoped credential); at minimum copy only the active provider's entry; document the holder in §1/§2.6. |
| M1 | Med | `relay/server.rs:437-443` (`disconnect`, no caller); verify only at `:803`, `:1240` | Open relay sockets are never re-verified and nothing closes them on revoke, machine removal or account closure. | §2.2's "revocation takes effect within a minute" holds only for new sockets; a revoked token or removed machine keeps an existing socket. | Re-verify each socket's token every `VERIFY_TTL` and close on refusal, and/or add a `RELAY_TOKEN`-guarded `/kick` the cloud calls from `revoke_token`, `forget_machine` and `close`. |
| M2 | Med | `web/state/session-streams.ts:57-118`, `web/pages/settings.page.ts:489-499` | The web app mints an account-wide client token, keeps it in `localStorage`, and sign-out neither revokes nor removes it. | The token outlives sign-out with full `/api` reach (`server/auth.rs:301`) for 30 days sliding. | Use `POST /relay/ticket` (`server/routes/relay.rs:127-174`) per attach and delete `RelayToken`; until then revoke + remove it in `signOut()`. |
| M3 | Med | `server/routes/account.rs:265-293`, `:25-31`, `:44-57`, `:93-101` | Magic-link verify and the GitHub OAuth `state` are not bound to the browser that started sign-in. | A browser can end up signed into an account other than its user's (login CSRF), and secrets or pairings entered there go to that account. | Set an HttpOnly pre-auth cookie at start bound to `state`/magic token and require it at callback/verify; or make verify an interstitial that POSTs after showing the account. |
| M4 | Med | `server/routes/push.rs:145`, `server/webpush.rs:182-193`, `server/main.rs:111-115` | Push endpoints are accepted on an `https://` prefix only, and the client follows redirects. | The control plane can be made to send requests to arbitrary or internal hosts (SSRF), with a coarse status oracle in the `/node/notify` answer. | Allow-list push service hosts (FCM, Mozilla, Apple, WNS); build the push client with `redirect::Policy::none()`; refuse private/link-local resolutions. |
| M5 | Med | `server/routes/account.rs:580`, `:603`, `:663-678`; `server/routes/instances.rs:317`, `:595-617` | Account closure snapshots holdings outside a lock; an instance created concurrently is not torn down, and `provision` treats a vanished row as "not destroyed" (`unwrap_or(None)` at `:612`). | A server and a billing item can survive account closure. | Set an `accounts.closing` flag in a transaction first and check it inside `create`'s transaction; in `provision`, treat a missing row as destroyed and delete the server. |
| M6 | Med | `runner/watch.rs:422-426`, `:480` | The host-side watcher (node user, root on instances) follows symlinks and reads any file type the session creates in `/work`, unbounded. | A session can make the node block or exhaust memory, and learn size/line-count metadata of host files. | Use `symlink_metadata`, skip non-regular files, open with `O_NOFOLLOW`, cap the read size. |
| M7 | Med | `server/web.rs:413-431`, `:880-883`; `relay/server.rs:490-503`, `:516-520` | Per-address limits key on the full IPv6 address, and bucket maps prune only idle entries. | Per-address limits (sign-in, pairing, node auth, relay sockets and connects) do not bound a client with an IPv6 prefix, and the maps can grow under rotation. | Key IPv6 by /64 (or /56) in both limiters; cap map size with LRU eviction. |
| L1 | Low | `server/web.rs:520-521` vs `server/auth.rs:221-227`, `:244-254` | CSRF is skipped when any `Authorization` header is present, while auth falls back to the cookie for non-`Bearer` schemes. | Defense-in-depth gap; not reachable cross-origin today because preflight is refused (`web.rs:474-479`). | Skip CSRF only when a `Bearer` token was parsed, or have `resolve()` refuse the cookie whenever `Authorization` is present. |
| L2 | Low | `server/routes/machines.rs:630`, `:646`; `server/crypto.rs:28-37` | The pre-nonce sign-in's replay record hashes the signature string, while decoding accepts two base64 alphabets. | One legacy signature can be accepted twice within the window. | Hash the decoded signature bytes; remove the pre-nonce form as planned. |
| L3 | Low | `cli/node_sessions.rs:225`, `:229-232`, `:257`, `:269-279`; `server/routes/commands.rs:100-112` | `repo` and `branch` from the cloud reach `git clone` / `git worktree add` without `--` and with leading `-` allowed. | Values can be parsed as git options; no command execution found, but it is fragile. | Insert `--` before positionals; reject `repo`/`branch` starting with `-` in `start_session` and on the node. |
| L4 | Low | `server/routes/relay.rs:115`, `:151-159`; `relay/server.rs:457-485` | Relay tickets are reusable and the 60 s verify cache can extend them past their TTL. | A ticket opens sockets for up to about twice its stated lifetime. | Cache a ticket no longer than its remaining TTL (return `expires_at` from `/relay/verify`), or make tickets single-use. |
| L5 | Low | `ade/src-tauri/src/cloud/mod.rs:438-450` (vs. claim at `:39`) | `cloud_relay_ticket` returns the long-lived client token to the webview. | Any webview script injection can read the account-wide token. | Mint a `/relay/ticket` in Rust and return only that. |
| L6 | Low | `runner/runner.rs:632`, `:1381-1384` | The Docker-socket mount guard matches by file name only. | A mount of a parent directory (`/run`, `/var/run`) would pass. | Canonicalize the source and refuse any mount whose tree contains the daemon socket; refuse `/run`, `/var/run` outright. |
| L7 | Low | `landing/install.sh:66`, `:68`, `:164-171` | curl allows `http`, wget has no HTTPS-only flag, and the archive URL is not required to be https. | Transport downgrade is possible for non-default manifests (the checksum still protects the default path). | `curl --proto '=https' --proto-redir '=https'`, `wget --https-only`, refuse non-https `url` and `ORRERY_MANIFEST_URL`. |
| L8 | Low | `cloud/image/Dockerfile:40` | `mise` is downloaded without a checksum. | Supply-chain integrity of the universal image rests on TLS only. | Pin and verify the release sha256 (or mise's signature). |
| L9 | Low | `cli/node_sessions.rs:854-858`, `:961-964`; `cli/node_limits.rs:212-226` | The root node runs host `git status` in a workspace chowned to uid 1000. | Git's ownership check makes `unpushed()` return `None`, so the sweep may remove unpushed work; with `safe.directory=*` on the host, repo config would be honoured as root. | Run these git calls as uid 1000, or use gix read-only; pass `-c core.fsmonitor= -c core.hooksPath=/dev/null`. |
| I1 | Info | `server/routes/pair.rs:64`, `:108`, `:129-156` | The approval page shows only the device's self-chosen name and kind. | Approvers cannot tell where a pairing request came from. | Show the starting IP/location and time on the approval page. |
| I2 | Info | `server/routes/account.rs:265-283` | Magic links are consumed by a GET. | Mail scanners that prefetch links can spend them. | Interstitial page with a POST (also fixes M3). |
| I3 | Info | `server/crypto.rs:52-55`, `server/auth.rs:355` | `ct_eq` returns early on length mismatch. | Leaks only the secret's length. | Compare SHA-256 digests, as the relay does (`relay/server.rs:262-268`). |
| I4 | Info | `relay/server.rs:478-482` | The verify cache is cleared entirely when it fills. | Forces a burst of re-verification for every client. | Evict oldest entries instead of `clear()`. |
| I5 | Info | `server/provider.rs:517-523` | `docker-user.sh` has no IPv6 FORWARD rules. | Fine while Docker IPv6 is off; silently open if enabled. | Mirror `ORRERY-FWD` for ip6tables, or assert Docker IPv6 is off. |
| I6 | Info | `ade/src-tauri/src/harness/mod.rs:545-575` | `harness_file_diff` refuses `..`/absolute paths but follows symlinks. | Same-user, local only. | Refuse symlinked paths in `file_diff`. |
| I7 | Info | `server/web.rs:135-141` | `/metrics` trusts a loopback peer without forwarding headers. | A same-host proxy that adds no `X-Forwarded-For` would expose metrics. | Require `CLOUD_METRICS_TOKEN` whenever `CLOUD_TRUST_PROXY` is set. |
| I8 | Info | `server/routes/pair.rs:78`, `server/routes/instances.rs:687` | `os` / `node_version` are unbounded strings (body-capped only). | Junk in machine rows. | Reuse `short()` (`machines.rs:192`) with 64-char caps. |

## Mitigations confirmed

- Tokens are 256-bit with only SHA-256 stored — `server/crypto.rs:39-49`, `server/auth.rs:96-101`.
- Scope gates: node tokens refused at person routes, relay tickets refused at the API, cookie must hold a web session — `server/auth.rs:269-273`, `:298-305`, `:314-319`, `:328-336` (security.md cites `:195,209,227`; drifted).
- Relay node admission needs node scope, a paired key and a fresh Ed25519 challenge — `relay/server.rs:818-829`, `:855-862`.
- Relay client admission: client/web scope, tickets bound to machine/session, account match, Hello token stripped — `relay/cloud.rs:89-109`, `relay/server.rs:1266-1285`.
- `/hint` compares `RELAY_TOKEN` via digests — `relay/server.rs:262-268`, `:1399-1402`; Caddy 404s it — `cloud/Caddyfile:17-19`.
- Node sign-in nonce is single-use, skew-checked, `verify_strict` — `server/routes/machines.rs:582-592`, `:620`, `:637-643`.
- One live node token per machine — `server/auth.rs:110-140`.
- Magic links are hashed, single-use in a transaction, enumeration-safe per-email limit — `server/routes/account.rs:215-241`, `:275-284`.
- OAuth `state` is single-use with TTL — `server/routes/account.rs:93-101` (not browser-bound, M3).
- Pairing device codes are hashed, consumed once, `slow_down`; approval needs `WebUser` — `server/routes/pair.rs:192-206`, `:248-266`.
- Every person route filters by `account_id` (no IDOR found): `instances.rs:154,191,291,712`, `machines.rs:123,273`, `config.rs:227,315,436,590`, `commands.rs:61`, `observe.rs:128`, `ssh.rs:118,222,257`, `push.rs:208`, `account.rs:455,473`, `relay.rs:142-149`.
- Node routes are scoped by the token's machine id — `server/routes/commands.rs:454`, `server/routes/machines.rs:446-495`.
- CSRF HMAC under a master-derived key, compared in constant time; CORS exact-match allow-list — `server/web.rs:379-387`, `:462-465`, `:521-537`.
- Request bodies are capped before handlers — `server/web.rs:650-711`.
- `X-Forwarded-For` last hop only when trusted; cloud and relay ports are internal (`expose`) behind Caddy — `server/web.rs:413-431`, `relay/server.rs:490-503`, `cloud/docker-compose.yml:33,54`, `cloud/deploy/relay/compose.yml:26`.
- Stripe webhook: HMAC, timestamp tolerance, constant time, idempotent event ids — `server/stripe.rs:233-262`, `server/routes/billing.rs:216-246`.
- Cloud-init embeds no unvalidated user input; SSH keys are parsed and comments restricted — `server/routes/ssh.rs:41-85`, `server/provider.rs:567-636`.
- Join token in a root 0600 file, hashed, cleared on join — `server/provider.rs:592-599`, `server/routes/instances.rs:671-692`.
- Session bridges: metadata range and inter-bridge forwarding dropped, host INPUT from `orr+` dropped — `server/provider.rs:507-516`.
- Session containers: uid 1000, `CapDrop ALL`, `no-new-privileges`, not privileged, tmpfs `/tmp`, ports on 127.0.0.1 — `runner/runner.rs:655`, `:681`, `:1323-1335`.
- Relay deployment: read-only root, `cap_drop: [ALL]`, `no-new-privileges` — `cloud/deploy/relay/compose.yml:27-29`.
- Install scripts verify sha256 before unpacking and refuse a mismatched pin — `landing/install.sh:162`, `:173-174`; `landing/install.ps1:60`.
- Logs carry route templates only; Caddy drops the token query, `Cookie` and `Authorization` — `server/web.rs:228-239`, `cloud/Caddyfile:41-49`.
- Node key file is `create_new` 0600 — `transport/auth.rs:242-259`.
- Push payload carries ids only, and only the endpoint host is logged — `server/routes/push.rs:274-285`.
- Account closure needs a web session, CSRF and the typed email — `server/routes/account.rs:574-602`.
- Vault values are AES-GCM under a per-account DEK with account/layer/key as AAD — `server/routes/config.rs:499-502`, `:677`.

## Verdict

The control plane's own boundaries hold: token scopes, account filtering on every query, CSRF, webhook
signatures and the cloud-init template are sound, and the cited mitigations mostly match the code
(line numbers have drifted in places). The release blockers are elsewhere: the local node listener's
loopback trust without Origin/Host checks (H1) and the delivery of every account secret into session
containers (H2) contradict what `security.md` §2.6 and §2.9 promise and should be fixed before
launch. M1–M7 should land in the same window or be recorded in §3 as accepted, with
`security.md` corrected: §2.2's "revocation within a minute on a relay" and §2.6's "secrets go only to
node tokens" are not true of the code today. Lows and Infos can follow the release.

Counts: High 2 · Medium 7 · Low 9 · Info 8.
