# ADE agent mode — design audit (2026-10-13)

Agent mode (Deck, chat tab, Needs you, the in-place changes review, Settings →
Orrery Cloud / Keymap, the update toast and banner) checked against the
artboards in `design/`: App-01 Deck, App-04 Needs you, App-06 Settings,
App-10 Light theme, ADE-02 colour, ADE-03 type, ADE-05 motion, ADE-08
components, ADE-10 keys, ADE-12 updates.

Method: the artboards rendered headless and probed for computed styles; the
dev build (fixture node, cloud and relay from `fixture-backend.ts`) captured
in Graphite and Paper before and after, same states each time. Screenshots:
scratchpad `ade-design-audit/` (`artboards/`, `before/`, `after/`).

## Inventory

| Component | Tokens / classes | Old-IDE pieces imported |
|---|---|---|
| `app-deck` | `--panel`, `--hair`, `--st-*`, `--sp-*`, `.chip`, `.trunc`, `.scroll-y`; kj-button, kj-skeleton | `workspace/terminal` only (allowed) |
| `app-agent-changes` | through `app-session-changes` | none |
| `app-session-changes` | ADE tokens; `TOKENS_CSS` on its host for the edit card | none |
| `app-harness-chat-panel` | ADE tokens, `.chip`; `@getorrery/chat` pinned to the ADE theme | none |
| `app-harness-session-picker` | ADE tokens; kj-field, kj-textarea, kj-kbd, app-select | none |
| `app-needs-you-pill` | ADE tokens, `.chip`, `.up`, `.pane-empty`; kj-popover, kj-button | none |
| `app-cloud-sign-in`, `app-cloud-machines` | ADE tokens; kj-field, kj-input, kj-skeleton | none |
| `app-update-banner`, `app-update-toast` | ADE tokens, `.glyph-plate`; kj-progress-bar, kj-toast | none |

No agent-mode file imports a Full IDE panel, and `styles.css` holds no
agent-mode selectors, so no shared CSS was left dead by these fixes. The
token layer (`--bg … --ink-4`, `--sem-*`, `--st-*`, `--vcs-*`, `--ui-*`) is
the one ADE-02 specifies. The mismatches were in how agent-mode components
used it.

## Findings

