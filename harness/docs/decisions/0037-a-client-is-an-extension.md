# 0037 · A client is an extension

**Status.** accepted — settled with the user on 2026-09-30; §3 (json) amended by [0040](0040-choosing-a-client-and-what-it-must-draw.md), §5 and the open question by [0041](0041-consent-as-built-and-who-answers.md)
**Date.** 2026-09-30
**Amends.** decision [0016](0016-one-context-api-every-runtime.md) (a client "declared in `[ui.<id>]`"); plan [19](../plans/19-extension-seams.md) §C (`orrery-client-spec`, `[ui.<id>]`); plans 09b, 09c, 17 (how `--ui` finds a client); invariants 2 and 12 (clarified, not loosened)

## Context

Orrery has one system for extending and customizing a harness, and two ways
into it. An extension is declared in an `orrery.toml`, installed, pinned,
granted and contained by the host. A client is declared in a `[ui.<id>]`
config table (or linked in), found through its own `ClientCatalog`, launched
by its own code, and has no grants, no pin and no containment. A person who
wants one package that ships a terminal UI **and** tools **and** commands
cannot write it. The user's rule: extend whatever the kernel lets you extend,
through one mechanism.

Plan 20 already made `runtime = "native"` a packaging choice rather than a
privilege; plan 19 §C already made a renderer a contribution (`ClientDef`).
This finishes both.

## Decision

1. **A client is a contribution of an extension.** `[provides]` gains
   `clients` (a collection, like `tools`): each entry is what `ClientDef` is
   today — an id, a label, a `Role` (`human` · `machine` · `named`) — plus the
   entry to run. An extension may provide several clients, and clients together
   with tools, commands, views and elements.
2. **One manifest, one install, one pin, one containment.** `orrery install`,
   the registry's pin set, the managed clamp and the process containment apply
   to a client exactly as to any extension. A client is spawned or linked
   according to its `runtime` (`native`, `node`, `process`, `wasm`).
3. **Every client is an extension, ours included.** ratatui, json and Ink move
   into extension packages (`native`, `native`, `node`). The facade registers
   nothing by hand for them; the default is still chosen by `Role`, not by
   name (invariant 4).
4. **A contribution activates by its role.** Tools and the rest load with the
   session. A client starts only when selected (`--ui <id>`) or attached, and
   ends with its terminal or connection; a session may have none, one or
   several. A package may run as more than one process, one per role.
5. **A client needs a grant.** The manifest names it: `[grants] client =
   ["draw"]` receives frames and sends intents; `"consent"` also answers
   consent prompts; `"tty"` is handed the terminal. The managed clamp can
   refuse any of them, `consent` above all; a client without `consent`
   leaves prompts to another client or to the policy's timeout. Installing
   shows them.
6. **`[ui.<id>]` is retired.** A config table naming a client is an error that
   says to install or declare an extension (decision 0003: the setup is
   configuration; the extension manifest is where a client is configured, and
   `orrery install <path>` is the local route).
7. **Invariants.** Invariant 2 ("extensions never hold an fd, socket or
   secret") is clarified: the terminal a `tty` grant hands a client is the
   client's own display, not a capability over the workspace; a client still
   sends only intents. Invariant 12 is clarified: a client *draws* the host's
   chrome (that is its job); an extension that is not a client still emits
   Tier 2 content only.

## Consequences

- `orrery-client-spec` and `[ui.<id>]` parsing go; `ClientCatalog` is fed by
  the extension registry. `ClientKind::{InProcess, External}` becomes the
  runtime of the manifest.
- Conformance (decision 0007) becomes a condition of a client's install, not
  only of the repository's tests.
- Wire and terminal hand-off: [0038](0038-the-client-role-on-the-wire.md).
  Elements: [0039](0039-extensions-provide-elements.md). Build:
  [plan 36](../plans/36-clients-are-extensions.md).

## Open questions

- Whether attach refuses when no attached client holds `consent` and the
  policy has no timeout (default: it refuses, naming the grant).
