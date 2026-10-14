# Plan 08 — Gap list: apps vs design templates

Read-only audit, 2026-10-14. Truth = `design/` (prototypes first, then the static artboards, then `design/system/*`).
Companion to [08-shared-design-system.md](08-shared-design-system.md). Nothing was changed in code.

Groups per screen: **(a)** solved by moving to `@orrery/styles` / `@orrery/ui` (neither app imports them yet) ·
**(b)** app markup / layout change · **(c)** missing behaviour.

## Legend

| Alias | Path |
|---|---|
| T00 | `design/App-00-Agent-mode-prototype.dc.html` (Agent + IDE mode, playable) |
| T01 / T02 | `design/App-01-Agent-mode.dc.html` / `App-02-IDE-mode.dc.html` |
| T03 … T10 | `design/App-03-Search-Everywhere`, `-04-Needs-you`, `-05-Extensions`, `-06-Settings`, `-08-Dev-console`, `-09-Feedback`, `-10-Light-theme` (`.dc.html`) |
| C00 / P00 | `design/CloudApp-00-Prototype.dc.html` / `PhoneApp-00-Prototype.dc.html` |
| L01 | `design/Landing-01-Home.dc.html` |
| SYS | `design/system/` (`tokens.css`, `components.css`, `layout.css`, `README.md`) |
| `ade/` | `ade/src/app/` |
| `cw/` | `cloud/web/src/app/` |
| `chat/` | `harness/clients/chat-angular/src/lib/` (`@orrery/chat`, drawn in both apps) |

Template-side conflicts (the template must change, not the app) are marked **[TEMPLATE]**.

## Cross-cutting (a): moving to `@orrery/styles` / `@orrery/ui`

- [x] ADE keeps its own 3,153-line token + override sheet; tokens missing there: `--well`, `--term-*`, `--syn-*`, `--add/del/attn/change/live-fill/line`, `--r-xl`, `--dur*`/`--ease*`, `--z-*`, `--st-online/offline` — template: SYS/tokens.css — app: `ade/src/styles.css:1-425` — fix: import `@orrery/styles/index.css`, delete the local `:root` blocks, keep only app layout
- [x] Cloud keeps `tokens.css` (362) + `styles.css` (1,025) with its own `.kj-dialog` / palette / sheet overrides; missing `--vcs-untracked/ignored`, `--syn-*`, `--term-*`, `--dur*`, `--z-*`, brand/boot tokens — template: SYS/tokens.css, SYS/README.md "Tokens" — app: `cloud/web/src/tokens.css`, `cloud/web/src/styles.css:368` — fix: same import, delete `tokens.css` and the dialog/palette overrides — done: `@orrery/styles` loaded, `tokens.css` deleted, `styles.css` layout only (one marked kj exception: the card radios, until `@orrery/ui` has a choice card) — card-radio exception gone too: Run on and sizes are `orr-choices` (card), Theme on the phone is `orr-seg block size=tap`
- [x] `@orrery/chat` carries a third copy of the tokens (`--oc-*`) and derives its code ground from black under `theme="inherit"` — template: SYS/tokens.css `--well`, `--code-add-ink` — app: `chat/tokens.ts:18-45` — fix: read the shared variables (`--well` as code ground), drop `TOKENS_CSS`, remove the `theme` pin both apps pass — chat side done (no `--oc-*`, `--well` code ground, `TOKENS_CSS` type/motion only); Cloud pin removed; ADE pin left to the ADE stream — ADE pin removed: `orrery-chat` and the rail inherit the page theme (`data-theme` graphite / paper); no `--oc-*` left anywhere
- [x] Two icon sets (`ade/src/app/shared/icon.component.ts`, `cw/ui/icons.ts` + kouji `kjIcon`) and a third in `ui/angular/src/lib/icon` — template: SYS/README.md "Icon names" — app: `ade/shared/icon.component.ts:138`, `cw/ui/icons.ts` — fix: `<orr-icon>` / `@orrery/ui` icon only — ADE and Cloud draw `orr-icon` only (no app icon component, no lucide); kouji's built-in glyphs are mapped to the same set in `app.config.ts`
 — **ADE done (orr-icon only, lucide dropped)**
- [x] Dot, status pill, mark, chip, kbd, badge, seg, tabs, menu, tooltip, toast, empty, skeleton are re-skinned kouji components per app — template: SYS/components.css `.o-dot .o-pill .o-chip .o-kbd .o-badge .o-seg .o-tabs` — app: `ade/shared/status-dot.component.ts`, `ade/shared/status-pill.component.ts`, `cw/ui/dot.component.ts`, `cw/ui/mark.component.ts` — fix: one `@orrery/ui` implementation each — no per-app wrapper is left (`ade/shared` status/dot/pill, `cw/ui` dot/mark are gone); the raw `kj-*` are dressed once in `@orrery/styles` `kouji.css`, and neither app defines a `kj-*` rule
 — **ADE done**
- [x] Quiet shortcut hint (no border, no ground, mono 11, `--ink-3`) inside controls is not applied: ADE renders boxed `kj-kbd` chips in the search pill, palette rows, keymap — template: SYS/README.md "A shortcut inside a control" — app: `ade/top-bar/top-bar.component.ts:190-194`, `ade/modals/settings-modal.component.ts:608` — fix: `orr-kbd` (context rule) / `inline`
- [x] VCS letter vocabulary is only A / M / D / R in `app-state-badge`; C, U, `?`, `!` fall through to "modified" — template: SYS/components.css:725-731 `.o-state` — app: `ade/shared/git/state-badge.component.ts:26-39` — fix: use `.o-state[data-state]` (A M D R C U ? !)
- [x] Syntax highlighting: no `OrrSyntax` use outside Monaco; diffs and code in `@orrery/chat`, Cloud and the Agent-mode changes view are plain mono — template: SYS/README.md "Syntax", `.tk-*` — app: `chat/transcript-item.component.ts:161-166`, `ade/harness-chat/session-changes.component.ts:157-171` — fix: `orr-diff` / `orr-code` (lang from file name) in the shared edit card — the ADE Agent-mode changes view is done too (`app-deck-changes` → `orr-changes-panel` / `orr-diff` / `orr-code`)
 — **ADE done: session-changes hands orr-diff lines; IDE diffs are Monaco with --syn-* rules** — chat and Cloud done (`orr-diff` in the edits card, the Cloud changes view and the pending `config.toml`); the ADE Agent-mode changes view is the ADE stream's
