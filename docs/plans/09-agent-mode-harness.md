# 09 · Agent mode on the Orrery Harness only

From platform [decision 0011](../decisions/0011-agent-mode-is-the-harness.md) (2026-10-14).

## Target

Agent mode is the Orrery Harness as a chat, on any machine: its rail lists harness sessions only, a new
session is picked by machine → repository → provider, and Commit / Push / Open file run on the session's
node. IDE mode keeps every CLI agent in a terminal on a worktree. A dev build runs the harness built from
the checkout, in its own data. A release ADE offers to install or update the harness. The Git files panel
updates without flicker.

## Today

- The deck merges CLI agents and harness sessions (`ade/src/app/deck/deck-model.ts`) and draws a CLI
  agent as `<app-terminal>` (`deck.component.ts`); the empty state's action is "New harness session".
- Commit / Push / Open file act on a CLI agent's worktree only; a harness session gets "no worktree the
  ADE manages" (`deck-dialogs.service.ts`).
- `sessions.new {repo, branch, agent, prompt}` exists and gives a host session its own worktree
  (harness decision 0046 §2); the session picker lists machines and sessions (`harness-chat/session-picker.component.ts`).
- The ADE finds the harness through `ORRERY_HARNESS_BIN` or PATH (`ade/src-tauri/src/harness/mod.rs`);
  dev and release share `~/.orrery` and `com.kouji.orrery`.
- Tickets start CLI agents (`backlog/ticket-page.component.ts` → `AgentRuntimeService`).

## Impact check

- **Harness levels touched:** none in the kernel. The node (orrery-cli `node_sessions`, transport) gains
  three node-level requests; `orrery-ext-git` gains the commit / push library calls the node reaches
  through `orrery-harness` (invariant 5: no core crate depends on an extension except the composition
  root). One config key (`session.worktree`).
- **Harness invariants:** 1 and 2: the person's own action is not an agent tool call, so no policy token
  is involved; it is audited as the person's. 5 (dependency direction): kept, through `orrery-harness`.
  12: no chrome moves. The kernel, policy and broker are untouched.
- **Platform invariants:** 1 (nodes dial out), 3 (consent once), 5 (the relay carries AG-UI and the
  node-level control messages it already carries; a file read is a control reply, like `sessions.list`).
- **Decisions touched:** platform 0001 (one session, many clients: rule 3), 0007 (remote providers come
  from Cloud, so the provider step in the picker applies to this machine only), 0010 (shared UI);
  harness 0003 (every setting a key), 0041 (consent), 0046 (worktree per session; git writes as tools stay).
- **Standalone harness:** bare `orrery` and `orrery run -p` / `--json` unchanged; a test for each mode.
- **UX:** each new state (installing, update offer, too old, no provider, remote session in IDE mode)
  says what to do; no state flickers; scroll and selection survive updates.

## Work

- [x] **A · Agent mode cleanup.** CLI agents leave the Agent-mode rail and the terminal branch goes;
      saved / running CLI agents show in IDE mode; "session" in both modes (user-visible text); rows
      per decision 0011 §2; "New session" is the empty state's action; a ticket in Agent mode starts a
      harness session with the ticket as its first prompt; mode switch rule (decision 0011 §4). — 646d434, 4730ef7, 706f687, 334aada, 4f06669 (rows grouped by repository; the node's own session hidden until it runs, harness 8b79716).
- [x] **B · New session picker.** Machine → repository → provider / model, the last skipped once
      `providers.default` is set on that machine; first-run provider setup for this machine writes the
      user layer's keys (`orrery config set`); a remote machine without providers says to set them in
      Orrery Cloud (platform 0007). Fixture provider in tests. — 34897db, 41d72c9, df2bf10, 8870b2e, 3264f0a; `orrery config set` / `--api-key-stdin` ff04450.
- [x] **C · The person's git and file actions on the node.** Node-level `workspace.read`,
      `workspace.commit`, `workspace.push` on a session's workspace (every control path, the relay),
      implemented in `orrery-ext-git`; the Agent-mode Commit / Push / Open file dialogs use them for a
      harness session, local or remote. — harness decision 0051, d50eb3b; ADE 73af150, ffa041b, 28784f7.
- [x] **D · Worktree per session.** `session.worktree` (default `true`); the ADE always names the
      repository, so two sessions on one repository never share a folder. — d50eb3b (`session.worktree`); a host session gets `agent/<id>` on its own worktree (seen in the dev ADE).
- [x] **E · Dev isolation.** `pnpm dev` builds `orrery` from the checkout and sets `ORRERY_HARNESS_BIN`;
      the dev node's `HOME` is `.dev/orrery-home`; `tauri.dev.conf.json` sets `com.kouji.orrery.dev`. — 83782b1, 8870b2e (the release's providers).
- [x] **F · Install / update.** The first Agent-mode open with no harness offers Install (release asset +
      checksum into `~/.orrery/bin`, progress, Cancel, an error that says what to do); the supported
      range is one constant; at connect: an update offer, or "this ADE is too old"; `harness.bin`. — 243a6d5 (`SUPPORTED_HARNESS`, `harness.bin`).
- [x] **G · Git files panel and performance.** The flicker's cause found and fixed (incremental
      updates, stable identity, scroll and selection kept); then Agent and IDE mode profiled for
      avoidable re-renders, polls and long tasks, each fix measured.
      Cause: the fleet poll (4 s) and Cloud poll (15 s) rebuilt every deck card, and the changes
      column keyed its read diffs on the card object, so each poll blanked the diff ("Reading the
      diff…") and read it again. Reads are keyed by path now (the last diff stays up during a
      re-read), equal lists keep their identity end to end (`sameReviewFiles` / `sameRows` in
      @getorrery/ui, `sameJson` on the polled signals), and an edit inside an already-changed file of
      an agent whose terminal is off screen reaches IDE mode's diff (a content stamp in the watcher
      fingerprint, a silent full pull for a list on screen). 10 s idle, column expanded: 3 flashes,
      3 re-reads, 204 DOM mutations, 8 change-detection ticks → 0, 0, 0, 3.
- [x] **H · Cloud dev stack.** `pnpm -C cloud/web dev:stack` reads the `GITHUB_*` keys from `cloud/.env`. — 83782b1.
- [x] **Verified** in the running debug ADE (CDP, fixture provider, Graphite and Paper), and the e2e
      Agent mode → New session → chat → consent → changes → commit. — 2026-10-16 in the dev ADE (CDP, fixture provider, Graphite and Paper): New session → consent → changes → Commit (5802ffe, as the person); resume across two node restarts; idle DOM changes 0 in the Agent-mode changes column and the IDE git panel (30 s), 15 for 6 file edits. e2e `agent-mode-session.spec.ts` 14/14 with deck + harness-chat. Standalone `orrery`: ConPTY 0 failures at 80/40 columns, `node_workspace` 4/4.

## Depends on

Plans 01–05 (node, relay, Cloud, TUI, ADE chat), 08 (shared design system).

## Done when

Every box is ticked; the standalone `orrery` checks pass in both modes; the git panel is seen not to
flicker in the running app.
