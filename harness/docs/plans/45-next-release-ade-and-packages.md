# Plan 45 · The next release: the ADE catches up, the packages go out

**Goal.** One release of both repositories (`kouji-dev/orrery` harness, `kouji-dev/orrery-ade`)
that ships everything raised on 2026-11-01: the ADE side of the extension decisions, the ADE fixes,
Orrery as an agent in the ADE, and the packages that were never published.
**Covers.** Decisions [0098](../decisions/0098-install-by-runtime-and-managing-extensions.md) §4,
[0100](../decisions/0100-finding-installing-and-updating-from-the-harness.md),
[0101](../decisions/0101-the-ade-and-the-chat-manage-extensions-as-the-harness-does.md); plan 43 W0.3,
W3.5 (read-only part), W3.8; the user's ADE reports.
**Where.** Harness, mockups, docs: this repository. ADE code: worktree `after_pivot`, branch
`feat/after_pivot_claude-1101` in `orrery-ade`. kouji-ui: `.worktrees/select-search`, branch
`feat/select-search`.

## Items

### A · Extensions in the ADE (decisions 0098 §4, 0101)
- [x] **A2** Interactive prototype `design/App-00-Agent-mode-prototype.dc.html`: Add-ons (two parts),
  the chat's extension states (list, `ext.suggest`, batch consent, progress), the update notice and
  its failed state, the first-run roles, offline / list-failed; `/extensions` in the slash menu.
- [x] **A3** Plan 43 W0.3 board follow-ups (Landing-03/03b, H2-Sessions-40, App-05).
- [x] **A1** The ADE's **Add-ons** page: IDE add-ons and Extensions, never mixed; Extensions only
  through the harness (`harness_ext_browse` → `orrery ext browse --json`). Opens on Extensions.
  Install / update / remove / load disabled until W3.5 gives the ADE a request for them.
