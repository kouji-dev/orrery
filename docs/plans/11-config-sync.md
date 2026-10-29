# 11 · Configuration syncs with Orrery Cloud both ways

Decision [0012](../decisions/0012-config-syncs-both-ways.md), settled with the owner on 2026-10-16.

## Target

One configuration per account, in Cloud, the same on every joined machine; a machine set up before
joining is offered for import; a conflict is asked per key; a flow on a joined machine saves to
Cloud; a hand edit is asked about; a person with no provider is told what to do; an installed
extension is configured from Cloud and takes effect without a restart.

## Today

- Delivery Cloud → node: `harness/core/crates/orrery-config/src/cloud.rs` (key names recorded in
  `cloud-keys.json`; a key typed locally is kept, decision 0007 §4); fetch at start, every 5 min, on a
  relay hint, on a hand edit (2 s look, harness 0054).
- Overrides reported by name on the heartbeat (harness 0054); shown in Cloud web.
- Saving a provider writes `apiKey`/`model` only (`cloud/web/src/app/pages/extensions.page.ts`);
  `providers.default` stays unset; the dropdown shows `anthropic` when unset.
- `/providers` writes the machine's user layer (`orrery-cli/src/interactive.rs`); node sessions skip
  onboarding (`cmd/node.rs`).
- Extensions: on/off only; the page says changes reach the next turn, but a restart is needed.

## Work

- [x] Node: record each delivered key's value (hash); a local change to a delivered key, or a new
      local key, is a pending local change reported to Cloud (names + masked values), never
      overwritten by the next fetch until answered. (`orrery_config::cloud::apply_delivery`,
      `cloud-keys.json` version 2, a version-1 record migrated; `local_changes` on the heartbeat;
      `answers` acted on: `use_cloud` in the merge, `upload` posted; harness decision 0055.)
- [x] Join: `orrery node join` sends the machine's user layer summary; Cloud compares and shows
      import / conflict rows; the answer writes Cloud's config (keys sealed) and is delivered.
      (Node: the join's fetch finds every key Cloud does not hold the same; the node's first
      heartbeat carries them; `node join` says how many it offers.)
