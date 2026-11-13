# DX: setup and extension authoring · audit 2026-11-12

What a new person and an extension author meet. Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** Writing an extension is short and works. Getting to a first answer does not, if you follow the page.

## What works

- A Node extension is two files (`orrery.toml`, `index.mjs`). M: `orrery ext test ./hello` passed in 586 ms, and
  its tool returned `ok` in a real session.
- `docs-site/reference/cli.md` covers all 33 commands in `orrery --help` (M).
- Errors name the fix (M): the failed `--link` says to install without it; the untrusted folder names
  `orrery trust grant <path>`.

## Items to work on

- [x] **71 · Quickstart step 1 fails as written** · P1 · plan 52 B1
  - Where: `docs-site/start/quickstart.md:19`, `:26`; `harness/core/crates/orrery-cli/src/cmd/providers.rs:561-583`.
  - Proof (M): on a fresh home, `orrery providers add ollama --model qwen3:4b --use` and the `gemini` line both exit
    2, "this build has no `ollama` provider". Before a first run the error names `orrery install …`; after it, the
    only hint is `orrery providers add openai-compat`.
  - Fix: `providers add <kind>` installs a first-party kind when it is missing; correct the page.
  - Check: on an empty home, both lines exit 0 against a local Ollama and a mock endpoint.

- [x] **83 · `orrery install --link` fails on stock Windows** · P2 · plan 52 E4
  - Proof (M): os error 1314, "A required privilege is not held by the client".
  - Fix: a directory junction, which needs no privilege.

- [x] **84 · Source links are dead for outsiders** · P2 · plan 52 B5
  - Proof (M): `orrery-ext-sdk` on crates.io points at `github.com/kouji-dev/orrery`, which answers 404 without a
    login. `Cargo.toml:36` says MIT; no LICENSE file is tracked.
  - Fix: a LICENSE file; a link a reader can open.
  - Touches platform decision 0027: see [decisions-to-revisit.md](decisions-to-revisit.md).

- [x] **85 · No extension scaffold** · P2 · plan 52 E4
  - Proof (M): `orrery ext --help` has list, browse, ps, show, test, pack; only `orrery client new` scaffolds.
  - Fix: `orrery ext new`, per language.

- [x] **106 · `harness/README.md:8` names `ade/`, which is gone** · P3
  - Proof (M): the folder does not exist.

Related, in other files: `maxOutputTokens` is undocumented ([performance.md](performance.md), item 74); which
languages have an SDK ([product-and-positioning.md](product-and-positioning.md), item 86); the tests an author's
change runs through ([codebase.md](codebase.md), item 75).

## Not checked

- The Rust SDK and a Python or raw-process extension: only the Node path was run.
- `orrery ext pack`, publishing to the extension list, and the client scaffold.
- The docs build (`node scripts/site/build-docs.mjs`), and every page beyond the quickstart, install and the CLI
  reference.