- [x] Diff ground is `--panel` in Monaco (editor + diff) and `--oc-code-bg` (graphite only) in the chat card; template diffs sit on the darker `--well` — template: T00 changes section `{background-color:var(--well)}`, SYS `--well` — app: `ade/workspace/monaco-loader.ts:75-77`, `chat/transcript-item.component.ts:161` — fix: `editor.background` / diff ground = `--well`; Paper keeps `--well` bright (e9e9e9)
 — **ADE done: Monaco editor + diff on --well** — chat card and Cloud on `--well` (`.o-diff` ground is `--well` now); Monaco is the ADE stream's
- [x] Dialog shell: ADE builds each modal from `kj-dialog-shell` + `.pane-head` + hand CSS; Cloud has `.ns-head`/`.d-close`; template is `.o-dialog` (`__head __title __sub __ico __body __foot __close`, sizes sm 480 / md 600 / lg 880 / xl 1200, radius `--r-xl`) — template: SYS/components.css:180-188 — app: `ade/modals/*.ts`, `cw/shell/new-session.component.ts:55` — fix: `orr-dialog` everywhere (close far right, centred, no Esc kbd by construction) — ADE and Cloud modals are `orr-dialog-shell` (the unsaved-changes guards too, size sm); `.ns-head` / `.d-close` are gone. The two-pane Settings and Extensions dialogs keep their nav column inside `.o-dialog` markup (the shell has no nav slot)
 — **ADE done**
- [x] Settings rows: ADE `app-set-row` and Cloud `.p-row` / `.set-card` re-implement `.o-set-row` / `.o-set-group` — template: SYS/README.md "Settings" — app: `ade/modals/settings-modal.component.ts`, `cw/pages/settings.page.ts` — fix: `orr-row` / `orr-set-group` — ADE `orr-row` / `orr-set-group`. Cloud's Settings page (desktop cards and phone list) is `orr-row` in `orr-set-group`; `.set-row` / `.p-row` settings CSS deleted
 — **ADE done**
- [x] File tree / changes list: three implementations (`diff-file-list`, `sc-file` list, chat rail `.change`, sidebar `file-tree`) — template: SYS `orr-filetree` (+`mode`) and `orr-diff` — app: `ade/workspace/git/diff-file-list.component.ts`, `ade/harness-chat/session-changes.component.ts:150`, `chat/session-rail.component.ts:90`, `ade/sidebar/files/file-tree.component.ts` — fix: one `orr-filetree` + `orr-diff` from `@orrery/ui` — ADE: every changed-file list is `orr-filetree`, now the chat-tab changes review too (`sc-file` is gone). The chat rail's "Live changes" rows stay: C00 draws them as compact `.o-state` rows, not a tree
 — **ADE done: every IDE changed-file list is orr-filetree**
- [x] Buttons: kouji variants (`default`, `quiet`, `danger`, `danger-soft`, `segmented`, `pill`, `field`, `attn`) map ad hoc; template is `.o-btn--{default,outline,ghost,destructive,danger,link,caption,caption-close}` (Inter 14/12/16, weight 400, primary 600, hover 1.06, press .96) — template: SYS/README.md "Buttons" — app: `ade/styles.css` kj-button block, `cw/styles.css` — fix: `orr-button`, one variant list — the variant list (`default outline ghost destructive danger danger-soft warning quiet toolbar link caption`) lives in `kouji.css`; no app carries a kj-button block
 — **ADE: top bar, sidebar, panes, dialogs on .o-btn / shared variants**
- [x] Theme names: ADE `orrery` / `orrery-light`, Cloud `data-theme`; template contract `[data-theme="graphite"|"paper"]` (old names still work) — template: SYS/README.md "Themes" — app: `ade/src/themes/*.css`, `cw/state/theme.ts` — fix: one attribute — ADE sets `data-theme` graphite / paper (`ui.store`, `index.html`, loading, terminal); Cloud already did

---

## ADE — Top bar (T00 header, T02, T04)

### (a) styles / ui
- [x] Search trigger: 26px outline, quiet `Ctrl K` hint, `r-sm` — template: T00#`o-search-trigger` — app: `ade/styles.css:1086`, `ade/top-bar/top-bar.component.ts:189` — fix: `.o-search-trigger` + `<orr-kbd>`
- [x] Face switch is `kj-tabs variant=pills .tabs-xs`; template `.o-seg` 22px, icon 12px + label, selected `--panel-3` + accent icon — template: T00#`o-seg label=Face` — app: `ade/top-bar/top-bar.component.ts:211` — fix: `orr-seg` with `orr-seg-opt icon`
- [x] Workspace controls: hand `.action-pill` (30px, 33/37px cells, `.pill-div`) — template: T00#`Workspace controls` `.o-btn-group` — app: `ade/styles.css:1096-1142` — fix: `orr-button-group` + ghost icon buttons
- [x] Version badge "v0.9.2 | DEV" (17px, 12% attn fill, 0.5 divider) — template: T00#version `o-badge--attn` — app: `ade/shared/version-badge.component.ts` — fix: `orr-badge tone=attn`
- [x] Window controls 36×43 `caption` / `caption-close` — template: T00 `o-btn--caption` — app: `ade/top-bar/window-controls.component.ts:30-57` — fix: `orr-button variant=caption(-close)`

### (b) markup / layout
- [x] Face labels read "Deck" / "Full IDE" (titles "Deck — every agent at a glance", "Full IDE — tabs, panes, tool windows") — template: T00#Face seg: "Agent" / "IDE", titles "Agent mode — the fleet, one thread, the verdict · ⌥D", "IDE mode — tabs, panes, tool windows · ⌥D" — app: `ade/top-bar/top-bar.component.ts:211-212` — fix: rename labels + titles
- [x] Agent-mode crumb says "Deck" with layers icon; template says "Agent mode" (accent 10.5px) then "9 agents · 6 need you" — template: T00#crumb — app: `ade/top-bar/top-bar.component.ts:72-78` — fix: text "Agent mode", counts as one line, drop the pill from the crumb
- [x] Search trigger shows the double-Shift chip (`Shift Shift`), title "Search Everywhere · Shift Shift" — template: T00#`o-search-trigger`: "Ctrl K", title "Search Everywhere · Ctrl K" — app: `ade/top-bar/top-bar.component.ts:343-346` — fix: label from the Ctrl K binding
- [x] Needs-you is a text pill "N need you" with pulsing dot, shown in the crumb (Agent) or left of Feedback (IDE); template is one ghost bell button, red 7px dot, title "Needs you · 6 pending · N", same place in both modes — template: T00#`Work the queue` — app: `ade/needs-you/needs-you-pill.component.ts:33-46`, `ade/top-bar/top-bar.component.ts:75,234` — fix: bell button + dot in the right cluster, panel hangs from it
- [x] Window controls lack "Hide to tray" (first cell) — template: T00#`Hide to tray` — app: `ade/top-bar/window-controls.component.ts:23` — fix: add the cell (tray command) — done: first cell, Rust `tray.rs` (tray icon, left click shows, menu Show / Quit) + `hide_to_tray`; close still quits
 — **open: needs a Rust tray icon (Tauri tray feature), not built**
