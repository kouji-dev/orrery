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
      and the agent defaults show them.
- [ ] Flows on a joined machine save to Cloud (`/providers` and the setup flows), through a generic
      seam in the core; standalone `orrery` unchanged (TUI ConPTY + `run -p` checks).
- [ ] Providers: the first saved provider becomes `providers.default`; "not set" shown when unset.
- [ ] No provider: Cloud New session, chat empty state, ADE say so with the way into the setup.
- [ ] Extensions: per-extension settings from the extension's declared options, saved in Cloud,
      applied on the node without a restart; the page's copy matches what happens.
- [ ] Tests: unit per part; Cloud web e2e for join import, conflict, pending change, no-provider;
      node tests for hash record and pending changes; TUI + `run -p` unchanged when not joined.
- [ ] Live: VECTORGP66 (already set up) rejoined → import offered → synced; a hand edit asked about.

## Depends on

Plans 03 (Cloud), 01 (node), 10 (the live stack).

## Done when

Every box above, with the fixture provider, in both modes, and the live run passes.