| Component | Artboard | Mismatch | Fix |
|---|---|---|---|
| `app-deck` card | App-01 | Name at `--fs-sm` (16px); meta and group line at 13px. The artboard sets them at 14 and 12. | Name `--fs-body`, meta and group `--fs-badge`, machine `--fs-micro`. |
| `app-deck` card chips | App-01, ADE-08 | File count and setup chips at a raw `10.5px`, setup failure in `var(--err, #e5484d)` (an undefined token and a raw hex). | Shared `.chip.chip-sm` (mono, `--fs-micro`) in `styles.css`; failure uses `--sem-del`. |
| `app-deck` header | App-01 | One 30px row mixed status, path, the machine chip (14px chrome chip) and both actions. **Full IDE** never reached the right edge (`margin-left:auto` on a kj-button host). The artboard has two rows: status (12px) with the path, elapsed time in mono and the machine chip at the right; then a panel-ground toolbar with **Changes** and **Full IDE** as outline buttons on the right. | The two rows from the artboard. The status word is `<b>` medium in `--ink-2`. **Changes** is outline, not ghost. |
| `app-deck` footer | App-01 | **Spawn** was a small left-aligned button. The hint was three boxed `.kbd` chips at 14px. | **Spawn** spans the rail as the primary fill. The hint is one line of mono `--fs-micro` in `--ink-4`: "j / k walk · Alt N next blocked". |
| `app-deck` empty states | ADE-08 "Loading & empty" | A bold title plus a paragraph ("The fleet at a glance"). The spec allows one line of `--ink-3` and at most one action. | One line each. The rail keeps its one action. |
| `app-deck`, chat panel, cloud machines loading | ADE-05, ADE-08 | A spinner plus text ("Opening …", "Connecting to …", "Looking for your sign-in…"). The spec's "data not here yet" state is a shimmer skeleton. | `kj-skeleton` text blocks with `aria-busy` and an `aria-label`. The chat panel keeps its one line of text above the skeleton. |
| `@getorrery/chat` in the ADE | App-10, ADE-02 | With `theme="inherit"`, Paper drew the consent card's command block and every code ground as dark grey: `--oc-code-bg` is `color-mix(panel, black 30%)`. The mark also took its theme from the OS, not the ADE. | `orrery-chat`, `orrery-session-rail` and `app-session-changes` are pinned to `graphite` or `paper` from `UiStore.tweaks().theme`. The pinned palettes are the ADE's values. |
| `app-session-changes` | ADE-02, ADE-08, App-01 | Styled with the chat's `--oc-*` tokens and raw 12/13px fonts and paddings. A deleted file's dot was red, but the spec says deleted reads as `--ink-3` with a strikethrough. The bar had a ghost **Back** button and a 14px count chip. | ADE tokens throughout: `--fs-badge`, `--sp-*`, `--tree-row-h`, and `--vcs-added`, `--vcs-modified` and `--vcs-deleted` (deleted gets the strikethrough). The bar is a panel-ground toolbar like the deck's, with an outline **Back to chat**, `.chip-sm` and a skeleton while reading. |
| `app-harness-chat-panel` bar | App-01 | `var(--mono)` and `var(--err, #e5484d)` are undefined. 14px chips. The `swap` icon is not in the ADE-08 icon set. | `--font-mono` and `--sem-del`; `.chip-sm`; a panel-ground 34px bar at `--fs-badge`; `chevronD`; **Changes** is outline. |
| `app-harness-session-picker` | ADE-01, ADE-05 | Session-row hover used the accent tint (`--ui-sel`), but the accent is only for focus, selection, indicators, primary fill and meters. `var(--ease-out, …)` and `var(--mono)` are undefined. Radius fallbacks were raw px. | Hover is `--panel-3` with a 120ms ease. The entrance uses the spec's `cubic-bezier(.2,.7,.2,1)` at 320ms. `--font-mono`, `--sem-del`, bare `--r-*`. |
| `app-cloud-machines`, `app-cloud-sign-in` | ADE-01, ADE-02 | Session hover was `--ui-sel`. Errors used `--st-blocked`, the agent-status vocabulary, not the error hue. | Hover is `--panel-3`. Errors use `--sem-del`. |
| `app-needs-you-pill` | App-04 | The count chip was a 14px chrome chip. Hint, title and age used the base size, where the artboard has 12/13. Row hover used the accent tint on an elevated surface. Raw fallbacks (`var(--elev, var(--panel))`, `12px`). | `.chip-sm`. Who at `--fs-meta` with the name medium; what, hint and age at `--fs-badge`. Hover is `--elev-hover`. Bare tokens. |
| Deck terminal (`terminal.service`) | App-10 | Paper was detected as `data-theme="light"`, but the attribute is `orrery-light`, so an external agent's terminal drew the dark ANSI ramp on the Paper ground. | Checks `orrery-light`. |
| Boot splash (`loading.component`) | ADE-07, App-10 | `:host-context([data-theme='light'])` never matched, so the Paper retune of the brand triad and halo was dead. | `[data-theme='orrery-light']`. |
| `app-update-banner`, `app-update-toast` | ADE-05, ADE-12 | Entrance on `cubic-bezier(.2,.8,.2,1)` (the toast at 400ms) and a 13px radius. | The spec's easing at 320ms; `--r-lg`. |
| Settings → Keymap, Orrery Cloud | App-06, ADE-10 | Layout, order and states match. The ADE-10 key table is served by the registry. | none |

## Left out of `ade/`

- ~~`@getorrery/chat` asks kouji-ui for `kjVariant="primary"`~~ **Resolved
  (readiness entry 139).** kouji-ui's button variants are `default`,
  `destructive`, `outline`, `ghost`, `link`, `segmented`; consent **Allow
  once**, Send, form submit, the button node and the trust/choice defaults
  now ask for `default`. cloud/web dropped the `primary` variant it had
  registered to silence the warning.
- With `theme="inherit"`, `@getorrery/chat` derives `--oc-code-bg` from black.
  A host that inherits on a light theme gets a dark code ground. The ADE now
  pins the theme instead. The library fix is to inherit a host token.
- ~~In the deck, a harness session shows the deck header, then the toolbar,
  then the chat's own banner~~ **Resolved (readiness entry 139; decision: one
  header, per App-01).** The deck mounts `<orrery-chat [banner]="false">`;
  the deck header carries the banner's facts from `chatHead()` (status,
  where, elapsed, cost, ctx, harness, untrusted, link state, machine) and
  **Stop** sits beside the composer as in the artboard. The chat tab keeps
  the banner: its `hc-bar` is a toolbar (address, Changes, Switch), not a
  second header.
- **Elapsed from epoch** (found in the `after/` screenshots): the deck rail
  and header read "497745h 56m" for a session whose node reported
  `started_ms: 1`. `fmtSince` shows `—` for an unknown or implausible start;
  `fmtDur` reads days past 48 h. Resolved in entry 139.