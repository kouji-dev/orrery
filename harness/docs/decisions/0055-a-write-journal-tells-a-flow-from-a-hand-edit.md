# 0055 · A write journal tells a flow's write from a hand edit; a node reports and answers its local changes

**Status.** accepted
**Date.** 2026-10-16
**Amends.** decision [0054](0054-a-node-says-what-it-overrides.md) §1 (the heartbeat's body; `cloud-keys.json`), decision [0003](0003-config-is-the-setup.md) (adds a runtime record beside the file; the file is still the setup)

## Context

Platform decision 0012 says one configuration per account, kept in Orrery
Cloud: a joined machine's own keys are offered to Cloud, a hand edit is asked
about, and a write by a setup flow (`/providers`, `orrery providers add`, …)
goes to Cloud on its own. A node must therefore tell three things apart: a key
the cloud delivered and nobody touched, a key changed here by hand, and a key
a flow wrote. Until now `cloud-keys.json` held only the names of the keys the
cloud wrote, and nothing marked a flow's write. The core must not learn about
Cloud (the core stays minimal): the seam has to be generic.

## Decision

1. **A write can carry a tag.** `UserConfig::tagged(by)` (orrery-config): on
   save, each key the write added, changed or removed is noted in the **write
   journal**, `config-writes.json` beside the `config.toml`, as
   `{ path, by, hash }` (`hash` of the value written, `null` when removed).
   The setup flows (`flows::ConfigSource::user_config`) and the
   `orrery providers add | remove` / `orrery models add` commands tag theirs
   `"flow"` (`orrery_config::journal::FLOW`). `orrery config set` and editing
   the file by hand stay untagged.
2. **The journal is kept only where it exists.** Nothing creates it but a
   consumer that asks (`journal::enable`): a joined node does, at join and at
   every fetch. A machine that never joined writes no journal and behaves as
   before. A key whose value still has the journal's hash was last written by
   that tag. A later hand edit changes the hash, so it counts as a hand edit
   again.
3. **The node records each delivered key's value hash.** `cloud-keys.json` is
   version 2: `{ version: 2, keys, delivered: [{ path, hash }], secrets }`.
   It still writes `keys`, so an older node can read it. A version-1 record
   (names only) is read as if each key's present value was the one delivered,
   which is what version 1 assumed, so an upgrade changes nothing.
4. **A local change is never overwritten.** A user-layer key whose value is
   not what the cloud delivered is a local change: `added` (the cloud does not
   hold it), `changed` or `removed`. At join nothing has been delivered yet,
   so every local key the cloud does not hold the same is one. That is the
   import. A fetch keeps it until the person answers. A delivered key that is
   untouched here takes the cloud's new value. One the cloud no longer sends
   is removed.
5. **The heartbeat reports them.** `POST /node/heartbeat` carries
   `local_changes: [{ key, kind, shown, secret, origin }]`, one entry for
   each key in a section Cloud keeps (`providers`, `extensions`, `agents`,
   `permissions`), up to 256 of them:
   - A key outside those sections (`ui.theme`, …) stays this machine's own
     and is not offered.
   - `shown` is one line of at most 1024 characters.
   - `shown` is the value for a plain key and `null` for a removed one. A
     secret shows `••••` and its last 4 characters, or only `••••` when it is
     shorter than 12.
   - A key is a secret when its name holds `apikey`, `api_key`, `token`,
     `secret` or `password`, or when the cloud said it holds it sealed.
   - `origin` is `flow` or `hand`.
   - `overrides` stays, as the names of the `changed` keys the cloud also
     sends, for older clouds. A change in either field sends a heartbeat at
     once.
6. **The node acts on the answers.**
   - It asks `GET /node/config` with `Accept: application/json`. A cloud that
     has answers replies `{ config, answers: { upload, use_cloud }, secrets }`.
     A cloud that replies with bare TOML is read as giving no answers.
   - For `use_cloud`, the merge drops the machine's value and takes the
     cloud's, or drops the key when the cloud does not hold it.
   - For `upload`, the node posts `POST /node/config/upload`
     `{ keys: { "<dotted>": <value as JSON> } }` with its node token, to the
     control plane, never through the relay. A key taken out here is sent as
     `null`. A failed upload is logged, and the change is asked about again.

## Consequences

- orrery-config: `journal` (new), `UserConfig::tagged`, and in `cloud`:
  `apply_delivery`, `Delivery`, `LocalChange`, `Kind`, `values`, `mask`,
  `named_secret`, and the version-2 `Record`.
- orrery-relay: `heartbeat_body` and `Cloud::heartbeat` take `local_changes`;
  `Cloud::node_config_answers`, `NodeConfig`, `Answers`,
  `Cloud::node_config_upload`.
- orrery-cli: `cmd::cloud::{fetch_config, local_changes}`. `node join` says
  how many settings it will offer.
- Tests:
  - orrery-config unit tests in `cloud` and `journal`.
  - `tests/cloud.rs` `local_changes_are_reported_and_answered_sync_or_use_clouds`.
- `run -p`, `--json` and bare `orrery` on a machine that never joined are
  unchanged: no journal, no record, no report.
- Invariants unchanged: a key leaves the machine only on the person's answer,
  over the node's own channel to the control plane. The relay carries no value.

## Open questions

- Workspace-layer keys are still not reported (decision 0054's open
  question).
- A flow inside a container session writes the container's user layer, not
  the machine's.