- [x] Tab strip in IDE mode: template tabs `Orchestrator`, `Backlog 8` + agent tabs with status dot, project chip, close × — app has them; project-tab chip and "drag a tab onto another to tile them" hint are not in the template — template: T02#tabs — app: `ade/top-bar/top-bar.component.ts:186-190` — fix: drop the hint (or add to template)

### (c) behaviour
- [x] Ctrl K opens "Show All Commands"; Search Everywhere is double-Shift only. Template: Ctrl K = Search Everywhere — template: T03 row "Search Everywhere · Ctrl K" — app: `ade/commands/command-registry.service.ts:191-193` — fix: Ctrl K → search (keep Shift Shift and Ctrl+Shift+P for the palette)
- [x] Back / Forward history buttons (Ctrl+[ / Ctrl+]) missing — template: T00#`Back · Ctrl+[`, `Forward · Ctrl+]` — app: none (`top-bar.component.ts`) — fix: nav history service + `o-btn-group` pair
- [x] ⌥D (face toggle), ⌥C (changes), O (open file), E (expand) bindings absent — template: T00 titles — app: `ade/commands/command-registry.service.ts:203-219` — fix: register — **⌥C / E / O done** (`deck.changes` / `deck.expand` / `deck.openFile`, Agent mode only)
 — **ADE: Alt+D done; ⌥C / O / E belong to the Agent-mode changes UI (later task)**
- [x] Command labels use old names: "Switch to Full IDE" / "Switch to Deck", group "Deck", "Deck: Next Agent / Previous Agent / Next Blocked Agent / Open in Full IDE" — template: T00 names — app: `ade/commands/command-registry.service.ts:205,216-219` — fix: "Switch to IDE mode" / "Switch to Agent mode", group "Agent mode"

## ADE — Agent mode: rail (T00 `aside`, T01)

### (a)
- [x] Card: `.o-item` 42px, 251 wide, padding 4/10/4/8, 2px left status bar, hairline bottom, dot column 10px — template: T01#rail card — app: `ade/deck/deck.component.ts:167` — fix: `orr-list`/`orr-item` with `bar` — `.o-item` + 2px status bar, 42px, 10px dot column
- [x] Group header (12px/500 `--ink-2`, trailing hairline, sticky on `--bg`) — template: T00#`g.name` — app: `ade/deck/deck.component.ts:164` — fix: `orr-set-group`-style header from `@orrery/ui` — kept (already matched)

### (b)
- [x] Row 2 in the template is `model · ±counts` (mono 12); app adds machine icon, tool badge on row 1 and an elapsed column, drops provider glyph position (glyph sits right of the id in the template) — template: T00#card row 1 — app: `ade/deck/deck.component.ts:55-80` — fix: align row anatomy: id · host icon · provider glyph / model · +n −n — id · host icon (cpu / server, title) · provider glyph / model · +n −n; elapsed, machine name, files chip dropped
- [x] Spawn: accent `+ Spawn` full width 29px, hint `j / k walk · ⌥N next blocked` 10.5px — matches; hint prints "Alt N" on Windows, template shows ⌥N — template: T00#Spawn — app: `ade/deck/deck.component.ts:92,229` — fix: keep platform label but keep one format with the template ("Alt N" vs "⌥N" decision) — kept: the hint prints the platform label ("Alt N" on Windows, ⌥N on macOS), as the keys do
- [x] Empty state "No agents yet. Spawn one, or start a harness session." has no icon / `orr-empty` — template: SYS `orr-empty` — app: `ade/deck/deck.component.ts:84-89` — fix: `orr-empty` — `orr-empty icon=bot` + "New harness session" action

## ADE — Agent mode: header + toolbar (T00 `curA` strip, T01 header)

### (b)
- [x] Toolbar carries a duplicate "Full IDE" button (and "Open in Full IDE" inside the changes bar) next to the top-bar face switch — template: T00 toolbar has none (Open file · Commit · Push · PR · Changes N) — app: `ade/deck/deck.component.ts:130-133,138-140` — fix: delete both; mode switch lives only in the top bar
- [x] Toolbar has `Changes` only; template has Open file, Commit, Push, PR (text from state), Changes (with count), 22px, 12px text, ghost, active = `--panel-3` — template: T00#toolbar — app: `ade/deck/deck.component.ts:118-134` — fix: add the four buttons — Open file · Commit · Push · Changes N (22px outline sm, aria-pressed = panel-3). **PR not built: no PR path in the ADE (no `gh`, no backend command)**
- [x] Toolbar is right-aligned `justify-content:flex-end`; template pushes a spacer then the buttons (same visual) — ok; **but** agent pane actions (run / pause primary 26×24, Continue last session, Edit agent, Split) are absent from Agent mode — template: T00#IDE pane header (`runTitle`, `Edit agent`, `Continue last session`, `Split right/down`) [TEMPLATE: Agent toolbar in T00 has none either] — app: `ade/deck/deck.component.ts:118`, `ade/workspace/pane-node.component.ts:146-160` — fix: add run/pause (primary), Continue, Edit, Split (= open split in IDE) to the Agent toolbar and the template
- [x] Header strip: dot · label · `project · branch` · elapsed · cost · `ctx n%` · host chip; app header shows the right chips (`harness`, `untrusted`, `setup`, `at`) in mono chips; template is plain text 12px with a `local`/host badge `o-badge--neutral --square` — template: T00#`curA.label` — app: `ade/deck/deck.component.ts:101-117` — fix: match anatomy, `orr-badge` for host — plain 12px mono facts, `orr-badge neutral square mono` host; harness title / untrusted / link / setup as plain text

