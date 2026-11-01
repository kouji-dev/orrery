# Plan 44 · Everything that runs is an extension: the layout, the session store, required roles, the SDK (decision 0099)

**Goal.** The core holds no extension. The session store leaves `orrery` and becomes an extension
like the providers and clients; Orrery checks for a session store and a provider (and, used
interactively, a client) before an agent runs, and offers the default or an alternative. What
creators build with is published as the SDK. The repository says the same thing in its folders:
`core`, `sdk`, `extensions`, `examples`.
**Covers.** Decision [0099](../decisions/0099-everything-that-runs-is-an-extension.md) §1–§3 and §11
(§4–§10 are [plan 43](43-installing-and-managing-extensions.md)'s). Builds on 0069 (where extensions
live), 0093 (clients are libraries plus a thin client), [plan 02](02-session-store.md) (the session
store) and [plan 18](../../../docs/plans/18-sdks-on-npm-and-crates-io.md) (SDK publishing).

**Order.** Built in one order with plan 43: see [its execution order](43-installing-and-managing-extensions.md#execution-order-design-and-code-plans-43-and-44).

## Impact check

| | |
|---|---|
| **Levels** | Sessions (the store becomes an extension); Extensions (required roles); UI (first run, `/extensions`); Release (more SDK packages); the repository's layout |
| **Invariants** | Config is the setup: choosing the session store, provider and client are config keys. A part nobody uses costs nothing: nothing beyond the required roles is installed by default |
| **Decisions amended** | 0069 (the installer no longer copies every built-in), plan 02 (the store is not compiled in), 0098 §2 (offered, not preinstalled) |
| **Breaks** | An existing install keeps its extensions. A session written by the compiled-in store reads the same under the extension (same files, same schema) |

**UX check.** A new install: bare `orrery` asks in plain text, before any client exists, whether to
install the defaults (`session-sqlite`, `ratatui`) and which provider; yes installs them from
`orrery-releases` and carries on; no prints the three commands and the extensions page.
`orrery run -p` with a role missing refuses and prints the same commands. Offline: says the network
is needed, and why. Later, a removed or disabled role is named with its command. 80 and 40 columns
and no colour for the prompt's boards.

## Waves

### Wave 0 · Paper and design
- [x] **W0.1 Decision** 0099; `vision.md` row; 0097 and 0098 status lines.
- [ ] **W0.2 Mockups**: the new-install question in plain text (yes and no paths, the provider
  pick, offline) at 80/40/no colour; the ADE's equivalent dialog; `/extensions` showing which
  roles are filled; the refusal of `run -p` with a role missing.
- [x] **W0.3 Settled** (2026-11-01): no extension in the archive, first run needs the network; the
  CLI asks in plain text, no client needed; `fixture` stays internal; `@getorrery/conformance` is
  a package; a cloned JS or Python extension needs a lockfile.

### Wave 1 · The layout (after the deployment work in progress has merged)
- [ ] **W1.1** One commit of its own, with `git mv`: `harness/core` (the host, never published),
  `harness/sdk` (`crates/`, `packages/`, `protocol/`, `wit/`, `conformance/`),
  `harness/extensions` (installable only, with `clients/`), `harness/examples` (samples).
- [ ] **W1.2** ratatui and Ink each split into their SDK library and a thin client extension
  (ratatui already has `Client::builder` and a thin binary; Ink has `createClient` and `bin.tsx`).
- [ ] **W1.3** Every path that names a moved folder: workspace members and
  `[workspace.dependencies]`, `pnpm-workspace.yaml`, the release scripts (`SDK_CRATES`,
  `PACKAGES`, `publish-*`), `xtask` (`dev-extensions`, `typegen`), CI, `include_str!` paths, test
  fixture paths, docs links, `CLAUDE.md`'s repo layout. Every spec of the moved crates runs green.

### Wave 2 · The SDK published
- [ ] **W2.1** crates.io: `orrery-guest`, `orrery-openai-wire`, `orrery-bind`, `orrery-cells`,
  `orrery-anim`, `orrery-client-ratatui` join `SDK_CRATES` (publish order, dry run).
- [ ] **W2.2** npm: `@getorrery/client-ink` and `@getorrery/conformance` join `PACKAGES`; the ADE
  drops its copied conformance fixtures for the package.
- [ ] **W2.3** docs-site: an SDK page listing every package, what it is for, and its Limits.

### Wave 3 · The session store as an extension
- [ ] **W3.1** Measure first: the per-turn append cost compiled in, and over a process boundary,
  on the existing session benchmarks; the numbers go in this plan before W3.2 starts.
- [ ] **W3.2** `session-sqlite` becomes a `process` extension providing the `session-store` role;
  the host reaches it through the session calls; sessions written before read the same.

### Wave 4 · Required roles
- [ ] **W4.1** The CLI checks the roles at start, per kind: a session store and a provider always,
  a client for interactive use, each an installed and enabled extension; `run -p` and `--json`
  refuse with the commands when one is missing.
- [ ] **W4.2** A new install: the plain-text question (defaults `session-sqlite` and `ratatui`,
  fixed in the CLI; the provider picked from the list's providers); yes installs them through the
  ordinary flow from `orrery-releases` and carries on; no prints the commands and the page. A
  role missing later is named with its command; `/extensions` shows the roles. The ADE asks the
  same in a dialog. Choosing writes the config keys (decision 0003).
- [ ] **W4.3** The installers (`install.sh`, `install.ps1`) copy only the binaries; release
  archives stop staging extensions. Touches the release workflow: after the deployment branch.

### Wave 5 · Docs and proof
- [ ] **W5.1** docs-site: what is an extension, the required roles, the SDK, the repository layout
  for contributors; each with Limits.
- [ ] **W5.2** Proof in both modes: ConPTY first run with nothing installed (80 and 40), `run -p`
  refusal, `serve` + `attach`.

## Risks

- A session store over a process boundary is slower per turn; W3 waits on the measure.
- First run needs the network: offline, a new install cannot start an agent.
- A person who answers no has an Orrery that runs no agent until the three roles are installed;
  the printed commands are the only way forward, so they must be right on every platform.
- The layout move touches every path at once: it waits for the deployment branch, lands alone, and
  runs every spec of the moved crates.
- Six more crates and one or two more npm packages to version and publish each release.

## Done when

- `harness/` is `core`, `sdk`, `extensions`, `examples`, and every spec of the moved crates passes.
- A new install asks once, installs `session-sqlite`, `ratatui` and the chosen provider from
  `orrery-releases`, and starts an agent; answering no prints the commands; `run -p` without them
  refuses with the same commands.
- The SDK packages are on crates.io and npm at the release version.

## State

2026-11-01: decision 0099 written and its open questions answered. Nothing built; the layout move
and the installer change wait for the deployment branch.
