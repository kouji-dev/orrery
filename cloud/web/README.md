# Orrery Cloud — web app

Angular + kouji-ui, talking to `cloud/server` over `/api/v1` and to the relay over WebSocket
(platform decision 0002, plans [03](../../docs/plans/03-cloud.md) and [06](../../docs/plans/06-phone.md)).

## Against the real stack

```bash
pnpm -C cloud/web dev:stack
```

builds `orrery-cloud` and `orrery-relay` (`cargo build -p …`, into the shared target), runs private
copies of them from `cloud/web/.dev/bin/` (so the target stays free for other builds), and starts the
dev server with the proxy:

| What | Where | Settings |
|---|---|---|
| `orrery-cloud` | `http://127.0.0.1:8787` | `CLOUD_DEV=1`, database `cloud/web/.dev/orrery-cloud.db`, `CLOUD_BASE_URL=http://localhost:4310` (links, redirects and pairing URLs land on the web app), `RELAY_TOKEN=dev-relay-token`, `CLOUD_RELAY_URL=ws://127.0.0.1:8790` |
| `orrery-relay` | `http://127.0.0.1:8790` | `--cloud http://127.0.0.1:8787 --relay-token dev-relay-token` |
| web app | `http://localhost:4310` | `proxy.conf.mjs`: `/api` → cloud, `/relay/attach/<m>/<s>` → relay `/client/<m>/<s>` (the chat's WebSocket, as Caddy does in production) |

Ports: `CLOUD_WEB_PORT`, `CLOUD_PORT`, `RELAY_PORT`. Ctrl C stops all three. Use `localhost`, not
`127.0.0.1`, in the browser: the cookies are set for the host the server's links name.

1. **Sign in.** Open `http://localhost:4310`, type an email, *Email me a sign-in link*. The dev mailer
   prints the mail to the server log; dev:stack repeats the link as `SIGN IN → http://localhost:4310/api/v1/auth/magic/verify?token=…`.
   Open it: the cookie is set and you land on Machines. (GitHub: set `GITHUB_CLIENT_ID`/`_SECRET`
   with the callback `http://localhost:4310/api/v1/auth/github/callback`; without them the button says
   GitHub is off.)
2. **Pair a machine.** On it: `orrery node join http://127.0.0.1:8790 --cloud http://127.0.0.1:8787`.
   It prints a code and `http://localhost:4310/pair?code=ABCD-EFGH`; open that link (or type the code
   under *Add a machine*) and Approve. Then `orrery node run` (or `node up`). The machine turns online.
3. **Start a session.** *New session*: a repository (a git URL, or a path on that machine), Run on,
   the agent, the first message. You land in the session; the chat attaches through the relay
   (a "starting" line shows until the node has it), and you can answer consent and send messages.

Fixture provider only, no paid API: run the node with
`orrery --provider fixture:harness/clients/conformance/streams/text-turn.jsonl node run`.

## How the web app reaches the stack

- **Cookies and CSRF.** The session is the `orrery_session` cookie (HttpOnly). Every `POST`/`PUT`/
  `PATCH`/`DELETE` sends `X-CSRF-Token` = the `orrery_csrf` cookie; a `403 csrf` makes the client ask
  `GET /csrf` once and retry (`src/app/api/cloud-api.ts`).
- **Config is saved in batches** (`PUT /config` `{keys, delete}`): one request, all keys or none.
- **The chat's token.** A browser cannot read its session cookie nor set a header on a WebSocket, so
  the chat presents a relay ticket in its `Hello`: `POST /relay/ticket {machine_id, session_id}`, one per
  attach, good for one session for 60 seconds and held in memory only (`src/app/state/relay-token.ts`). An
  account-wide token an older version left in `localStorage` is revoked and removed at start.
- **Attach.** `attach_url` from `/sessions` (else `/me` → `relay.attach_base`) on this origin, through
  `@getorrery/client`'s `WebSocketTransport`, with the node's `HelloAck` checked: an ack for another
  session (a node holding one session answers unknown ids with it) or a `refused` ack is retried
  while the session starts (up to 90 s). A drop is retried for 90 s from the drop, whatever the close
  code, and at once when the network or the page comes back; then the page says why and shows
  **Reconnect**. A refusal waits for that button at once. The transcript stays, and the stream resumes from
  the last frame seen. A message or an answer sent between two attaches goes with the next one.
- **Sign-in on an iPhone.** The mail holds a link and a code. The installed app does not share cookies
  with Safari, where the link opens, so the code is typed in the app: `POST /auth/magic/code {code}`.
- **Push.** Settings → Notifications → *Turn on*: `GET /push/vapid`, `PushManager.subscribe`,
  `POST /push/subscriptions`. A push (`{kind, machine_id, session_id}`) shows a notification that opens
  `/sessions/<m>/<s>?review=1`, which puts the waiting consent in the bottom sheet. The dev server
  registers the worker as `/sw.js?dev=1` (push only, no cache). At each start the app sends its
  subscription again, and makes a new one when the server's VAPID key changed; signing out removes it.

## Tests

```bash
pnpm -C cloud/web run gate                                           # before a release, and what CI runs
pnpm -C cloud/web typecheck
pnpm -C cloud/web exec vitest run test/<file>.spec.ts
pnpm -C cloud/web exec playwright test e2e/<file>.spec.ts            # mocked API (e2e/mock-api.ts)
ORRERY_REAL_STACK=1 pnpm -C cloud/web exec playwright test e2e/real-stack.spec.ts
```

`e2e/real-stack.spec.ts` starts the real server, relay and dev server (ports 4321/8797/8799,
`REAL_WEB_PORT`/`REAL_CLOUD_PORT`/`REAL_RELAY_PORT`) on a fresh database and a node of its own
(a copy of the `orrery` binary, its own home, the fixture provider): sign in by magic link → GitHub
says it is off → a permission key written as the web app writes keys → `orrery node join` approved at
`/pair?code=` → machine online → New session → the first turn in the chat (late-join snapshot) → a
message from the web → its `git.commit` asks → Deny from the web → the node settles it and the turn
goes on. `REAL_STACK_SKIP_BUILD=1` uses the binaries already built, `REAL_STACK_LOG=1` prints every
process's log, `REAL_STACK_KEEP=1` keeps the temp directory.

`gate` stops at the first failure: types, every unit spec, the production build, then the `offline`, `chart`,
`phone`, `push`, `sign-in` and `pair` specs. `offline` and `chart` use the built app; run alone, each builds it
first (`OFFLINE_E2E_NO_BUILD=1` reuses `dist/`). Limits: no real server, relay or phone.

The build leaves kouji-ui's rich-text editor out (`lexical` and `@lexical/*` are `externalDependencies` in
`angular.json`): the app has none, and adding one means installing those packages first.

`e2e/push.spec.ts` runs on the full Chromium (`channel: "chromium"`; the headless shell reports
notifications as denied) and delivers a push to the worker over CDP.

## Verified (2026-10-13, Windows, real binaries)

- dev:stack starts the three; magic link from the log signs in through the proxy (`orrery_session` +
  `orrery_csrf` set on `localhost:4310`); a cookie write without `X-CSRF-Token` is `403 csrf`, with it
  `200`.
- real-stack e2e: passes (≈35 s with built binaries).
- Push in Chrome device emulation: the subscription reaches `PushManager.subscribe` with the server's
  key; Playwright's Chromium has no push service, so it is refused there with the reason shown; the
  worker's push → notification → `?review=1` → consent sheet is verified. Not yet on a phone.