### (c)
- [x] Commit, Push, Open pull request dialogs (Commit on <branch>, Push, Open a pull request: Into / From / Title / Description / draft) do not exist in Agent mode; the app only has the IDE git action bar and no PR feature — template: T00 dialogs `Commit`, `Push`, `Open a pull request` — app: `ade/workspace/git-action-bar.component.ts`, no PR code (`ade/` grep) — fix: build the three dialogs, shared with IDE — Commit (message drafted from the task, checked files, `agent_commit`) and Push (origin, commits ahead, upstream always set by `git push -u`) in `workspace/git/git-dialogs.ts`, shared: IDE `git.commit` / `git.push` open them too. **Open a pull request: not built (no PR path)**. Harness sessions: disabled (no worktree the ADE manages)
- [x] "Open file" read-only browser dialog (`Open a file`, filter, file list with `.o-state`, read-only preview with line comments) missing — template: T00#`Open a file` o-dialog--lg — app: none — fix: build, reuse `orr-filetree` + `orr-code` — `app-open-file-dialog` (O, toolbar, worktree chip, bar's Open file): filter + `orr-filetree` flat (unchanged files carry no letter), changed file = whole `orr-diff` with line comments, other = `orr-code`. External agents only

## ADE — Agent mode: conversation (T00 chat, T01)

External agents (Claude Code, Codex, pi) render an xterm terminal in the detail pane; template draws one thread for every agent — **[TEMPLATE]** decide; harness sessions render `@orrery/chat`.

### (a)
- [x] Message bubbles, tool rows (19px `Name  cmd  tok  lines`), edits card header 31px, consent card, working line, composer — all re-drawn in `chat/` with `--oc-*` — template: T00#`it.isTool/isEdits/isConsent` — app: `chat/transcript-item.component.ts`, `chat/consent.component.ts`, `chat/chat.component.ts` — fix: `orr-message`, `orr-tool-call compact`, `orr-consent`, `orr-composer` — `@orrery/chat variant="agent"` (the ADE's headless chat) on shared classes: `.o-turn .o-who .o-bubble`, `.o-tool--row` + `.o-tool__dot`, `.o-edits` + `.o-filechip`, `.o-consent--flat`, `.o-composer--thread` (kj-prompt-input), working bubble

### (b)
- [x] Composer: textarea 36px + toolbar (attach, agent chip with provider glyph, model button with chevron, `tok · $ · ctx n%`, Stop, Send accent 27px); `chat/` uses `kj-prompt-input` + a footer line `✳ model · facts · mode` — template: T00#composer — app: `chat/chat.component.ts:222-253` — fix: `orr-composer` (`tools`, `meta` slots) — textarea 36 + bar (agent chip ✳ + harness name, model chip, `tok · $ · ctx n%`, Stop, Send 27); attach not drawn: see the attach item
- [x] Stop sits in the footer as an outline xs button; template: red-ink ghost `Stop` 27px left of an accent `Send` — template: T00#Stop/Send — app: `chat/chat.component.ts:257` — fix: same — red-ink outline Stop 27 left of accent Send 27 in the composer bar (`.o-stop`)
- [x] Consent labels: "Always" vs template "Always allow"; keys Y/A/N appear in Cloud prototype only — template: T00#`Always allow` — app: `chat/consent.component.ts:124` — fix: label "Always allow" (phone keeps "Always") — "Always allow" on web and ADE, "Always" on the phone; Agent mode shows no key hints (keys still answer)
- [x] Edits card: template shows file chips (`stripe.ts +34 −6`, …, `show all 5`) under "edited N files  +a −d   open changes →" — app shows the fold / "hide changes" only — template: T00#`it.isEdits` — app: `chat/transcript-item.component.ts:80` — fix: add chips row — first four files `name +a −d` (title = path), dashed `show all N`, head `open changes →`; with `changesView` they emit `openChanges(path)`, else fold the `orr-diff`s open

### (c)
- [x] Per-message actions: Copy; Edit-and-resend (user); Retry (agent) — template: T00#`Copy` `Edit and resend` `Retry` — app: `chat/transcript-item.component.ts` (none) — fix: add (intent events) — Copy / Edit and resend / Retry on every message (both looks), emitted as `messageAction`; Copy → clipboard, Edit puts the text back in the composer, Retry sends the turn's message again — replacing the turn in place needs `UserInput.branch` in `@orrery/client` submit, not there yet
- [x] Review card "Review · N comments in M file(s) — sent as one turn" with per-line input, overall note, `Send review to <agent>`, `Discard` — template: T00#`rv.has` — app: none in chat (IDE has `ade/workspace/review/send-review.component.ts`) — fix: surface the queue in the thread — left: no review queue reaches `@orrery/chat` (the queue is the ADE's `send-review`; Cloud has none) — surface it once the queue is a chat input — `@orrery/chat` takes the queue as `[review]` (`ChatReview`) and draws `orrery-review-card` above the composer: "Review · N comments in M files", "sent as one turn", an editable row per comment, overall note, `Send review to <agent>`, `Discard`; outputs `reviewEdit/Remove/Note/Send/Discard`. The ADE feeds it from the `ReviewStore` (`harness:<address>`, the same queue as the line comments) and sends one turn through `AgentReviewService`. No backend
- [x] Attach a file, model picker for the next turn — template: T00#`Attach a file`, `Model for the next turn` — app: none — fix: add — model: the chip runs the host's `/model` when its input offers it (static chip otherwise). Attach (harness decision 0050): the T00 link-glyph button opens the file picker in every look (agent, session, phone); files wait as `.o-filechip` chips (name, size, `×`), go as AG-UI content parts (`UserInput.parts`, `@orrery/client` `submit(text, parts)`), and show on the sent message; over 5 MB a file / 10 MB a message is said in place; the kernel resolves them (text inline, images where the model reads them, the rest refused in the thread). `orrery run --attach` for the CLI

## ADE — Agent mode: Changes (T00 `section Changes`, Expand dialog)

User ask: collapsed / column / column+diff / Expand dialog; tree/flat toggle shared with IDE mode; syntax-highlighted diffs on `--well`.

### (a)
- [x] Diff lines `.ln` gutter, `±` sign, add/del grounds `--code-add-bg/--code-del-bg` over `--well`, tokens per `OrrSyntax` — template: T00#`l.n l.sign tk.t` — app: `chat/transcript-item.component.ts:161-166` — fix: `orr-diff` — chat side: edits card and changes views draw `orr-diff` (gutter, sign, syntax, add/del grounds on `--well`)

