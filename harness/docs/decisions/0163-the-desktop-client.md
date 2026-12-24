# 0163 · The desktop client: its own binary and installer, on the app's extensions and components

**Status.** accepted · 2026-12-02 (the user, in session: "yes desktop client"; "I need a binary for mac and windows; amended by [0195](0195-the-desktop-app-replaces-orrery-ade.md) (one client now)
and also manage instalation etc so its gonna be distributed like the curren orrery-ade"; on the cell-drawn window:
"the design style like terminal, which is not what I want"; on reuse: "they will use the same crates for the
desktop app")
**Date.** 2026-12-02
**Amends.** decision [0152](0152-the-window-ships-with-orrery.md) §1 (one app binary) and §4 (no installer or
updater of its own), for the desktop client; decision [0158](0158-orrery-components-wrap-nsh.md) §1 and §4 (one
drawing per component); decision [0141](0141-one-client-on-native-shell.md) §1 (one crate)

## Context

- `orrery --ade --window` (decision 0152) draws the terminal's look in a window: cells of 8 by 16 points, a
  monospace font, buttons as `[Label]`, rules made of characters. That was our choice, not Native Shell's: in a
  window it lays out in points and draws proportional type, radius, shadows and gradients.
- The old ADE (`kouji-dev/orrery-ade`, Tauri and Angular, frozen by platform decision 0040) is a desktop app with
  its own installer and updater. Its boards are `design/ade`.
- Every shipped view imports only `@getorrery/app` and `@getorrery/app/ui`, and keeps its logic in a file apart
  from its drawing.

## Decision

1. **There is a desktop client:** the crate `harness/clients/desktop`, binary `orrery-desktop`, for Windows and
   macOS. A release build is a window's program (no console).
2. **It reuses what the app runs on, and copies nothing:** the node, the policy engine, consent and trust, every
   extension and launcher, `config-ade.toml`, `@getorrery/app`, and the app's host as a library (`orrery-app`).
3. **A feature is one extension, written once.** It shows in `orrery --ade` and in the desktop client. Nothing is
   built for one of them only, except the shell each draws.
4. **Every component of `@getorrery/app/ui` has two drawings:** one row of cells in a terminal, and the board's
   desktop form (`design/ade`: points, proportional type, padding, radius, hover) in the desktop client. The host
   picks (`params.desktop`, exported as `desktop`); a view never sets it. `ds` carries the desktop's fonts and
   surfaces.
5. **The desktop client draws the boards, never the terminal's look.** Its shell is its own TSX; the app's
   cell-drawn shell is not skinned.
6. **It is installed and updated on its own**, as the old ADE is: an installer for Windows, an app for macOS, a
   signed update feed, with the harness inside. How it is packaged is [plan 58](../plans/58-the-desktop-client.md).

## Consequences

- `harness/clients/desktop` is a workspace member, built by name (`cargo build -p orrery-desktop`).
- `orrery_app::bundles::{ui_module, policy}` are public: the desktop shell is bundled with them.
- `@getorrery/app/ui` exports `desktop` and `ds` (typed in `harness/clients/app-sdk-ts/src/ui.ts`).
- `orrery --ade --window` is unchanged until the desktop client replaces it (open question).

**Limits.**
- Windows and macOS only; Linux keeps `orrery --ade`.
- The system's fonts draw until Inter and JetBrains Mono ship with the installer.
- A view that lays out by counting cells (`CW`, `CH`, padded strings) draws on the desktop aligned to 8-point
  steps until it moves to the layout components (plan 58, Wave 1).
- A component's desktop form has no key or no-colour variant of its own: a window is always in colour.
- Two installers exist for one product until the harness's installer stops shipping `orrery-app.exe`'s shortcut.
- It does not use kouji-ui (decision 0141 §7 stands).

## Open questions

- Whether the desktop client replaces the cell-drawn window (`--window`), and when.
- Whether the old ADE's Rust (language servers, symbols) may be reused as extension processes (platform 0040 §2).
- Signing: a Windows certificate and an Apple Developer ID, or unsigned as today.