- [x] **A4** `@getorrery/chat` with the one-list `/extensions` reaches the ADE (ADE PR #2, after D1).
- [ ] **A5** Mockups mirrored to the Design canvas.

### B · The ADE
- [x] **B1** **Orrery is an agent** (harness gained `--reasoning` and `-i "<prompt>"`; the badge draws `<orr-logo>`) in the spawn dialog, like Claude Code: models from the installed
  `orrery --json models`, reasoning effort (off / low / medium / high); not installed → the card
  offers Install (`harness_install`), nothing to pick. A session started here runs on this machine
  and shows with Agent mode's local sessions.
- [x] **B1b** **Orrery is configurable** in Settings → Agents like the others (default agent, model,
  effort, executable path). Mockup: the prototype's Settings → Agents shows Orrery.
- [x] **B2** Every project dropdown (spawn, ticket page, scope bar, backlog, new ticket, New session,
  session picker, files sidebar) ordered by last activity (worktree created, agent spawned or
  launched), with search.
- [x] **B3** Source branches: Local (open, foldable) then Remote, with search. A base that does not
  resolve fails with the fix instead of silently starting from HEAD.
- [x] **B4** (kouji-ui 0.14.0 / core 0.12.0; `orr-select` `searchable`, `searchEmpty`, foldable groups) kouji-ui minor: `kj-select` search (`kjSearchable`) and foldable `kj-option-group`;
  `orr-select` (`ui/angular`) passes them through; every long dropdown uses them.
- [x] **B5** Start-up: the 5–6 s before the loading animation (libsrc reads the enriched project
  list; heavy start-up work on the main thread).
- [x] **B6** The agent picker in an agent tab's pane head: same order as B2, search, names
  left-aligned.
- [x] **B7** The update toast is responsive: the actions wrap inside the box, never outside.
- [x] **B8** Menu rows left-aligned everywhere (`.menu-item`); the changes tree's context menu uses
  `<button kjButton class="menu-item">` (no `kjClass`).
- [x] **B9** The Monaco diff spinner no longer sticks after opening another file in the changes view
  (`ui/angular` `orr-monaco-diff`).

- [x] **B10** Orrery Cloud is optional: no attempt when signed out; when unreachable, at most 3
  automatic tries, then it stops and waits for an on-demand retry (Reconnect in Settings or the status
  bar, starting an Orrery agent or a Cloud session, signing in).
- [x] **B11** Adding a project: the new project opens straight away; adding one that already exists
  opens it instead of failing with "already exists".

- [ ] **B12** (app, mockup and kouji-ui 0.15 `kjToastExpand` done; not yet seen in the running app) Short messages are kouji toasts, not status-bar text (`ui.flash`): success hides
  itself, an error stays until dismissed. Mockup first.
- [x] **B13** A dev build stays apart from the release: no update check against `orrery-releases`,
  no Cloud unless signed in to one from the dev app.

- [x] **B14** A select shows names, never ids: kouji-ui 0.15 data-driven `kj-select` (`kjOptions`,
  `kjValueKey`, `kjLabelKey`, `kjGroupKey`) and `kjDisplayWith`; the agent picker always lists the
  agent its pane shows (a project shell included).
- [x] **D2b** kouji-ui 0.15 (components 0.15.0, core 0.13.0) (B12's `kjToastExpand`, B14) released; harness and ADE bumped.

- [ ] **B15 (later, parked by the user 2026-11-02)** A project with no agents has no row in the left
  sidebar (it lists agents only); its tab opens, but the project is invisible on the left. Rework with
  a mockup first.

### C · Packages never published
The v0.2.0 harness release ran before `NPM_TOKEN` and `CARGO_REGISTRY_TOKEN` existed: none of these
is on a registry today.
- [x] **C1** npm (`scripts/release/publish-npm.mjs`): `@getorrery/protocol`, `ext`, `styles`,
  `client`, `cells`, `anim`, `bind`, `ui`, `chat`.
- [x] **C2** crates.io (`scripts/release/publish-crates.mjs`): `orrery-proto`, `wit`, `ext-api`,
  `ext-sdk`, `client`, `agui`, `transport`, `jsonrpc`, `grader`, `provider`, `session`, `policy`,
  `config`, `audit`, and `oauth` (newly published: the Anthropic and Gemini providers use it, and an
  extension depends on core only through published crates; `cargo xtask deps-check`).

### D · Releases, in order
- [x] **D1** Harness v0.2.1: merge harness PRs #3 and #4 and this work; the release publishes C1 and C2.
- [x] **D2** kouji-ui minor (B4) through its changesets flow; the ADE and `ui/angular` bump to it.
- [x] **D3** ADE PR #2 (`@getorrery/*` from npm) bumped to 0.2.1, lockfile committed, merged;
  `feat/after_pivot_claude-1101` rebased on it.
- [x] **D4** Publish the ADE v0.25.1 draft; then the ADE release carrying A and B (v0.26.0).

## State

Checked 2026-11-06 against the registries and ADE tag v0.26.0: A1, A4, C1, C2, D1, D3 and D4 are shipped
(the npm and crates.io lists at 0.3.2). Left: A5, B12 (not seen in the running app), B15 (parked). What
comes next is in [`docs/release-readiness.md`](../../../docs/release-readiness.md) §0.

## Risks
- Every 0.x minor of `@getorrery/*` needs the ADE's ranges bumped; all nine move together (exact
  internal versions).
- B9 and B4's `orr-select` live in `ui/angular`: the ADE sees them only after D1 and D3.
- A1 can only read: managing extensions from the ADE waits for plan 43 W3.5.
- B2 counts only activity the ADE records; a worktree made outside the app does not count.
- kouji-ui search: the search box is outside the listbox (ARIA), but group headings are buttons
  inside a listbox group, which ARIA does not allow; the query resets on open.
- Releases use GitHub Actions; the artifact-storage quota blocked them on 2026-10-31.