### (b)
- [x] The changes view REPLACES the conversation ("Back to chat", Esc); template keeps the chat on the left and opens a right column — template: T00#`chOpen` — app: `ade/harness-chat/session-changes.component.ts:131-137`, `ade/deck/deck.component.ts:136-146` — fix: split the detail pane (chat | changes) — `app-deck-changes` column beside the chat / terminal
- [x] Column header: "Changes" micro caps, worktree chip (dot + name + chevron, "open any file"), wide toggle 19×19, Expand (E), Collapse — template: T00#`Changes` header — app: `session-changes.component.ts:131-142` has `Back to chat · Changes · count · +a −d · note` — fix: rebuild header
- [x] Collapsed state (header counter only; no pane) and column / wide states (`treeW`, `chatW`, `isWide`) — template: T00#`chOpen`, `isWide` — app: none (two states: chat or changes) — fix: three widths of one view, persisted — persisted (`orrery.deck.changes`), one state for every agent
- [x] Expand dialog (o-dialog--xl 1200): head `Review · <agent>`, buttons `File [` `File ]` `Change P` `Change N`, close; body = `orr-filetree` left, whole file right with all changes; foot legend `N/P next/previous change`, `]/[ file`, `click a line number to comment`, `Esc back to where you were` — template: T00#`Review changes` — app: none — fix: build with `orr-dialog size=xl`, `orr-filetree`, `orr-diff whole`
- [x] File list is a flat `.sc-file` list (RTL-truncated path, 6px dot); template uses `orr-filetree mode` (tree ↔ Tree / Flat pills) with `.o-state` letters and ± counts — template: T00#`orr-filetree mode` — app: `session-changes.component.ts:150-156,196-201` — fix: `orr-filetree`, `mode` bound to the one shared setting — `mode` = `ui.diffTreeMode` (shared with IDE mode)
- [x] Diff for external agents only fetched via `readDiff`; shows "No diff of …" copy; template shows the file's diff with the selected-file bar (`path · Expand · Open file`) — template: T00#`sf.path` — app: `session-changes.component.ts:160-171` — fix: add the bar — bar `path · Expand · Open file`; diffs read lazily (only the shown file and the review's next ones)

### (c)
- [x] Tree/flat toggle exists only in IDE (`ui.diffTreeMode`); Agent mode has none; template shares `agentTrees.listMode` — template: T00#`orr-filetree mode={{agentTrees.listMode}}` — app: `ade/workspace/git/diff-file-list.component.ts:102,255`, `ade/harness-chat/session-changes.component.ts` — fix: one setting read by both
- [x] Click a line number to comment ("Comment for <agent> on <where>", textarea, Cancel / Add to review, "in review" mark) — template: T00#`button.ln` — app: none in Agent mode (IDE: `review-comments.monaco.ts`) — fix: same queue, both modes — `ReviewStore` (same queue as IDE; harness sessions under `harness:<address>`, sent as one turn through the deck)
- [x] Keys: ⌥C open/close changes, E expand, `[` `]` files, `N` `P` changes, Esc back — template: T00 titles/legend — app: only Esc + j/k in `session-changes.component.ts:276-295` — fix: add — Esc closes the comment / dialog; a kouji dialog owns bare keys while open

## ADE — Needs you (T04)

### (a)
- [x] Panel card `--elev`, r 12, `--hair-2`; row actions `Allow` primary / `Deny` outline `sm` — template: T00 `Needs you` panel — app: `ade/needs-you/needs-you-pill.component.ts:75-80` — fix: `.o-popover`, `orr-button`

### (b)
- [x] Head: bell icon, "Needs you" caps, count, hint "answer in the conversation", close ghost icon (title "Close · Esc") — present; template list rows read "<agent> wants permission" / "is waiting on a decision" / "is ready for review" + what + age — present; verify row height / 3-line structure against T04 — template: T04 rows — app: `needs-you-pill.component.ts:57-68` — fix: pixel check only
- [x] The N key opens `peek` (a second, different queue UI) while the bell opens this panel — template: one panel — app: `ade/commands/command-registry.service.ts:194-198` — fix: N opens this panel

### (c)
- [x] Zero state: the pill and panel vanish at 0; template keeps the bell (title "Needs you · 0") — template: T00#bell — app: `needs-you-pill.component.ts:35` — fix: always render the bell

## ADE — IDE mode: sidebar (T02, T00 IDE)

### (a)
- [x] NavRow active = `--panel-3` + hair-2 ring + 2.5px `--ui-ind` bar; count chip — template: T02#Orchestrator/Backlog — app: `ade/sidebar/sidebar.component.ts:24-48,128-155` — fix: `orr-list bar`

### (b)
- [x] Filter placeholder "filter projects, agents…" vs template "filter agents…" — template: T00#`filter agents…` — app: `ade/sidebar/sidebar.component.ts:79` — fix: rename
- [x] Primary button reads "Agent" (bolt icon); template "Spawn" (plus icon, title "Spawn agent") — template: T02#Spawn — app: `ade/sidebar/sidebar.component.ts:96` — fix: rename + icon
- [x] Agent row is two lines with branch icon + `branch` text; template row 1: name · host chip · provider glyph · elapsed; row 2: branch · +n −n (no branch icon, no activity bar) — template: T02#agent row — app: `ade/sidebar/agent-row.component.ts:36-71` — fix: align anatomy, drop `.activity` strip
- [x] Project header counts "1!" attention chip + total + "+" per project; app shows `Projects` header with 3/5 badge — template: T02#`payments-service 1! 6` — app: `ade/sidebar/project-group.component.ts` — fix: pixel check

### (c)
- [x] File tree rows show a modified dot only; template shows `.o-state` letters with VCS colour (A M D R C U ? !) and dimmed struck-through D names — template: T00#`o-state state=modified` — app: `ade/sidebar/files/file-tree.component.ts:36,81` — fix: `.o-state` mark, coloured by `--vcs-*`
- [x] Row title copy "click: preview · double-click: pin · ⌥click: split" — present as tooltip? verify — app: `file-tree.component.ts` — fix: add if missing

## ADE — IDE mode: Orchestrator overview + Backlog (T02, T00)

