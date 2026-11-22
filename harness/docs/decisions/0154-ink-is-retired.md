# 0154 · Ink is retired

**Status.** accepted · 2026-11-22 (the user, in session: plan 53 step F2, "retire Ink per decision 0141 §6")
**Date.** 2026-11-22
**Amends.** carries out decision [0141](0141-one-client-on-native-shell.md) §6 (Ink retires when the app passes the
catalog conformance); ends what was left of decision [0096](0096-ink-moves-with-ratatui.md) (superseded by 0141);
amends decision [0093](0093-your-own-client-from-our-libraries.md) §1 (one library left: `orrery-client-ratatui`)

## Context

- Decision 0141 froze Ink (fixes only) and retired it once the app (`harness/clients/app`) draws the catalog.
- The app now does: `harness/clients/app/tests/catalog.rs` replays all 69 conformance scenarios into the app's
  native catalog and checks each against ratatui's snapshot, with no scenario checking nothing.
- Ink was never shipped: `@getorrery/client-ink` is not on npm and not in a release zip; a person installed it from
  a checkout. The release and CI still ran its suite, `pnpm install` still fetched `ink`, `react` and their
  dependencies, and `orrery client new --from ink` scaffolded a project on the unpublished package.

## Decision

1. **Ink is no longer a first-party client.** Nothing is held to it and it is held to nothing: no change lands in
   it, and ratatui's snapshots are matched by the app, not by Ink.
2. **The release and CI neither test nor ship it.** It is off `scripts/release/local-harness.mjs`'s list, off
   `.github/workflows/test.yml` and out of `pnpm-workspace.yaml`.
3. **Its code is removed from the tree and stays in git history** (`harness/clients/ink` and
   `harness/extensions/examples/acme-client-ink`, last at commit `075e8fec`). Removed rather than kept: a frozen
   folder in the tree reads as supported, costs every `pnpm install`, and rots unseen once nothing runs its tests.
   Whoever wants it back runs `git checkout 075e8fec -- harness/clients/ink`.
4. **`orrery client new --from ink` is gone.** `--from ratatui` is the one library for your own client; `--from
   ink` is refused by the argument parser, which lists `ratatui`.
5. **What replaces it:** the ADE (`orrery --ade`) draws Orrery's own sessions with the same catalog, in a terminal
   or a window; bare `orrery` keeps ratatui; a component of your own is a ratatui client of your own, or a view
   (decision [0142](0142-an-extension-view-draws-and-runs-its-logic.md)).
6. **An Ink installed earlier keeps whatever it does.** It is an extension like any: `--ui ink` still starts it,
   unsupported. A home without it gets `client "ink" is not installed`, with the installed clients listed.

## Consequences

- **A settled turn stays as it was drawn when it settled**, in the ADE's native thread as in ratatui's inline
  scrollback: replacing a block in place (decision [0025](0025-agents-as-built-settled.md), "A surface carries an
  id") holds for the live part of the screen, which in an inline terminal is everything after the last settled
  turn. Under a full-screen layout every turn stays live and is replaced in place. This is what passing
  `ui-agent-block` required; it clarifies 0025 for inline terminals and changes nothing ratatui does.
- `CLAUDE.md`'s "ratatui and Ink move together" rule is gone; the app is held to the catalog conformance instead.
- The Ink-only tests go with the code: its manifest test (`orrery-cli/tests/clients.rs`), its attach tests
  (`journey.rs`, `serve.rs`), the Ink halves of the ConPTY scripts (`context.py`, `pr_board.py`, `startup.py`) and
  of the manual-testing skill (`clients-ink.md`, `mark.py`, `--ui ink` in `consent.py` and `sub_agents.py`).
- `docs-site/extend/clients.md`, `extend/your-own-client.md`, `reference/cli.md` and `use/tui.md` no longer
  describe Ink, and say where it went.
- `@getorrery/cells` (`clients/cells-ts`) stays: `@getorrery/chat` draws with it.

**Limits.**
- A person still on `--ui ink` gets no fixes; their copy works until a protocol change breaks it, and Orrery gives
  no warning before that.
- The journey test that proved a Node client nobody built in is picked by its package alone went with Ink. ratatui
  and `json` still prove the package route; no first-party test runs a `node` client any more.
- The worked example `acme-client-ink` is no longer published with the release's examples.

## Open questions

- Whether `@getorrery/chat` retires the same way when Cloud work resumes (decision 0141 §6 keeps it for Cloud web).
