# Orrery Cloud web: design audit (2026-10-13)

This audits the readiness §4 row "Every screen of `CloudApp-00-Prototype` built on kouji-ui,
graphite + paper". Every page, sheet and component in `cloud/web/src/app` was
checked against:

- `design/cloud/index` (desktop), mounted as CloudApp-01…15;
- `design/phone/index`, mounted as PhoneApp-01…15;
- the Cloud-01…03 and Phone-01 specs;
- the generator that drew them: `design/tools/cloud/cloud-page.mjs` (retired 2026-11-10; the prototype is now `ds-cloud-prototype` in `design/design-system/components/bundle.js`),
  `phone-page.mjs`, `cloud-logic.js` and `phone-logic.js`, with `lib.mjs`
  for the palette.

The method is the same as `harness/clients/ade/design-audit.md`.

**Phase 1 (this file).** The source was read against the generator. Nothing
has been rendered or changed yet, because a release-gate sweep was running in
`cloud/web`.

**Phase 2.** Apply the fixes on kouji-ui, build, and run the specs that cover
the touched pages. Then capture Graphite and Paper screenshots, desktop and
390 px, into the scratchpad folder `web-design-audit/` (subfolders
`artboards/`, `before/` and `after/`).

## Inventory

| Piece | File | Artboard | kouji-ui in use | Hand-rolled |
|---|---|---|---|---|
| Shell: top bar, sidebar, status bar | `shell/shell.component.ts` | CloudApp-01 (Cloud-03) | kj-button (field, attn, pill, avatar, quiet), kj-kbd, kj-toast, kj-alert | crumbs, `nav-toggle` `<button>`, avatar (a button variant) |
| Phone chrome: header, tab bar, boot, push banner | `shell/shell.component.ts` (phone branch) | PhoneApp-01/02/03 | none | `.p-icon` buttons, `.p-avatar`, tab bar, boot progress bar |
| Machines, machine detail | `pages/machines.page.ts` | CloudApp-01/02, PhoneApp-12/13 | kj-button, kj-confirm-popup | `.skeleton` with an inline `height`, `.state-card`, `.btn-look`, SSH `<input type=checkbox>` |
| Sessions list (desktop `/sessions`, phone Home) | `pages/home.page.ts` | PhoneApp-02 (no desktop artboard) | kj-button | `.state-card`, `.btn-look`, `.s-row.skeleton` |
| Session, rail, activity | `pages/session.page.ts`, `ui/session-activity.component.ts` | CloudApp-03…06, PhoneApp-05…09/15 | `@getorrery/chat` (orrery-chat, orrery-session-rail), kj-button | `.session-status` |
| Consent, session-info and commands sheets | `shell/sheets.ts` | PhoneApp-04/07/09/10 | kj-sheet, kj-button | none |
| Extensions, agents, providers, permissions | `pages/extensions.page.ts` | CloudApp-07…10 | kj-tabs, kj-select, kj-toggle, kj-password-input, kj-button | `.cw-field` inputs, `.skeleton` with an inline `height`, tabs used as a value picker |
| Add machine, provisioning | `pages/add-machine.page.ts` | CloudApp-11/12 | kj-button | `.cw-field` inputs, size cards as `<button role=radio>`, `<input type=checkbox>` |
| Settings (account, legal, close account) | `pages/settings.page.ts`, `shell/close-account.component.ts` | CloudApp-13, PhoneApp-14 | kj-toggle, kj-select, kj-tabs (theme), kj-dialog, kj-button | `<input type=time>`, `.cw-field` |
| Palette | `shell/palette.component.ts` | CloudApp-14 | kj-command-palette, kj-kbd | none |
| New session | `shell/new-session.component.ts` | CloudApp-15, PhoneApp-11 | kj-dialog, kj-select, kj-textarea, kj-kbd | repo `<input list>` + `<datalist>`, "Run on" `<button role=radio>` |
| Sign-in, pair | `pages/sign-in.page.ts`, `pages/pair.page.ts` | none (Cloud-02 "Pairing a machine or a client") | kj-button | `.cw-field`, `.code-field` |
| Offline notice | shell `offlineTpl` | none (decision log 103) | kj-alert | none |
| Legal footer | sign-in `.auth-legal`, Settings → Account | none | none | links only; fine |
| Status dot, mark | `ui/dot.component.ts`, `ui/mark.component.ts` | Cloud-01 §02, Main | none | not in kouji-ui; fine |

**Tokens.** `tokens.css` is the ADE's layer, verbatim. Only one token in
`src/` is used without a definition: `--bg-2`, in `.session-status`.