- [x] Overview (Grid / Board / Graph / Timeline, stat blocks, card actions Pause / Answer / Merge / Resume / Start now / Open, Sleep) matches the template names — template: T02 — app: `ade/overview/*.ts` — fix: pixel pass only (b) — done: stat blocks mono 28/600 + 10.5 labels, h1 16/600, `orr-seg` switcher, Open ghost. **Sleep not built: no sleep action in the ADE**
- [x] Backlog: "New ticket", "All projects" filter, ticket cards r 12 / padding 12, "No agent yet — dispatch one" + Dispatch — template: T00#`article` — app: `ade/backlog/ticket-card.component.ts:89-95` — fix: confirm copy + radius (b) — done: copy and r12 / padding 12 were already right; nudge is a 26px button, New ticket opens the dialog
- [x] Ticket dialog "New ticket" (Title, Notes, Project; Cancel / Create ticket) — template: T00#`New ticket` — app: `ade/backlog/ticket-page.component.ts` (page, not dialog) — fix: add dialog path — done: `app-new-ticket-modal` (`orr-dialog-shell`), ticket page kept

## ADE — IDE mode: workspace panes (T00 `section Pane`)

- [x] Pane header matches: agent button, Terminal / Diff seg, file tabs, worktree folder, Edit agent, Continue last session, run/pause primary, split right / down, close — template: T00#Pane — app: `ade/workspace/pane-node.component.ts:100-160` (b: sizes 24px buttons, r 5) — fix: pixel pass; swap `kj-tabs` seg for `orr-seg --xs`
- [x] Diff + editor use `--panel` ground and Monaco `vs-dark/vs` tokens; template `--well` + `--syn-*` — (a) listed above
- [x] Terminal ground should be `--term-bg`, padding 10/14, column-reverse prompt `>` — template: T00#`Terminal ·` — app: `ade/workspace/terminal.component.ts` — fix: `--term-bg`

## ADE — IDE mode: tool window + status bar (T02, T00)

- [x] Tool window tabs "Git Graph / Branches / Local History", filter "Filter by message or sha…", Fetch / Update, "double-click a commit to open its diff", Local / Remotes / Snapshots — template: T00#`Tool window` — app: `ade/tool-window/*.ts` — fix: text pass (b)
- [x] Collapsed graph strip "agent/stripe-retry · 2 commits ahead of main · Ctrl+G expand graph" — template: T00#`Expand the commit graph` — app: `ade/tool-window/graph-strip.component.ts` — fix: copy pass
- [x] Status bar left: template `● 3 running · ● 1 need attention (button) · 3 projects · 9 agents · ~/.orchestra/worktrees`; app adds a `Git Graph` link and a `Tweaks` chip, hides "need attention" at 0 — template: T00#footer — app: `ade/status-bar/status-bar.component.ts:42-72,177-183` — fix: remove Tweaks/Git Graph from the bar (command-driven), keep counts
- [ ] Status bar right: template `tok·$ (selected agent) · orchestrator: healthy · LSP cluster · symbols indexing n/m + 3px bar · Logs · 206 MB · 1.96 GB · 17% · Dev [2] · v0.9.2 DEV`; app has total Claude cost (ccusage), lower-case `logs`, `agents n% · mem` + 30px bar — template: T00#footer right — app: `status-bar.component.ts:93-170` — fix: copy + content
 — **ADE: Logs, Orrery · agents memory · CPU, Dev pill done; total-cost readout kept (no per-agent tok·$ source)**
- [x] Missing "orchestrator: healthy" indicator — template: T00 `orchestrator: healthy` — app: none — fix: add
 — done: `orchestrator_health` (runtime table lock probe + job object) → `orchestrator: healthy | degraded | down` in the footer
- [x] Dev chip `Dev 2` outline xs — template: T00#`Dev console` — app: `status-bar.component.ts:184-199` — fix: `o-btn--outline --sm`

## ADE — Dialogs (T00 dialogs, T03, T05, T06, T08, T09)

User asks: header with close far right, vertically centred, no Esc kbd; primary buttons for main actions.

### (b) header / actions
- [x] Spawn agent: `pane-head` with icon + title, **no close button**; template has ghost `×` far right — template: T00#`Spawn agent` — app: `ade/modals/spawn-modal.component.ts:35-39` — fix: add close in head (`orr-dialog`)
- [x] Add project: no close — template: T00#`Add project` — app: `ade/modals/add-project-modal.component.ts:67-71` — fix: same
- [x] Edit agent: no close — template: T00#`Edit agent` — app: `ade/modals/edit-agent-modal.component.ts:40-44` — fix: same
- [x] Delete worktree: no close — template: (none; use dialog sm) — app: `ade/modals/delete-worktree-modal.component.ts:40` — fix: same
- [x] Unsaved-changes guard popovers (`.tcg-card`, `.cc-card`) are hand popovers; template implies `orr-dialog sm` — template: SYS dialog — app: `ade/top-bar/top-bar.component.ts:262`, `ade/workspace/pane-node.component.ts:230` — fix: `orr-dialog` — both are `orr-dialog-shell` sm (`app-unsaved-guard-dialog`, alertdialog): same copy, Discard · Cancel · Save
 — **ADE: tab-close guard is o-dialog sm; pane file-close guard in progress**
- [x] Feedback is a popover (`pane-btn` close at `margin-left:auto`); template is `o-dialog--sm` (520) with head `Feedback · 2 comments · 1 agent`, close, foot "Close — comments stay queued" — template: T09#`Feedback` — app: `ade/top-bar/review-chip.component.ts:60-115` — fix: `orr-dialog`
- [x] Dev console is a corner panel (`corner-panel dvcon`) with icon tabs and a `Copy` button; template is `o-dialog--lg` 880 with `.o-seg` (Perf · Agents n · Projects n · Resources n · Emits n), `live`, `Reset`, close — template: T08#`Dev console` — app: `ade/dev-tools/dev-panel.component.ts:80-94` — fix: `orr-dialog size=lg`, `orr-seg`

### Extensions (T05)
- [x] Nav has Grammars · Language servers · Updates; template adds **Library sources** and sub-title "Grammars, servers, sources" (app: "Grammars and servers") — template: T05#`Library sources` — app: `ade/extensions/extensions-modal.component.ts:41-44,91` — fix: add section + `libsrc.store` UI
- [x] Nav foot "7 running · 6 packs" ok; row actions Install (primary) / Update (primary) / Retry / Cancel / Restart now / Enabled switch / Uninstall — present
- [x] Progress "16 / 40 MB" + Cancel — done: `ext_cancel` aborts the download, removes the staging dir, row returns to Install

