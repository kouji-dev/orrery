# 0099 · Everything that runs is an extension; the SDK is what creators build with

**Status.** accepted · 2026-11-01 (the user, in session). Its open questions were answered the same
day, before it was committed, and are folded in here. Amended by
[0102](0102-the-cli-from-releases-only-examples-in-orrery-releases.md): the examples' source is
published in `orrery-releases/examples/`. §2 amended by
[0103](0103-the-defaults-install-on-first-run.md): the defaults install on first run without asking. §1 and §8 amended by
[0104](0104-one-extension-zip-discovery-and-install-from-a-repo.md): one zip per extension (per target only when compiled), the relay a hidden extension.
**Date.** 2026-11-01
**Amends.** decision [0098](0098-install-by-runtime-and-managing-extensions.md) §1 (a Node
extension installs from a bundle, by release zip or npm; cloning is the fallback, sparse) and §2
(built-ins are no longer carried in the Orrery archive or preinstalled; required roles are checked
and offered); decision [0097](0097-the-index-lives-in-orrery-releases.md) (entries gain `kinds`
and `npm`); decision [0069](0069-extensions-live-in-dot-orrery.md) (the installer puts no
extension in `~/.orrery/extensions`); [plan 02](../plans/02-session-store.md) (the session store is
no longer compiled into `orrery`). Builds on [0093](0093-your-own-client-from-our-libraries.md)
(clients are libraries plus a thin client), [0095](0095-one-binder-in-rust.md) (WebAssembly where
one file must run on every OS) and [0091](0091-ui-ground-rules.md) rule 10 (consent and trust are
the host's alone).

## Context

- Decision 0098 settled how extensions install and are managed. Deciding what to publish raised
  what is an extension at all: the session store is compiled into `orrery` (`native`), some crates
  under `harness/extensions/crates` are libraries, not extensions, and the clients and their
  libraries sit together under `harness/clients`.
- `orrery-guest` is the Rust SDK for wasm extensions; `orrery-openai-wire` is code compiled into
  four providers. Neither ever runs on its own.
- Ink's bundle (`dist/index.js`) holds everything except one native add-on, `@resvg/resvg-js`,
  which has a build per OS; its workspace dependencies make it uninstallable from source alone.
- The extensions page must say what each extension is (a client, a provider, tools…), which the
  list's entries do not carry.

## Decision

1. **Everything that runs and a person could swap is an extension; the core holds none.** The
   extensions are: the six providers (`anthropic`, `openai`, `openai-compat`, `gemini`,
   `ollama`, `vllm`), `tools-builtin`, `git`, `lsp`, `theme`, `views-default`, `agents`,
   `agents-default`, `subagents`, `orchestrator`, `graders`, `session-sqlite` (no longer compiled
   in), and the clients `ratatui` and `ink`. Each has an `orrery.toml`, is installable, and is
   published (decision 0098 §2). The core keeps what is the boundary, never an extension: the
   policy engine, consent and trust (0091 rule 10). The `--json` output stays built into the CLI.
   `fixture` (a test provider) is not published.

2. **Required roles, checked before an agent runs, offered on a new install.**
   - Orrery needs a **session store**, a **provider** and, to be used interactively, a **client**.
     At start it checks, for each of these kinds, that an installed and enabled extension
     provides it (its manifest's `[provides]`, its key in `config.toml`).
   - **A new install** (none of them present): the CLI asks in plain text, with no client needed
     yet: install the defaults, `session-sqlite` and `ratatui`, and a provider the person picks
     from the providers in the list? **Yes** installs them by the ordinary install flow, from their
     releases on `orrery-releases` (the default ids are fixed in the CLI), then carries on. **No**
     does nothing and prints the commands to install each one (`orrery install session-sqlite`,
     `orrery install ratatui`, `orrery install <provider>`) and the extensions page.
   - **One missing later** (removed, disabled): the same check names the missing kind and its
     commands; `/extensions` shows the role unfilled.
   - `orrery run -p` and `--json` need no client; with no session store or provider they refuse,
     printing the same commands.
   - **The Orrery archive carries no extension.** First run needs the network.

3. **The SDK is what creators build with, and is published as packages, never as extensions.**
   - crates.io: the fourteen published today, plus `orrery-guest`, `orrery-openai-wire`,
     `orrery-bind`, `orrery-cells`, `orrery-anim` and `orrery-client-ratatui` (the library).
   - npm: the nine published today, plus `@getorrery/client-ink` (the library) and
     `@getorrery/conformance` (the fixtures every client is held to).
   A client is a library in the SDK plus a thin installable client among the extensions
   (decision 0093).

4. **Each language is one implementation of one installer interface.** A trait in the installer,
   implemented once per language (compiled, `node`, `python`, `wasm`, `none`), with the same
   required steps: check its toolchain is present, resolve what to fetch (a release zip for this
   target, an npm package, or a sparse clone), fetch and verify it, install its dependencies from
   the lockfile with scripts off, run the declared build step after consent, say how it runs, and
   remove it. A new language is a new implementation, not a new path through the installer.

5. **A Node extension installs from a bundle: by release zip or by npm, both supported.** Its
   `entry` is a bundle with its dependencies inside, so neither path installs anything: a release
   carries `<id>-<version>-node-any.zip`; an npm package carries the same `orrery.toml` and bundle,
   unpacked as today. A list entry may name both (`source` and `npm`), and the page shows both
   commands. Cloning is the fallback for a repository with no release: a **sparse** clone of the
   root manifest and the folder its `[lang.<name>] path` names, never the whole repository. A cloned
   JS or Python extension **must have a lockfile**; its dependencies install with scripts off, then
   the consented build step runs (0098 §1).

6. **Consent comes after download and verify, before anything is installed or run.** The person
   sees what was fetched (its grants, its build step) before a dependency is installed or a
   command runs. Stronger verification of what is fetched is a later decision.

7. **Ink ships both ways, with no native code.** `@getorrery/client-ink` is published to npm as
   the library and the installable client in one package, and as a release zip. Its image
   rasteriser moves from the native `@resvg/resvg-js` to `@resvg/resvg-wasm` (one file for every
   OS), measured against native on the animation fixtures first; if too slow, the package carries
   each platform's native build instead.

8. **Release zips are built for the targets Orrery ships for**: today `x86_64-unknown-linux-musl`,
   `aarch64-unknown-linux-musl`, `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`; a target added
   to Orrery's release is added for the extensions too.

9. **The page stays "Extensions", and says what each one is.** List entries gain `kinds`, a list
   from a fixed set (`client`, `provider`, `session-store`, `tools`, `commands`, `ui`, `agents`),
   shown on each card and used as a filter, and by the required-roles check; Orrery's own entries
   take theirs from their manifests' `[provides]`, the release writes them. **Examples are not
   published or listed**: they stay samples to read and copy.

10. **The agent may suggest an extension, never install one.** A searchable tool
    ([decision 0082](0082-which-tools-the-model-is-offered.md)) lets the agent search the list, and
    `ext.suggest {id, reason}` shows the person a card: the extension, why, the grants it would
    ask for, **Install / Not now**. One suggestion per extension per session, none after "Not
    now"; a config key turns suggestions off.

11. **The repository follows the same split** (moved later, in one commit of its own):
    `harness/core` holds the host, never published; `harness/sdk` holds everything published for
    creators (crates, packages, the generated protocol, `wit`, the conformance fixtures);
    `harness/extensions` holds only installable extensions (with `clients/`); `harness/examples`
    holds the samples. Nothing moves until the deployment work in progress has merged.

## Consequences

- `orrery-ext-session-sqlite` becomes a `process` extension; every turn's append crosses a
  process boundary. Its cost is measured before and after, and the move waits on that measure.
- The CLI checks the required roles at start and asks on a new install; the installers copy only
  the binaries; release archives no longer stage extensions.
- Seven more SDK packages join the release's publish steps; `orrery-guest` and
  `orrery-openai-wire` stop being described as extensions.
- `extensions.json`'s schema, its pull-request check and the page gain `kinds` and `npm`.
- The installer is rebuilt around one trait per language.
- Ink's raster path switches to WebAssembly; the npm package gains the client's `orrery.toml`.
- The agent gains a list-search tool and `ext.suggest`, both searchable, not in every prompt.
- The layout move rewrites every path that names a moved folder (workspace members, release
  scripts, `xtask`, CI, `include_str!`, test fixtures, docs links, `CLAUDE.md`'s layout).
- Drawbacks:
  - A session store over a process boundary is slower per turn than one compiled in.
  - **First run needs the network**; offline, a new install cannot start an agent until its
    extensions are installed.
  - A declined first-run question leaves Orrery unable to run an agent until the person installs
    the three roles.
  - More packages to version and publish on every release.
  - `resvg-wasm` renders slower than native.
  - Ratatui and Ink each become two packages (library and client) to keep in step.
