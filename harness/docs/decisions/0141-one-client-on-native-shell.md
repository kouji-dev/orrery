# 0141 · One client, on Native Shell

**Status.** accepted · 2026-11-22 (the user, in session: "using Native Shell to be cross-platform", "one UI library"); its terminal surface ended by [0195](0195-the-desktop-app-replaces-orrery-ade.md)
**Date.** 2026-11-22
**Amends.** supersedes decision [0096](0096-ink-moves-with-ratatui.md) (Ink moves with ratatui); amends decision
[0101](0101-the-ade-and-the-chat-manage-extensions-as-the-harness-does.md) (`@getorrery/chat` moves with them),
decision [0093](0093-your-own-client-from-our-libraries.md) §3–4 (a client is never loaded at run time: views are, decision
0142), decision [0091](0091-ui-ground-rules.md) rule 1 (the TUI first: the app's terminal surface first)

## Context

- Four first-party clients draw the same catalog: ratatui, Ink, `@getorrery/chat` and the ADE. Every change to what
  a person sees lands four times (decisions 0096, 0101).
- Native Shell (nsh, `longbridge/nsh`, Apache-2.0) is a Rust UI library whose one component tree draws in a
  terminal (`nsh-platform-tui`, on ratatui), in a native window (Win32, AppKit, GTK) and on the web. It has a
  terminal emulator, an editor, a diff view, docks and a QuickJS host for TSX modules (`nsh-js`).
- nsh's first release was 2026-10-17 and every minor so far broke its API. The user accepted that.

## Decision

1. **The first-party client is one app on nsh:** the crate `harness/clients/app` (`orrery-app`), run as
   `orrery --ade` in this terminal and `orrery --ade --window` in a window. Same layout, same sessions, same views.
2. **Its UI is written in JSX, as an extension's is.** The shell (tabs, bars, dialogs, the extensions screen) is
   TSX under `harness/clients/app/ui/`, bundled at build time and embedded in the binary. The Rust side is a thin
   host: it starts nsh's engine, connects to the node, and exposes the node to JSX as a native module. Our shell and
   a person's view use the same components and the same `@getorrery/app` calls; the shell is not privileged code
   beyond the host-only parts (decision 0142 §5).
3. **nsh crates are pinned to one exact version** in the root `[workspace.dependencies]`. A bump is its own change,
   with the app's tests run.
4. **The toolchain moves to Rust 1.97.0**, the version nsh requires, in `rust-toolchain.toml` and the release
   workflow together.
5. **Until the app draws the catalog (plan 53, step F2), Orrery's own agent runs in a terminal tab** of the app,
   drawn by the ratatui client as today. ratatui stays the agent's drawing until then.
6. **Ink and `@getorrery/chat` are frozen.** They get fixes, no new elements. Ink is retired when the app passes the
   catalog conformance; `@getorrery/chat` stays for Cloud web until Cloud work resumes.
7. **The app does not use kouji-ui.** It draws with nsh. This is the one exception to the rule that every UI uses
   kouji-ui, recorded here.
8. **The conformance fixtures stay the contract.** The app's terminal frames are tested headless with
   `nsh-testing`, against fixtures, at 120, 80 and 40 columns and without colour.

## Consequences

- `harness/clients/app` is a new workspace member; it builds with `cargo build -p orrery-app`.
- The ADE's Rust backend is not reused as code (decision 0140 §5); its logic is rewritten as extensions.
- Decision 0096's frame-for-frame Ink rule no longer applies to new work.

**Limits.**
- nsh's API changes every minor until its compatibility promise starts; each bump may need code changes in the app.
- On a terminal, nsh draws images, video and web views as empty boxes.
- The toolchain move rebuilds the whole shared target once.
- The window surface needs its own installer, updater and tray; nsh ships `nsh-updater` and per-OS app runners, not
  yet checked against our release flow.

## Open questions

- Whether the window ships in the same binary as the terminal surface or as a second executable.