### Settings (T06 vs T00 vs app)
- [x] **[TEMPLATE]** T06 (App-06) lists 11 sections (Updates, Agent defaults, Editor & keymap, Memory & sleep, Per-project, Hosts, Autonomy, Permissions & safety, Notifications, Agent environment, Integrations); T00 and the real app have 6 (Updates, Agent defaults, Keymap, Orrery Cloud, Permissions & safety, Notifications) — template: T06 nav vs T00 settings dialog — app: `ade/modals/settings-modal.component.ts:155-161` — fix: rebuild T06 from the app's six sections
- [x] Agent defaults groups in the app: Worktrees (branch template + preview, root, auto-resume, autosave), Projects folder, AI cost & budget (cap, confirm above), Default agent (tool tiles, executable, model, reasoning effort, per-model $/Mtok) — T00 draws all of them, T06 draws none — template: T00 Settings — app: `settings-modal.component.ts:370-562` — fix: make T06 match; app side complete
- [x] Section order in T00: Release channel, Install policy, Version, Update available card, Diagnostics — present; per-row reset buttons ("Reset to default") — present (`app-set-row`)
- [x] Footer "Reset all to defaults · Changes apply instantly · Cancel · Done" — app footer `Cancel` + `Done` primary; confirm "Reset all" + "Changes apply instantly" text — app: `settings-modal.component.ts:740-747` — fix: add if missing

### Search Everywhere (T03)
- [x] Tabs Actions · Files · Symbols · Agents · Tickets · Git with counts; app adds a scope bar row and status row — template: T03 — app: `ade/commands/search-everywhere.component.ts:101-135` — fix: keep, add to template or fold scope into the header — tabs Actions · Files · Symbols · Agents · Tickets · Git with counts, the scope bar and status row are in T00 and the app
- [x] Placeholder "Search files, symbols, agents, tickets, actions, branches…" (T00) vs "Search actions, files, symbols, agents, tickets, refs…" (T03) **[TEMPLATE]** inconsistent; app uses the T00 string — fix: unify templates
- [x] Footer keys `↑↓ navigate · ⏎ open · ⇥ next tab · esc close` — app: `OverlayFooterComponent` (verify)

## ADE — Light theme (T10)
- [x] Paper tokens identical to SYS (`vs` syntax set, `--well` e9e9e9) — ADE has no `--syn-*`, `--well`; Monaco theme built from `--panel` — template: T10, SYS `[data-theme="paper"]` — app: `ade/src/themes/orrery-light.css` — fix: import shared Paper

---

## Cloud web — Shell (C00, `Cloud-03`)

### (a)
- [x] Top bar (44px: brand cell with "Cloud", crumbs, search pill, needs-you pill, action pill, avatar), sidebar 252, status bar 24 are re-implemented in `styles.css` — template: SYS `.o-app .o-topbar .o-sidebar .o-status` — app: `cw/shell/shell.component.ts:121-167`, `cloud/web/src/styles.css` — fix: `layout.css` classes — the desktop shell is `.o-app > .o-topbar .o-sidebar .o-main .o-status` (44 / 252 / 24, asserted in `e2e/shell-frame.spec.ts`); `styles.css` keeps only the brand cell, crumbs and sidebar padding
- [x] Search pill is `kjVariant=field` + `kj-kbd`; quiet hint per SYS — template: C00#`Search repos, sessions, machines · Ctrl K` — app: `cw/shell/shell.component.ts:156-158` — fix: `.o-search-trigger` / `orr-kbd` — `orr-search-pill`
- [x] Toasts, alerts, skeleton, breadcrumb, avatar use kouji defaults — template: SYS `orr-toast`, `orr-banner`, `orr-skeleton` — app: `cw/shell/shell.component.ts:20-30,283-295` — fix: shared components — `o-banner`, `orr-skeleton`, `orr-avatar`, plain crumbs; toasts are kouji.css-dressed `kj-toast`

### (b)
- [x] Palette shows the Esc badge (`kjEscBadge=true`) — template (user ask) none — app: `cw/shell/palette.component.ts:34` — fix: false; close = ghost `×` far right centred — Esc badge off; a close × needs a slot in `kj-command-palette` (kouji-ui)
- [x] Palette footer: `↑ ↓ move · Enter open · Ctrl N new session` — ok vs C00; header shows `Esc` text in C00 **[TEMPLATE]** (user ask says no Esc kbd in dialog headers) — fix: remove from template

## Cloud web — Sessions list + Session (C03–C06, P00)

### (a)
- [x] Session page draws `@orrery/chat` + `orrery-session-rail` + `cw-session-activity`: chat tokens are a third copy (above) — app: `cw/pages/session.page.ts:29-38` — fix: shared tokens, remove the `[theme]` pin — chat inherits the page theme

### (b)
- [x] Rail "Live changes · 4 files" rows: dot + path + `+n −n`; template same text but VCS letters via `.o-state`, path in mono, 'Streamed from the session's worktree…' note — template: C00#`Live changes · 4 files` — app: `chat/session-rail.component.ts:90-110` — fix: `.o-state` — `.o-state` letters
- [x] Activity card (metrics cells + log tail) has no template — **[TEMPLATE]** add to C00 / CloudApp-04 — app: `cw/ui/session-activity.component.ts` — fix: draw it

### (c)
- [x] Clicking a changed file in the rail does nothing in Cloud (`(openChange)` not handled; no diff/tree/expand); template "open changes →" opens the diff — template: C00#`open changes →` — app: `cw/pages/session.page.ts:34` — fix: same changes view as Agent mode (`orr-filetree` + `orr-diff`, syntax, `--well`) — "open changes →", an edits-card file or a rail file opens `orr-changes-panel` in place of the rail (list, list + syntax diff on `--well`, Expand); files from `changedFiles(state)`
- [x] Diff ground: `.diff-well` uses `--well` (good) but has no syntax colours — template: SYS Syntax — app: `cloud/web/src/styles.css:596` — fix: `orr-diff` — the pending `config.toml` change is `orr-diff nonum lang=toml`
- [x] Message Copy / Retry / Edit actions — as in Agent mode — same `messageAction` set as Agent mode

## Cloud web — Machines, Add machine, Extensions & agents, Settings (C01, C02, C07–C13)