- [x] Cloud: per-machine pending changes with **Sync to Cloud** / **Use Cloud's**; the machine page
      and the agent defaults show them. *Web done* (`cloud/web/src/app/ui/local-changes.component.ts`:
      machine page, Agent defaults / Providers banner, Add a machine after pairing; join import /
      conflict rows with per-key pick, all from machine / Cloud, untick to leave pending, "this
      machine only" = `scope: "machine"`); server routes landed (below). A key with a pending change
      no longer also shows the older "overrides … locally" note.
  - [x] Control plane: `local_changes` stored per machine, `GET …/changes`, `POST …/changes/resolve`,
        answers on `GET /node/config`, `POST /node/config/upload` (sealed, audited, hinted), `flow`
        answered on its own, `provider` on the machine; tests in `cloud/server/tests/production.rs`.
- [x] Flows on a joined machine save to Cloud (`/providers` and the setup flows), through a generic
      seam in the core; standalone `orrery` unchanged (TUI ConPTY + `run -p` checks).
      (`UserConfig::tagged("flow")` notes the write in `config-writes.json` only where a joined node
      created it; reported `origin: "flow"`; ConPTY `bare_orrery.py` 0 failures, `run -p` and
      `--json` unchanged, no journal on a machine that never joined; `/providers` runs in a node
      session, `tests/node_sessions.rs`.)
- [x] Providers: the first saved provider becomes `providers.default`; "not set" shown when unset.
      (Cloud web writes it with the first provider saved; removing that provider removes the default.
      The control plane does the same on any provider save, so every client and an upload get it.)
- [x] No provider: Cloud New session, chat empty state, ADE say so with the way into the setup.
      (New session reads `machine.provider` when the server sends it, else the layers.)
- [ ] Extensions: per-extension settings from the extension's declared options, saved in Cloud,
      applied on the node without a restart; the page's copy matches what happens.
      Copy done: defaults reach the next new session, an extension needs its node restarted
      (harness 0052). TODO: the heartbeat's extension report carries no declared options yet
      (`ExtensionReport` = id, version, enabled, kind), so the page has no per-extension settings
      to draw; add them when the node reports them. The extension manifest
      (`orrery-ext-api` `ExtensionManifest`) declares no settings/options schema either: that
      needs a harness decision before the node can report options.
- [x] Tests: unit per part; Cloud web e2e for join import, conflict, pending change, no-provider;
      node tests for hash record and pending changes; TUI + `run -p` unchanged when not joined.
      (Node done: orrery-config `cloud` / `journal` unit tests; `tests/cloud.rs`
      `local_changes_are_reported_and_answered_sync_or_use_clouds`. Cloud: `production.rs` (8, incl. a
      bad entry dropped, the heartbeat kept). Web: `e2e/config-sync.spec.ts` 6/6, `overrides.spec.ts`.)
- [x] Live (2026-10-16, dev stack restarted on the new server, dev node rebuilt): VECTORGP66's own
      keys (`providers.ollama.model`, `permissions.ask`, typed there before) showed under "Changed on
      this machine"; **Sync to Cloud** on `providers.ollama.model` → answer, node upload, Cloud's
      account layer has it (74 ms), the machine lists "gemini · ollama (synced)". A hand edit of
      `providers.gemini.model` showed within seconds with machine vs Cloud values; **Use Cloud's**
      put Cloud's back in the file. Found and fixed: the row's text ran under its buttons; the older
      override note doubled the new row; the sessions table's rows overlapped (ids wrapped).

## Wire (one mechanism for join, hand edits and flows)

A **local change** is a user-layer key on a joined machine whose value is not what Cloud delivered:
added here, changed here, or removed here. At join, every local key Cloud does not hold the same is
one, so the join import and a later hand edit are the same thing.

- **Node → Cloud, heartbeat:** `local_changes: [{ key, kind: "added"|"changed"|"removed", shown,
  secret, origin: "hand"|"flow" }]`. `shown` is the value for a plain key, `••••` + last 4 for a
  secret; never the secret. Replaces `overrides` (kept as the names, for older Clouds).
- **Cloud → node, answer:** the person picks per key **Sync to Cloud** or **Use Cloud's**. Cloud
  stores it and hints the node over the relay (`config` hint, no values: invariant 5). On its next
  `GET /node/config` the node gets `answers: { upload: [keys], use_cloud: [keys] }`.
- **Node → Cloud, values:** for `upload`, the node `POST /api/v1/node/config/upload` (node token,
  HTTPS, never the relay) `{ keys: { "<dotted>": <toml value> } }`; Cloud seals secrets, writes the
  account layer (or the machine layer when the person picks "this machine only"), and hints every
  node. For `use_cloud`, the node drops its own value and takes Cloud's.
- **Flows:** a write made by a setup flow on a joined machine carries `origin: "flow"`; Cloud
  answers it **Sync to Cloud** on its own (decision 0012 §3). A hand edit waits for the person.
- **Not joined:** no record, no report, nothing changes.

### Exact shapes (control plane, `cloud/server`; all under `/api/v1`)

- `POST /node/heartbeat` (node) adds `local_changes?: [{ key, kind: "added"|"changed"|"removed",
  shown: string|null, secret: bool, origin?: "hand"|"flow" }]` beside `overrides` (kept). `key` is
  a dotted key under `providers`, `extensions`, `agents`, `permissions` (`notify.*` and other
  sections → 400). `shown`: a string as itself, any other value as TOML text (`true`, `["a"]`);
  null when removed; a secret is `••••` + at most 4 characters, and a key named like a secret
  (`apiKey`, `token`, …) sent with `secret: false` is refused (400, nothing stored). The list
  replaces the machine's set (absent: unchanged); an entry unchanged since the last report keeps its
  answer and origin; a new or different one waits again. Cloud labels the first report after
  pairing `origin: "join"`; `flow` is answered `upload` (scope account) at once and the node hinted.
- `GET /machines/{id}/changes` (person) → `{ machine_id, changes: [{ key, kind, shown, secret,
  origin: "join"|"hand"|"flow", cloud: string|null, seen_at }] }`: the waiting changes only.
  `cloud` is Cloud's value for this machine (its machine layer, else the account's), masked the
  same way; null = Cloud has none (an import), else a conflict.
- `POST /machines/{id}/changes/resolve` (person) `{ upload?: [key], use_cloud?: [key], scope?:
  "account"|"machine" }` (scope default `account`, applies to `upload`; keys left out stay waiting)
  → 200 `{ machine_id, changes: [still waiting] }`; relay hint `config` to that machine. Errors:
  404 `no_such_change`; 400 `empty_answer` | `two_answers` | `bad_scope`.
- `GET /node/config` (node) with `Accept: application/json, application/toml;q=0.5` →
  `application/json` `{ "config": "<toml text>", "answers": { "upload": [dotted], "use_cloud":
  [dotted] }, "secrets": [dotted keys that are Cloud secrets] }`; otherwise TOML text, as before.
  An answer stays listed until the node acts: `upload` until the upload, `use_cloud` until a
  heartbeat no longer reports the key.
- `POST /node/config/upload` (node) `{ "keys": { "<dotted>": <JSON value> | null } }` → 200
  `{ "uploaded": [dotted] }`. Only keys answered `upload` for this machine (else 409
  `not_answered`, nothing written). `null` deletes the key (a `removed` change). Secrets sealed;
  account scope writes the user layer and drops this machine's own machine-layer copy; machine
  scope writes its layer. The answered changes are cleared; hint `config` to every machine
  (account) or this one. One audit row (`GET /config/deliveries` → `uploads: [{ id, machine_id,
  machine_name, uploaded_at, key_count, secret_keys, layers }]`, names only).
- `GET /machines`, `/machines/{id}` add `provider: string|null`: `providers.default` in effect on
  it (its own value while a local change to it waits, else Cloud's machine layer, else account).
- Any save of `providers.<name>.…` (`PUT /config`, `PUT /machines/{id}/config`, an upload) while
  `providers.default` is unset in the user layer (and, for a machine layer, that layer) sets
  `providers.default = "<name>"` in the same layer, unless that batch writes or deletes
  `providers.default` itself.

## Depends on

Plans 03 (Cloud), 01 (node), 10 (the live stack).

## Done when

Every box above, with the fixture provider, in both modes, and the live run passes.
