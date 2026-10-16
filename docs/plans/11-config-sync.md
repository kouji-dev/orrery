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

- [ ] Node: record each delivered key's value (hash); a local change to a delivered key, or a new
      local key, is a pending local change reported to Cloud (names + masked values), never
      overwritten by the next fetch until answered.
- [ ] Join: `orrery node join` sends the machine's user layer summary; Cloud compares and shows
      import / conflict rows; the answer writes Cloud's config (keys sealed) and is delivered.
- [ ] Cloud: per-machine pending changes with **Sync to Cloud** / **Use Cloud's**; the machine page
      and the agent defaults show them. *Web done* (`cloud/web/src/app/ui/local-changes.component.ts`:
      machine page, Agent defaults / Providers banner, Add a machine after pairing; join import /
      conflict rows with per-key pick, all from machine / Cloud, untick to leave pending, "this
      machine only" = `scope: "machine"`); waits on the server routes.
- [ ] Flows on a joined machine save to Cloud (`/providers` and the setup flows), through a generic
      seam in the core; standalone `orrery` unchanged (TUI ConPTY + `run -p` checks).
- [x] Providers: the first saved provider becomes `providers.default`; "not set" shown when unset.
      (Cloud web writes it with the first provider saved; removing that provider removes the default.)
- [x] No provider: Cloud New session, chat empty state, ADE say so with the way into the setup.
      (New session reads `machine.provider` when the server sends it, else the layers.)
- [ ] Extensions: per-extension settings from the extension's declared options, saved in Cloud,
      applied on the node without a restart; the page's copy matches what happens.
      Copy done: defaults reach the next new session, an extension needs its node restarted
      (harness 0052). TODO: the heartbeat's extension report carries no declared options yet
      (`ExtensionReport` = id, version, enabled, kind), so the page has no per-extension settings
      to draw; add them when the node reports them.
- [ ] Tests: unit per part; Cloud web e2e for join import, conflict, pending change, no-provider;
      node tests for hash record and pending changes; TUI + `run -p` unchanged when not joined.
- [ ] Live: VECTORGP66 (already set up) rejoined → import offered → synced; a hand edit asked about.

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

## Depends on

Plans 03 (Cloud), 01 (node), 10 (the live stack).

## Done when

Every box above, with the fixture provider, in both modes, and the live run passes.