### (b)
- [x] Machines: page head, `Connect a computer` (outline) + `Create an instance` (primary), table, detail aside (System / Size / Up / Latency / Node / Providers / Repos / Sessions / actions) — present (`cw/pages/machines.page.ts`) — fix: pixel pass vs C02 — pixel pass done
- [x] Extensions: sections Extensions · Agents · Providers · Permissions + pending-change aside "Save to <machine> / Discard / No unsaved changes" — present; "Install from a source" is an outline button that only copies a command (`copyInstall`) — template: C00#`Install from a source` — app: `cw/pages/extensions.page.ts:105` — fix: confirm intended action; Install-type main actions should be primary — **built: primary (`kjVariant="default"`); opens a source row, "Install on <machine>" queues `install_extension` and the node runs `orrery install <source>`; its output, error or success show in the page and the row lands in the list; offline machine / user layer → disabled with the reason written next to it (`e2e/install-extension.spec.ts`, `real-stack.spec.ts` step 7)** — **kept outline: C00 draws `orr-button variant="outline" icon="plus"` for it; no remote install path exists (the node reports extensions, the server has no install command), so it copies `orrery install <source>`; spec added**
- [x] Settings: Instances & billing, Relay, Notifications (phone and browser), Sign-in & paired screens, SSH keys, Account — present; extra SSH keys / Account blocks not in C00 **[TEMPLATE]** — app: `cw/pages/settings.page.ts:146-262` — fix: add to C13

### (c)
- [x] "Agent defaults" (default agent / model / reasoning effort / executable path, as in the ADE Settings) does not exist in Cloud; agents live under Extensions & agents, defaults nowhere — template: ADE Settings "Default agent" (T00) — app: `cw/pages/extensions.page.ts` — fix: add an Agent defaults group (config keys per decision 0003) or record that it stays ADE-only — question for user: add a Cloud "Agent defaults" group or keep it ADE-only — **done on the Agents tab: Default provider (`providers.default`) and Model (`providers.<id>.model`) in `orr-set-group`, through the pending change. Reasoning effort is now a real control: `providers.<id>.reasoning` (harness decision 0049: off · low · medium · high, or default), through the same pending change; a provider kind with no reasoning parameter shows the note in its place. Executable path stays ADE-only. Top-level `model` is not writable from Cloud (server keys need a section)**
- [x] Primary buttons: Machines "Add a machine" default ✓, "Create <instance>" default ✓, extensions Save default ✓; settings `Install` / `Turn on` / `Add a card` are outline — template: C00 primary for main action — app: `cw/pages/settings.page.ts:107,196,201` — fix: primary for the page's one main action — Notifications "Turn on" is the settings page's primary action

## Cloud web — Dialogs (C14, C15, close account)

- [x] New session dialog: head icon + title + sub + close far right — ok; footer `Ctrl Enter start` boxed kbd + Cancel (ghost) + Start (primary) — template: C00#`New session` — app: `cw/shell/new-session.component.ts:137-139` — fix: hint as quiet text; Cancel outline — `orr-dialog-shell`, quiet hint, Cancel outline; phone = bottom sheet of chips

## Phone (P00, `Phone-*`, `PhoneApp-*`)

### (a)
- [x] Tab bar, sheets, rows come from `cw/styles.css` `.tabbar .p-head .p-row` — template: SYS `orr-tabbar`, `orr-sheet`, `orr-item --tap` — app: `cw/shell/shell.component.ts:95-103`, `cw/shell/sheets.ts` — fix: shared components — tab bar `.o-tabbar`, sheets `orr-sheet-shell` done; rows still page classes (`.p-row`, `.s-row`) — rows are the shared `.o-item.o-item--tap` (sessions 64 / machines 56 only set their own density); tab bar `.o-tabbar`, sheets `orr-sheet-shell`

### (b)
- [x] Consent sheet: title "Run a command?" caps, `Allow once` / `Always` / `Deny` (danger-soft) full-width big — template: P00#`Run a command?` — app: `cw/shell/sheets.ts:30-44` — fix: pixel pass; Deny = outline destructive per SYS — `orr-sheet-shell`, tap `o-btn`s, Deny destructive

### (c)
- [x] Composer: P00 has `/` Commands outline button, input placeholder "Steer the agent…", `1 queued · The agent is working · Stop` bar — `Steer the agent` string not in the repo; commands button not found in `cw/` — template: P00#`Commands`, `Steer the agent…` — app: `chat/chat.component.ts` — fix: phone composer variant — `variant="phone"`: `/` Commands 44 outline, "Steer the agent…", Send 44, working bar `n queued · The agent is working · Stop`, `ctx · tok · $ · also in <machine>`
- [x] Commands sheet and New session sheet ("Run on" seg, "First message") — New session exists (`cw/shell/new-session.component.ts` bottom sheet); Commands sheet missing — fix: add — Commands sheet (`cw-commands-sheet`, `orr-sheet-shell`, 52 px rows) from the host's `/` commands; a pick fills the composer

## Landing

### (b)
- [x] `landing/next/index.html` is a different page from every landing artboard (L01 is the old "Every agent in orbit" page); no template for the platform landing (hero, How it works, Harness, ADE, Cloud, Self-host, Pricing, Security) — template: none — app: `landing/next/index.html` — fix: **[TEMPLATE]** design the platform landing from the live draft, then diff
- [x] Old names: heading "Deck", "Switch to the full IDE", figcaption "The Deck", alt text and image names `ade-deck-*.png`; "Agent mode" figure exists — app: `landing/next/index.html:448-456` — fix: "Agent mode rail", "IDE mode", rename images — "Agent mode rail", "Switch to IDE mode", alt + caption; images renamed `ade-agent-rail-*.png` (re-shoot is the next item)
- [x] Screenshots predate the shared design system (re-shoot after the ADE moves to `@orrery/styles`) — app: `landing/next/img/*.png` — fix: regenerate — re-shot 2026-10-14 on the shared system, same names and sizes: ADE from the browser dev server on the harness fixture, Cloud and phone from the mocked cloud web
- [x] `landing/index.html` (live) matches L01 text apart from title and `v0.4.0` placeholder — template: L01 `v0.24.9` — app: `landing/index.html` — fix: version injected by `version.js`; confirm placeholder replaced at load (c) — `.js-ver` is replaced at load by `version.js` (live tag, 6 h cache); the baked `v0.4.0` is only the fallback

---

## Templates to fix (not the apps)

- [x] T01 (App-01) still draws an "IDE mode" button in the Agent header and sits on pre-system inline styles; T00 is the truth — fix: regenerate T01 from T00 or delete
- [x] T05 title attribute reads "Search Everywhere · Shift Shift" while the pill says "Ctrl K" (also T04) — fix: "Ctrl K"
- [x] T06 settings nav (11 sections) vs the real app (6) — rebuild from the app
- [x] T03 vs T00 search placeholder differ
- [x] No template for: platform landing. (Done: Agent-mode agent actions, Cloud session activity card, Cloud SSH keys / Account, Library sources rows.)