Raw hex appears outside `tokens.css` in these places:

- `--well`: `#0d0e10`, plus an invented `#f7f7f7` for Paper;
- the switch thumb: `#ffffff`;
- the claude mark: `rgba(217,138,91,…)`;
- `theme.ts`'s `theme-color`: `#17181a` and `#e8e8e8`;
- the mark's gradient. It is the brand and stays.

`styles.css` has **248 raw px** font-size, padding, gap and radius values.
Most equal a token (for example 12px is `--fs-badge` and 16px is `--sp-7`),
but as raw px they skip density and `--fs-scale`.

These sizes have no token at all:

- 11px: price, instance tag, avatar, kbd, metrics;
- 11.5px: the activity log;
- 12.5px: the diff;
- 13.5px: the consent command;
- 15px: every phone row, the big button, the palette input;
- 17px: the phone title;
- 15px: the dialog and sheet radius.

**Button variants.** `app.config.ts` registers eight custom variants on top
of kouji's. Three overlap with kouji: `quiet` duplicates `ghost`, `danger`
duplicates `destructive`, and `avatar` stands in for `kj-avatar`.

## Findings: shell, machines, sessions, overlays

| Component | Artboard | Mismatch | Fix |
|---|---|---|---|
| **`orrery-chat`, `orrery-session-rail`** (session page) | CloudApp-03…06, PhoneApp-05…08, Paper | Both are mounted with the default `theme="inherit"`. That sets `--oc-code-bg` to `color-mix(panel, black 30%)`, so Paper draws the consent command, code blocks and diffs on a dark grey ground. The ADE fixed the same bug in entry 137. | Pass `[theme]` (`graphite` or `paper`, with `system` resolved) from `ThemeService` to both, as the ADE does. |
| `.session-status` | CloudApp-03 | `var(--bg-2, transparent)` is undefined. Padding `6px 20px` and `gap: 8px` are raw. | `--panel-2`, the artboard's session-bar ground. Padding and gap use `--sp-3`, `--sp-8` and `--sp-4`. |
| `--well` | CloudApp-07, -11; PhoneApp-04 | Raw hex in `styles.css`. Paper's `#f7f7f7` differs from `@getorrery/chat` Paper's `#e9e9e9`, so the diff well and the chat's command block are different greys. | Move `--well` into `tokens.css`, next to `--code-*`, for both themes. Set it equal to the chat's `--oc-code-bg`: `#0d0e10` and `#e9e9e9`. |
| Top bar | CloudApp-01 (Cloud-03) | Layout, order and heights match: 44 / 252 / 24, search 26, needs pill, action pill 30, avatar 28. The breadcrumb is hand-rolled spans. `.nav-toggle` is a raw `<button>` with `display: none` at every width, and `navOpen` / `.nav-open` have no CSS, so the toggle is dead code. The avatar is an `avatar` button variant at a raw 11px. | Delete `nav-toggle`, `navOpen` and `[class.nav-open]`. Rebuild the breadcrumb as `nav[kj-breadcrumb]` (item, current, separator) at `--fs-meta`. Make the avatar a `kj-avatar` (28, `--panel-3`, `--hair-2`) inside the `routerLink`, and drop the `avatar` variant. |
| Sidebar | CloudApp-01 | Matches: nav rows 7/9 with a 2.5px indicator, eyebrows, 12px mono repo heads, session rows 6/10/7. The instance price is a raw 11px. The dot is `aria-hidden`, and online or needs-you machines have no state text, so state is shown by colour alone. | Price uses `--fs-micro` mono. Add an `sr-only` state word beside the dot. |
| Status bar | CloudApp-01 | Matches: 24px tall, 12px type, 7px live dot, mono figures. | none |
| Machines loading | CloudApp-01, ADE-08 | `.cw-card.skeleton` has an inline `style="height: 236px"` (the `styles.css` header says no inline styles) and no `aria-label`. | Three `.cw-card`s of `kj-skeleton` blocks (name line, kv lines, action row) with `aria-busy` and `aria-label="Loading machines"`. Delete the `.skeleton` recipe. |
| Machines and Sessions error | ADE-08 | A hand-rolled `.state-card` with a bold title, the error text, and **Try again**. | `kj-alert kjVariant="destructive" kjSize="sm"`, with **Try again** in `kj-alert-actions`. |
| Machines and Sessions empty | ADE-08 "Loading & empty" | A bold title plus a paragraph in a card. The spec allows one `--ink-3` line and at most one action. The ADE got the same fix. | One line and one action: **Add a machine** for machines, **New session** for sessions. |
| Needs-you banner (desktop) and needs card (phone) | CloudApp-01, PhoneApp-02 | **Review** is a `.btn-look` span drawn as a button inside the link. That is a hand-rolled button with raw 29/44px heights and 15px type. | The row becomes a `div` with a `routerLink` text area and a real `kj-button kjVariant="default"` **Review** (`.full.big` on the phone). Delete `.btn-look`. |
| Sessions table | CloudApp-01 | The column header is "Repo" and shows the repo only. The artboard has "Repo · branch". | Header "Repo · branch". The cell shows `repo · branch` when the summary has a branch. |
| Machine detail | CloudApp-02 | Order and width (340) match. **Destroy** (`danger-soft`) matches the artboard's `B.danger` recipe. The SSH pick per key is a native checkbox. `.d-session .small` and `.d-session-metrics` are a raw 11px. | Replace the checkbox with `kj-checkbox`. The 11px values become `--fs-micro`. |
| Desktop `/sessions` | none (the prototype's **Sessions** opens the first session) | The desktop reuses the phone list: 64px rows, 15px type, and 16px `.p-eyebrow` gutters under a page head whose gutter is 28px. | At desktop width, use the Machines table recipe (`.table-card` / `.tc-row`, 30px rows, 13px) with the desktop needs banner. The phone keeps `.s-row`. |
| Session activity | CloudApp-03 rail | `.act-log` is a raw 11.5px. Loading is the text "Reading what the node counted…". | `--fs-badge` mono. Loading becomes one `kj-skeleton` row of cells. |
| Palette | CloudApp-14 | Matches: 620 wide, top 90, 70px group column, footer kbds, Esc badge. The artboard also shows a close **X**. kouji's palette has none; Esc and the backdrop close it, which is acceptable. The input is a raw 15px. | The 15px input uses the Cloud size token `--fs-phone` (see the last row). |
| New session | CloudApp-15 | **Order:** the artboard puts **Repository / Agent** side by side (1.4fr / 1fr), then **Run on**, then **First message**. The app has Repository full width, Run on, Agent / Branch, then the message. The subtitle copy also differs. **Repository** is a native `<input list>` + `<datalist>`, which is unstyled and does not take the theme in Firefox. **Run on** is a set of `<button role=radio>` with no roving focus or arrow keys, so Tab stops on every machine. | Use the artboard order: Repository + Agent, Run on, then Branch (optional) and First message. Repository becomes `kj-combobox` (free text allowed). Run on becomes `kj-radio-group` with card-styled `kj-radio` (arrow keys, one tab stop). |
| Sign-in, pair | none (Cloud-02 "Pairing a machine or a client") | The card, brand and grid ground are consistent. The fields are native `.cw-field`. The code field is a raw 150px wide at `500 15px`. `.err-line` is not tied to its field. | `kj-field` + `kj-field-label` + `kj-input`, with errors in `kj-field-error` so `aria-describedby` is wired. The device code becomes `kj-input` mono at `--fw-medium` (or `kj-input-otp` if it takes the `XXXX-XXXX` shape). |
| Offline notice | none (decision log 103) | `kj-alert` (warning) on the panel is correct. The margin `10px 12px 0` is raw. | `--sp-5 --sp-6 0`. |
| Toasts, dialogs, sheets | CloudApp-00 toast, -15 modal, PhoneApp sheets | The recipes match: elev, `--hair-2`, radius 12/15, `rise` 320ms on the spec easing. The 15px radius and the paddings are raw. | `--r-xl: 15px` once in `styles.css :root`; paddings on `--sp-*`. |
| Button variants | ADE-08 | `quiet` and `danger` duplicate kouji's `ghost` and `destructive`. `avatar` is a component, not a variant. | `quiet` becomes `ghost` and `danger` becomes `destructive` (36 call sites). Drop `avatar`. Keep `danger-soft`, `field`, `attn`, `pill` and `warning`: the design draws them and kouji has no equivalent. |
| `.claude-mark`, switch thumb | CloudApp-08, -13 | `rgba(217,138,91,…)` is `--tool-claude` written out by hand. The thumb is `#ffffff` with an `rgba(0,0,0,.35)` shadow. | `color-mix(in oklch, var(--tool-claude), transparent 84% / 64%)`. The thumb uses `var(--on-solid)` and the shadow `--shadow-knob`. |
| `theme.ts` `theme-color` | PhoneApp-01 | Raw `#17181a` / `#e8e8e8`, duplicating `--panel`. | Read `--panel` from the computed style once the attribute is set. |
| Raw px in `styles.css` | all | 248 px values for font, padding, gap and radius. | A value that equals a token becomes that token (`--sp-*`, `--fs-*`, `--r-*`, `--ctl-h*`). Off-ramp sizes become a few named Cloud tokens in `styles.css :root`, each taken from the generator: `--fs-phone: 15px`, `--fs-phone-title: 17px`, `--fs-kbd: 11px`, `--r-xl: 15px`. `tokens.css` stays the ADE's. |

## Findings: extensions, add machine, settings

| Component | Artboard | Mismatch | Fix |
|---|---|---|---|
| Extensions loading | CloudApp-07, ADE-08 | A single `.cw-card.skeleton` block with an inline `style="height: 320px"`. | `kj-skeleton` rows inside `.list-card` with `aria-busy` and an `aria-label`. |
| Extensions search | CloudApp-07 | A native `<input class="cw-field search-field">`, 29px tall. | `kj-input` on the shared field recipe at `--fs-meta`. |
| "Install from a source" | CloudApp-07 | The button is disabled and explains itself in `title`. A disabled button never shows its `title` and cannot be focused. The artboard draws an enabled secondary button. | Wrap it in `kj-tooltip` ("Runs on the machine: `orrery install <source>`"), or enable it and open a popover with the command. |
| Extensions toolbar at 360 | CloudApp-07 (phone) | The search field and the nowrap button (about 150px) share one row, which squeezes the field to about 150px. | At ≤640, `.lc-toolbar` wraps and the button goes `.full` on its own row. |
| Agents empty | CloudApp-08 | `@for agentList()` has no `@empty`, so a machine without `[agents.*]` shows a blank grid. | Add one `--ink-3` line naming the hand-edit key `[agents.<name>]` in `config.toml`. |
| Agent and provider fields | CloudApp-08, -09 | Native `cw-field` inputs with hand-made labels. `.accent-border` is used on the non-key field. `--kj-password-input-height: 34px` is raw. | `kj-field` + `kj-field-label` + `kj-input`. The height becomes `--ctl-h-lg`. |
| Providers row at 360 | CloudApp-09 (phone) | `.prov-row` keeps the dot, text, **Remove** and **Configure** on one row, which leaves the text about 120px. `.prov-edit` has a raw 36px left pad. | At ≤640, wrap with the actions on a second, full-width line. The left pad becomes `--sp-7`. |
| Permissions | CloudApp-10 | The gap is 14; the artboard has 12. The seg option is about 20px tall; the artboard has 22. The ask / allow / deny and theme pickers are `kj-tabs` pills, which announce tab panels that do not exist. | `gap: var(--sp-6)`. Replace the tabs with `kj-button-group` (`segmented`, `kjPressed`) at `--ctl-h-sm`. |
| Pending diff | CloudApp-07 | `.diff-well` is a raw `12.5px/18px` (the artboard's value, but not a token). | `--fs-code` / `--lh-code` on the moved `--well`. |
| Add machine: size picker | CloudApp-11 | `<button role="radio">` cards with no arrow-key roving, so Tab stops on every card. | `kj-radio-group` with card-styled `kj-radio`, the same pattern as New session → Run on. |
| Add machine: sizes loading | CloudApp-11, ADE-08 | The text "Loading sizes…". | Three `kj-skeleton` size cards with `aria-busy`. |
| Add machine: fields | CloudApp-11 | The device code and name are native inputs. `.code-field` is a raw `150px` / `500 15px`. SSH picks are native checkboxes. | `kj-input`, `kj-checkbox`, `--fw-medium`, `--fs-phone`. |
| Add machine: card needed / errors | CloudApp-11 | A `kj-button` sits inline inside the `.err-line` text and breaks mid-sentence on narrow widths. While checking, the "Checking the code…" line repeats the loading button. | `kj-alert` (destructive, sm) with the action in `kj-alert-actions`. Drop the duplicate line. |
| Provisioning | CloudApp-12 | Steps, glyphs, colours and the done actions match. The failure state has no artboard. | none. The failure state is noted as not drawn. |
| Add machine at 360 | CloudApp-11 (phone) | `.breakdown` keeps 130px keys, which leaves about 170px for values. | At ≤640, use 110px keys or stack each key and value. |
| Settings card order | CloudApp-13 | The artboard order is Instances, Relay, Notifications, Sign-in & paired screens. The app puts SSH keys before Sign-in. | Instances, Relay, Notifications, Sign-in & paired screens, SSH keys, Account (full width). |
| Settings rows | CloudApp-13 | `.set-row` has a fixed `height: 44px`, which clips two-line rows. Paired-screen and SSH titles are 13px; the artboard has 14. The notification row gap is 10; the artboard has 12. | `min-height: 44px` plus block padding `--sp-3`. Those rows get `.tall` (`--fs-body`) with gap `--sp-6`. |
| Settings → Relay | CloudApp-13 | A 7px `.sdot`; the artboard has the 8px live dot. The card gap is 10; the artboard has 12. | Use `cw-dot` with the `online` / `offline` state; gap `--sp-6`. |
| Quiet hours, currency | CloudApp-13, PhoneApp-14 | A native `<input type=time>` draws OS chrome and ignores the theme in Firefox and Safari. Widths are a raw 110px. | `kj-time-picker` on the field recipe; one shared width token. |
| Settings on the phone | PhoneApp-14 | `.p-row` is 44 tall; the artboard has 52 for notify / quiet and 48 for instances. The instance price is 12px; the artboard has 13px mono accent. | `.p-row.tall` 52, the instance row 48, the price `--fs-meta`. |
| Close account | CloudApp-13 (new-session dialog recipe) | Reuses `.ns-*` correctly. The confirm field is a native input. `.ns-error` has its own `color-mix(… 92%)` tint. | `kj-input`. The `.ns-error` background becomes `--del-fill`. |
| kbd, switch recipes | CloudApp-07, -13 | `--kj-kbd-font-size: 11px` and `--kj-kbd-radius: 4px` are raw. | `--fs-kbd` and `--r-sm`. |

## Findings: phone

Rows already covered above are left out: skeletons, `--well`,
`.session-status`, the chat theme pin, and the needs card's **Review**.

| Component | Artboard | Mismatch | Fix |
|---|---|---|---|
| Phone type scale (`cw-shell.phone`, `.p-row`, `.s-row`, `.needs-card`, `.p-title h1`, `.tabbar a`, `.p-avatar`, `.big .kj-button`) | PhoneApp-00 (15 body, 17 title, 11 tab, 12 avatar) | Raw `15px`, `17px`, `11px` and `600 12px`, which ignore `--fs-scale`. | Add Cloud tokens in `styles.css :root`: `--fs-phone` (15), `--fs-phone-title` (17) and `--fs-phone-tab` (11), each `round(calc(Npx * var(--fs-scale)), .5px)`. The avatar uses `--fs-badge` at `--fw-strong`. |
| Touch target | PhoneApp-00 (`T = 44`) | 44 is raw px in `.p-icon`, `.tabbar a` and `.p-row`. | Add a `--tap: 44px` token and use it in all three. |
| Header buttons, avatar (`.p-icon`, `.p-avatar`) | PhoneApp-05/12/13 | Hand-rolled icon buttons and a hand-rolled avatar. | `kj-button kjVariant="ghost" kjSize="icon"` at `--tap` (with `routerLink`). The avatar is `kj-avatar` (32) in a 44px hit area. |
| `.p-state` | PhoneApp-13 | `margin-right: 4px`. The artboard has 10 when nothing follows. | `--sp-5` when nothing follows; `--sp-2` before the info button. |
| Tab bar | PhoneApp-02/12/14 | Layout, order, indicator and safe area match. The font is a raw 11px and the indicator uses `--accent`. | Use `--fs-phone-tab`, and `--ui-ind` for the indicator (the selection-indicator role). The bar stays hand-rolled because kouji-ui has no bottom nav. |
| Boot | PhoneApp-01 | `.boot-word` hardcodes `"Space Grotesk"` at 40px, though `--font-disp` exists. `.boot-bar` is a hand-rolled progress bar. The mark's stops are raw brand hex. | `var(--font-disp)` at a `--fs-boot: 40px` Cloud token. The bar becomes `kj-progress-bar` with the brand gradient fill. The mark uses `--brand-1…3` and `--brand-core`, so Paper retunes it. |
| Push banner | PhoneApp-03 | Layout matches. The radius is a raw 15px. Dismiss is 32px, under 44. `role="alert"` interrupts screen readers for a notice that isn't urgent. | `--r-xl`. Dismiss keeps a 32px look in a 44px hit area. Use `role="status"`. |
| Needs card text | PhoneApp-02 | The body is `.lh` at 13px; the artboard has 15/22. | `--fs-phone` with line-height 22. |
| Phone machines list | PhoneApp-12 | There is no loading or failed branch. `@empty` ("No machines yet…") also shows while loading and after a failure. | Skeleton rows while loading, `kj-alert` with **Try again** on failure, and the empty line only when `load() === 'ready'`. |
| Phone machine detail | PhoneApp-13 | The artboard's kv order is Size, Up, Latency, Node, Providers, Repos. The app shows Size, Price, Seen, Node, Providers, Repos, with no Up or Latency. The empty line is 13px with a 16px margin; the artboard has 14px and 8/16. | Size, Price (instances), Up, Latency (or Seen when they are not reported), Node, Providers, Repos. The empty line uses `--fs-body` with `--sp-4 --sp-7`. |
| Consent sheet header | PhoneApp-04/07 | The icon is `terminal`; the artboard has `shield`. The meta line is 12px with no age; the artboard has 13px and "· 40s ago". The mono rule-key line is missing. | `shield`; meta at `--fs-meta` with the age; add a `mono small faint` key line. |
| Consent sheet actions | PhoneApp-04 | **Always** does not name its scope (the artboard reads "Always allow `cargo test`"). Allow and Deny have icons the artboard does not draw. | Take the label from the prompt's always-scope. Drop the icons. |
| Sheet close buttons | PhoneApp-04/09/10 | `kjSize="icon"` forces 26×26. The artboard has 36, and the target is 44. | A phone rule gives `.sheet-body [data-size=icon]` the `--tap` hit area. |
| Sheet safe area | PhoneApp-04/09 | `.sheet-body` has a flat 24px bottom padding, so the last button sits under the iOS home indicator. | `padding-bottom: max(var(--sp-9), env(safe-area-inset-bottom))`. |
| Info sheet header | PhoneApp-09 | A "Session" eyebrow. The artboard has the dot and the session id at 17/600. | `cw-dot` and the id at `--fs-phone-title` / `--fw-strong`. State and id are passed in `InfoSheetData`. |
| Commands | PhoneApp-10 | The artboard draws a commands sheet. `@getorrery/chat` offers `/` commands through `kj-prompt-input`'s popup and has no sheet. | Check the popup at 390 in phase 2. If a sheet is needed, it belongs in `@getorrery/chat`, outside `cloud/web`. Record the finding. |
| New session on the phone | PhoneApp-11 | The desktop dialog, pinned to the bottom by a `:has(.new-session)` hack. The artboard is a sheet: grip, repo chips, Run-on pills, a 36px segmented agent picker, a 15/22 textarea and a 48px primary **Start session**. The app shows a datalist input, radio cards, `kj-select`, a branch field and a Ctrl Enter hint, which means nothing on a phone. | At phone width, open it through `KjSheetService` with a phone layout of the same form: `kj-radio-group` pills, a segmented agent picker, branch behind "optional", no kbd hint and a full-width big primary. Remove the `:has()` hack. |
| Close account on the phone | PhoneApp-14 (no artboard) | The same `:has(.close-account)` hack. | Open it through `KjSheetService` at phone width. |
| Settings rows on the phone | PhoneApp-14 | Notify rows are 44 (the artboard has 52) and instance rows 44 (48). The price is 12px; the artboard has 13 mono. The "This phone" and "Account" sections are additions backed by decisions. | `.p-row.toggle` 52, `.p-row.inst` 48, the price `--fs-meta`. "This phone" stays first because PWA push needs it. Record the order change. |
| Theme segmented | PhoneApp-14 | About 34px tall, set by padding. The artboard has 36. | A fixed 36. It moves to `kj-button-group` together with the permissions picker. |
| Phone gutters | PhoneApp-02 | The values match but are raw px (`.p-eyebrow` 18/16/8, `.s-row` 8/12/8/16, `.needs-card` 12/12/4). Landscape ignores the side safe areas. | `--sp-*` and `--page-x`, plus `padding-inline: max(var(--page-x), env(safe-area-inset-left))` on the header, list and tab bar. |

## Phase 2: what gets fixed

**In `cloud/web`, on kouji-ui:**

1. **Theme and tokens.** Pin `orrery-chat` and `orrery-session-rail` to the
   theme. Replace `--bg-2`. Move `--well` into `tokens.css`, matched to the
   chat.
2. **Raw values.** Every raw px becomes a `--sp-*`, `--fs-*`, `--r-*` or
   `--ctl-h*` token. These Cloud tokens go in `styles.css :root`:
   `--fs-phone`, `--fs-phone-title`, `--fs-phone-tab`, `--fs-kbd`,
   `--fs-boot`, `--r-xl`, `--tap`, `--shadow-knob`. Remove the raw hex
   (thumb, claude mark, `theme-color`, mark stops) and the inline styles.
3. **kouji-ui components:**
   - `kj-skeleton` for every loading state;
   - `kj-alert` for errors, and one-line empty states;
   - `kj-input` and `kj-field` for every `.cw-field`;
   - `kj-checkbox` for SSH;
   - `kj-time-picker` for quiet hours;
   - `kj-combobox` for the repository;
   - `kj-radio-group` for Run on and sizes;
   - `kj-button-group` (segmented) for ask/allow/deny and the theme;
   - `kj-avatar` and `kj-breadcrumb` in the top bar;
   - `kj-progress-bar` on the boot screen;
   - `kj-tooltip` on **Install**.
4. **Variants and dead code.** `quiet` becomes `ghost` and `danger` becomes
   `destructive`; drop `avatar`. Delete `.btn-look`, `.state-card`,
   `.skeleton` and the dead `nav-toggle`.
5. **Layout:**
   - New session in the artboard order;
   - Settings in the artboard card order;
   - the "Repo · branch" column;
   - desktop `/sessions` on the table recipe;
   - `.set-row` min-height;
   - phone rows at 52 and 48;
   - wrapping at 360 (extensions toolbar, providers, breakdown);
   - loading and failed states for the phone machines list;
   - the phone machine kv order;
   - the consent and info sheet headers;
   - sheet safe area and 44px targets;
   - New session and Close account as `kj-sheet` at phone width.

**Recorded, not changed:**

- The palette's close **X**: kouji-ui has none, and Esc closes the palette.
- The tab bar stays hand-rolled: kouji-ui has no bottom nav.
- The provisioning failure, sign-in and pair states have no artboard.
- A commands sheet, if one is needed, belongs in `@getorrery/chat`.

**Verification:**

- `pnpm -C cloud/web build`.
- Only the specs for the touched files: vitest, and
  `e2e/<file>.spec.ts --workers=2`.
- Graphite and Paper screenshots, desktop and 390, before and after.

## Second pass (same day, source re-read)

Every row above was re-checked against `cloud-page.mjs`, `phone-page.mjs`,
`cloud-logic.js` and the kouji-ui 0.9.4 export list; all hold. Two rows added:

| Component | Artboard | Mismatch | Fix |
|---|---|---|---|
| Machine detail → **Restart orrery node** | CloudApp-02 | The icon is `commit`; the artboard draws `relay`. | `kjIcon="relay"` (already in the icon set for the status bar). |
| `.ext-row.changed` | CloudApp-07 | The accent tint (`--ui-sel`) on a changed row is what `cloud-logic.js` draws (`rowBg: rgba(168,85,247,.12)`), although ADE-01 reserves the accent for focus, selection, indicators, primary and meters. | Keep it: the artboard asks for it, and "changed, unsaved" is a selection-like state. Recorded, not changed. |

Confirmed for phase 2: `ThemeService` already writes `data-orrery-theme`
(`graphite` / `paper`) on `body`, so the chat pin reads one signal.
`@getorrery/chat`'s Paper code ground is `#e9e9e9` (`lib/tokens.ts`), the value
`--well` takes.

## Phase 2: applied (2026-10-13)

Screenshots: scratchpad `web-design-audit/` → `before/`, `after/`. Each is
named `<theme>-<desk|phone>-<state>.png`: Graphite and Paper, 1440×908 and
390×844, with the e2e mock API. `capture.mts` takes them again.

### Fixed

**Theme**
- `orrery-chat` and `orrery-session-rail` take `[theme]` from
  `ThemeService.resolved()`, and so does the phone's info sheet. Paper's
  consent command and code blocks are now light (`paper-desk-03-session`).
- `--well` moved into `tokens.css` per theme, equal to the chat's code ground.
- `--bg-2` became `--panel-2`.
- `theme-color` is read from `--panel`.

**Tokens**
- The Cloud sizes live in `styles.css :root`: `--fs-tag` (11),
  `--fs-phone` (15), `--fs-phone-title` (17), `--fs-boot` (40),
  `--font-brand`, `--r-xl` (15), `--tap` (44) and `--shadow-knob`.
- 266 raw px font, gap, padding, margin and radius values became the token
  they equal.
- The px values left are widths and heights, borders, icon boxes (`.ico-*`),
  line heights, and the off-ramp gaps the generator draws (3, 5, 7, 9, 14,
  18, 22).
- Raw hex is gone from `styles.css`: the switch thumb, the claude mark and
  `--well`. The mark's own gradient is the brand and stays.

**kouji-ui**
- `kj-skeleton` replaces every loading state: machines, sessions (desktop and
  phone), extensions, sizes and phone machines.
- `kj-alert` (`error`, class `load-error`) replaces the load-error cards.
- Empty states are one `--ink-3` line plus one action.
- `[kjInput]` from `@kouji-ui/core` is on every native input. That gives
  kouji's form-control state, focus ring and `aria-invalid`, and keeps the
  ids and labels the specs use.
- `kj-checkbox` is used for the SSH picks.
- `kj-radio-group` / `kj-radio` replace "Run on" and the sizes. Each card is
  the radio: kouji's dot covers it invisibly, so there is one tab stop and
  arrow keys work.
- `kj-button-group` with `segmented` buttons and `aria-pressed` replaces the
  ask/allow/deny picker and the theme picker.
- The top bar uses `kj-breadcrumb` and `kj-avatar`; the phone header uses
  `kj-avatar`.
- The boot screen uses `kj-progress-bar`.
- **Install from a source** is enabled, with a `kj-tooltip`, and copies
  `orrery install <source>`.
- The `quiet` and `danger` variants became kouji's `ghost` and `destructive`
  (36 call sites). The `avatar` variant was dropped.
- `.state-card`, `.skeleton`, `nav-toggle`, `navOpen` and the inline
  `style=` heights were deleted.

**Layout**
- New session follows the artboard: Repository and Agent, then Run on, then
  Branch and First message. The copy matches CloudApp-15, and the phone
  hides the Ctrl Enter hint.
- Settings cards are in the artboard order (Sign-in before SSH keys).
- `.set-row` takes a min-height. Paired-screen and SSH rows are `.tall`.
- The relay status uses `cw-dot`.
- On the phone, toggle rows are 52 and instance rows 48, with the price at
  13px mono.
- The sessions table reads "Repo · branch".
- Desktop `/sessions` uses the table recipe plus the needs banner.
- Machine detail's restart icon is the artboard's `relay` glyph.
- The phone machines list has loading and failed branches.
- The phone machine kv order is Size, Price, Up, Latency (or Seen), Node,
  Providers, Repos.
- Consent sheet: the `shield` icon, 13px meta, and no icons on
  Allow or Deny.
- The info sheet header shows the dot and the session id at 17/600.
- Sheet close buttons are 44px targets, and the sheet bottom honours the
  safe area.
- The tab-bar indicator uses `--ui-ind`.
- The push banner has `role="status"`.
- At 360 px the extensions toolbar, provider rows and the price breakdown
  wrap.
- The permissions row gap is 12.
- Agents with none configured get an `@empty` line.
- `.ns-error` uses `--del-fill`.
- Found in the screenshots: the currency select overflowed its 110px cell,
  because kouji's select has `min-width: 192px`.

### Left, with the reason

- **Quiet-hours time inputs** stay native `type=time` with `[kjInput]`.
  `kj-time-picker` changes the control that `settings.spec` fills. It is a
  follow-up with a spec change.
- **Repository** stays an input with `<datalist>`. `kj-combobox` needs the
  free-text mode checked, and `new-session.spec` fills `#ns-repo`.
- **New session and Close account on the phone** stay a bottom-pinned dialog
  (the `:has()` rule). Moving them to `KjSheetService` with PhoneApp-11's
  chip layout is a larger change, and it is recorded rather than half-done.
- **The consent sheet's "Always allow `<scope>`" and its age** need data
  `@getorrery/chat` does not expose (`PromptView` has no rule key or asked-at).
- **The needs-you "Review"** stays a visual-only span, because a `<button>`
  inside the `<a>` would be invalid. It is now on tokens.
- **The palette has no close X** because kouji's palette has none; Esc and
  the backdrop close it.
- **The tab bar stays hand-rolled**, because kouji-ui has no bottom nav.
- **The phone commands sheet**, if one is needed, belongs in `@getorrery/chat`.

### Verified

- `pnpm -C cloud/web build` is clean (1.48 MB initial) and `pnpm typecheck`
  is clean.
- vitest: `consent-sheet`, `close-account` and `session-activity` pass,
  17/17.
- e2e (mocked, `--workers=2`): `create-instance`, `extension`,
  `new-session`, `offline`, `phone`, `provider`, `push`, `settings` and
  `sign-in` pass, 16/16. In `offline.spec` the error card is now found by
  `.load-error`.
- **Not run:** `real-stack.spec`. The host stopped it for low memory while it
  was compiling.
- Found in the `after/` shots and fixed before the final capture:
  - "Run on" card text overflowed (`min-width: 0`);
  - the `shield`/`relay` glyphs were missing from `ui/icons.ts`;
  - the currency select overflowed its cell.
