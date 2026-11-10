# Orrery design system

One set of tokens and `ds-` elements for the ADE, Cloud, the phone and the site. Define no token and redraw no component that exists here.

## Using it

Every page sits one level under `design/` and loads the installed copy, right after the `support.js` line:

```html
<script src="./support.js"></script>
<link rel="stylesheet" href="../ds/orrery/tokens.css">
<link rel="stylesheet" href="../ds/orrery/components/bundle.css">
<script src="../ds/orrery/components/bundle.js"></script>
```

- Put page code after those lines (`shared/store.js`, `shared/data.js`, …).
- Use an element as a tag (`<ds-button>`), or on a canvas page as `<x-import component-from-global-scope="Orrery.Button" variant="outline">`; the global is the namespace `Orrery` plus the PascalCase name.
- Put fonts (the only network allowed) in the artboard's `<helmet>`:

```html
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&amp;family=JetBrains+Mono:ital,wght@0,400;0,500;0,600;0,700;1,400&amp;family=Space+Grotesk:wght@400;500;600;700&amp;display=swap">
```

- Each card in `components/<Name>/` (README and preview) documents one element.

**Limits.**
- Elements are defined while the head parses, before the body: an element must not rely on its children being there when it first connects (watch them, as `static watchChildren` does).
- `window.OrrSyntax`, `window.OrrLogo` and `window.OrrSessions` are there at once, on every page.
- Every element is defined on every page (about 1.7 MB of script), even where the page uses none of it.
- Shadow roots adopt the shared `o-*` sheet, the reset and the element's own sheet, so an element never measures itself unstyled. Tokens reach inside; page CSS does not.
- The elements render imperatively (`render()`, `static focus`, `static watchChildren`, `attrChanged()`), not from signals.

## Visual foundations

**Colour.**
- Paint only with tokens; never write a raw colour.
- Use `--accent` as the only decorative hue: focus, selection and the primary fill (`--ui-fill` with text `--ui-on-fill`). Accent text and links are `--ui-ink` / `--ui-link`.
- Use `--ink` for primary text, `--ink-2` secondary, `--ink-3` labels and meta; `--ink-4` only for non-text and disabled; `--on-solid` on a solid fill.
- Use `--sem-add`, `--sem-del`, `--sem-attn`, `--sem-change`, `--sem-live` (and their `-fill` / `-line`) for meaning: added or success, removed or error, needs attention, changed, live.
- Use `--st-*` for agent and machine state; `--syn-*` for syntax; `--brand-*` only in the mark and boot.

**Typography.**
- `--font-ui` for interface text, `--font-mono` for code, paths, keys and meta, `--font-brand` for the wordmark and big headings, `--font-disp` for display (the interface family).
- Size with the roles first: `--fs-body` running text, `--fs-label` field labels, `--fs-meta` meta lines, `--fs-badge` badges and eyebrows, `--fs-micro` micro caps; then the scale (`--fs-4xs` … `--fs-display`, `--fs-code`).
- Weights: `--fw-normal` text, `--fw-medium` labels and buttons, `--fw-strong` titles.

**Spacing.**
- Space with `--sp-1..11` only: `--sp-2` icon to text, `--sp-3` inside a control, `--sp-4` between controls, `--sp-6` card padding, `--sp-7` between groups, `--sp-8` section padding, `--sp-11` page blocks.
- Size controls and rows with `--ctl-h-sm`, `--ctl-h`, `--ctl-h-lg`, `--row-h`, `--tree-row-h`, `--topbar-h`, `--statusbar-h`, and `--tap` for phone targets.
- Both scales follow `--density`.

**Radii.**
- `--r-sm` small controls, chips, keys; `--r-md` buttons, inputs, menus; `--r-lg` cards, panels; `--r-xl` dialogs, sheets; `--r-pill` pills, switches, dots.

**Motion.**
- `--dur-fast` hover and press; `--dur` state change; `--dur-enter` toast, sheet and dialog rise; `--dur-slow` progress and reveal; `--dur-pulse` the running dot.
- Ease with `--ease` (default), `--ease-out` (entrances), `--ease-in-out` (moves between two states).
- Start entrances from rest and let them take their time. `data-motion="off"` and reduced motion stop animation; no decorative loops in the app.

## Themes, density, motion

- `data-theme="graphite"` (default, also `:root`) or `data-theme="paper"` on any container. Old names
  `orrery` / `orrery-light` still work. A themed container sets its own `color`; give it `background: var(--bg)` (or a surface) yourself.
- `data-density="compact" | "comfy"` (regular is the default). `data-motion="off"` stops animation.

## Surface roles

| Role | Token |
|---|---|
| main content | `--bg` |
| topbar, sidebar, status bar, cards, dialogs, sheets | `--panel` |
| inputs, hovers, code in text | `--panel-2` |
| recessed rows, hovered rows | `--panel-3` |
| popovers, menus, toasts, tooltips | `--elev` (hover on it: `--elev-hover`) |
| code wells (commands, tool output) | `--well` |
| terminal ground | `--term-bg` |
| dialog | border `--hair-2`, radius `--r-xl`, `--shadow`, scrim `--scrim` |

## Tokens (tokens.css)

| Group | Names |
|---|---|
| Surfaces | `--bg --panel --panel-2 --panel-3 --elev --elev-hover --well --hair --hair-2 --bg-grid --scan --desk-1 --desk-2` |
| Ink | `--ink --ink-2 --ink-3 --ink-4` (`--ink-4` = non-text / disabled only), `--on-solid` |
| Accent (only decorative hue) | `--accent --accent-fill --accent-on --accent-ink --accent-rgb`; roles `--ui-ink --ui-fill --ui-on-fill --ui-ind --ui-sel --ui-sel-2 --ui-line --ui-focus --ui-ring --ui-meter --ui-link --glow` |
| Semantic | `--sem-add --sem-del --sem-attn --sem-change --sem-live`; fills/lines `--add-fill --add-line --del-fill --del-line --attn-fill --attn-line --change-fill --change-line --live-fill --live-line` |
| Vocabularies | `--st-{running,waiting,blocked,done,idle,online,offline}`, `--vcs-{added,modified,renamed,deleted,conflicted,untracked,ignored}`, `--log-{err,warn,info,sys}`, `--side-a --side-b`, `--code-add-bg --code-add-ink --code-del-bg --code-del-ink` |
| Identity | `--lane-1..7`, `--id-1..7`, `--tool-{claude,codex,cursor,gemini,pi}` |
| Brand (mark / boot only) | `--brand-1 --brand-2 --brand-3 --brand-core --brand-plate --boot-bg --boot-grid` |
| Terminal | `--term-bg --term-body --term-om-1..5 --term-om-v1..v3 --term-om-core --term-om-core2 --term-om-ring --term-om-glow --term-cell-w --term-cell-h` |
| Type | `--font-ui` (Inter) `--font-mono` (JetBrains Mono) `--font-disp` (= ui) `--font-brand` (Space Grotesk: wordmark, landing display) |
| Type ramp | `--fs-4xs 10.5 · 3xs 12 · 2xs 13 · xs 14 · sm 16 · md 18 · lg 20 · xl 28 · 2xl 32 · display 48`; Cloud/phone `--fs-tag 11 --fs-phone 15 --fs-phone-title 17 --fs-boot 40`; code `--fs-code 13 --lh-code 18` |
| Type roles | `--fs-body 14 --fs-label 14 --fs-meta 13 --fs-badge 12 --fs-micro 10.5`; `--fw-normal 400 --fw-medium 500 --fw-strong 600` |
| Space | `--sp-1..11` = 2 4 6 8 10 12 16 20 24 28 32 (× density); `--pad --page-x` |
| Heights | `--ctl-h-sm 22 --ctl-h 28 --ctl-h-lg 34 --row-h 30 --tree-row-h 21 --topbar-h 44 --statusbar-h 24 --tap 44 --phone-head-h 56` |
| Widths | `--sidebar-w 252 --right-w 312 --rail-w 54 --phone-w 390` |
| Radius | `--r-sm 5 --r-md 8 --r-lg 12 --r-xl 15 --r-pill` |
| Icons | `--ico-xs .75em --ico-sm .875em --ico-md 1em --ico-lg 1.125em --ico-xl 1.25em` |
| Motion | `--dur-fast 130ms --dur 200ms --dur-enter 320ms --dur-slow 600ms --dur-pulse 2200ms --ease --ease-out --ease-in-out` |
| Z | `--z-base --z-sticky --z-dropdown --z-sheet --z-dialog --z-palette --z-toast --z-tooltip` |
| Shadow | `--shadow --shadow-knob --scrim` |

## Base styles

Reset, body type (Inter 14 on `--bg`), headings, links (`--ui-link`), focus ring (`--ui-ring`), scrollbars,
selection, `code`, `kbd`, `pre`. Utilities: `.mono .tnum .trunc .sr-only .muted .faint .ink .ink2 .accent .ok .err .attn .live .eyebrow .meta .grow .push`.

## Layout classes

| Class | Use |
|---|---|
| `.o-app` | grid: `.o-topbar` across, `.o-sidebar` + `.o-main`, `.o-status` foot. Variants `--rail`, `--nosidebar`, `--right` (+ `.o-right`) |
| `.o-topbar` (`__title`, `__spacer`) | 44 high, `--panel` |
| `.o-sidebar` (`__head`, `__section`, `__label`, `__foot`) | `--panel`, hairline right |
| `.o-main` | `--bg`, scrolls |
| `.o-split` (`--v`, `__pane`, `__fixed`) | panes with hairline dividers |
| `.o-col .o-row (--wrap --between --end) .o-stack (--sm --lg) .o-grid` | flow; gap via `--gap`, grid columns via `--cols` |
| `.o-pad .o-container` | page padding / max-width 1120 |
| `.o-page` (`__head`, `__title`, `__body`, `__foot`, `--fluid`) | phone frame 390×844 |
| `.o-sheet-host` | positioning context so `.o-scrim` / `.o-sheet` stay inside a frame |
| `.o-page-head` (`--rule`) with `__eyebrow`, `__row`, `__title` (`--sm`, `--display`), `__sub`, `__meta`, `__actions` | page / artboard header: eyebrow, title, subtitle, meta row, actions |

## Component rules

- **Buttons**: Inter 14 (sm 12, lg 16),
  line-height and letter-spacing normal, weight 400; primary 600. Type is `!important` so a snapshot artboard's inline
  browser font never wins. Primary = `--ui-fill` / `--ui-on-fill`, hover brightness 1.06, press 0.96. Outline = transparent,
  `--hair`, `--ink-2`, hover `--hair-2`. Ghost = transparent, `--ink-2`, hover `--panel-3` + `--ink`. Destructive = red ink on
  transparent, hover a quiet red tint. Disabled 0.4. Pressed toggles = `--panel-3` + `--hair-2` ring, accent on the icon only.
- **A shortcut inside a control** (search pill, button, menu / palette item, chip, tab, input) is a quiet hint, never a second
  button: no border, no ground, mono 11, `--ink-3`, inside the control's height. It applies by context to `.o-kbd` /
  `ds-kbd`; force it anywhere with `.o-kbd--inline` / `<ds-kbd inline>`. Search pill:
  `<button class="o-search-trigger"><ds-icon name="search" size="sm"></ds-icon><span>Search</span><ds-kbd>Ctrl K</ds-kbd></button>`.
  Standalone keys (help sheets, palette footers) keep the boxed `.o-kbd`.
- **Settings**: `ds-set-group heading` (`.o-set-group` + `__head`: micro caps, `--ink-3`, trailing hairline) around
  `ds-row label hint config [wide] [disabled]` (`.o-set-row`: label `--ink` medium, config key mono `--ink-4`, hint `--ink-3`).
- **Badges** are quiet: tinted fill (88% transparent) + matching ink, UI type, medium; neutral = `--panel-2` + hairline + `--ink-2`.
- **VCS letters** everywhere: A `--vcs-added`, M `--vcs-modified`, D `--vcs-deleted` (dim, struck name), R `--vcs-renamed`,
  C / U `--vcs-conflicted`, ? `--vcs-untracked`, ! `--vcs-ignored`.
- **Syntax**: tokens `--syn-kw --syn-str --syn-num --syn-com --syn-fn --syn-type --syn-punc` (Monaco vs-dark for Graphite,
  vs for Paper: the ADE editor inherits these built-in themes). `ds-code lang=` and `ds-diff` (lang from `lang=` or the
  file name) highlight automatically; the diff keeps its add/del grounds. Classes `.tk-kw` … `.tk-punc`.
  `window.OrrSyntax`:
  - `tokenize(text, lang)` → `[[{text, kind}], …]` one array per line, `kind` ∈ kw str num com fn type punc or null. No HTML,
    so a canvas template can render it with `sc-for` and `style="color: {{tok.color}}"`.
  - `color(kind)` → `'var(--syn-kw)'` …, `inherit` for null.
  - `lang(fileNameOrExt)` → `'ts' | 'rust' | 'json' | 'toml' | 'css' | 'md' | null` (js jsx mjs cjs ts tsx → ts, rs → rust, scss → css, markdown → md).
  - `highlight(text, lang)` → HTML string of `<span class="tk-…">` (only for code that may set innerHTML).
- **Snapshot guard**: every `.o-*` element and every shadow root paints its own ink (`-webkit-text-fill-color: currentColor`).

## Components

Each exists as a class (static markup the editor can edit) and as an element (`components/bundle.js`, shadow DOM +
slots: React-owned children are never touched). Attributes are strings; booleans present/absent. Events are
`CustomEvent`s that bubble and cross the shadow boundary: `ds-change` (`detail.value`), `ds-close`,
`ds-select` (`detail.value` / `detail.path`).

States in CSS: `:hover`, `:focus-visible`, `:active`, `:disabled` / `[aria-disabled=true]`, loading
`[aria-busy=true]`, error `[aria-invalid=true]`, selection `[aria-selected=true]` / `[aria-checked=true]` / `[aria-pressed=true]`.


### Rules for artboards
- An overlay (`ds-dialog`, `ds-sheet`, `ds-cmd-palette`) inside a `.o-sheet-host` box, or with `inline`, stays inside that box; otherwise it covers the viewport.
- JSON attributes (`ds-filetree files`, `ds-diff lines`): on a canvas board, a `{{hole}}` bound to a `JSON.stringify`'d string from `renderVals()`; in a card preview, the JSON written into the attribute with `&quot;`.
- The canvas runtime cannot listen to `ds-*` events (React maps no custom events). Every element works on its own: it toggles its own `open`, `checked`, `value`, `selected` and `decided`.
- Group selection (tabs, seg, tabbar, palette) is derived from the group's `value`, never written onto the children: the runtime drops light-DOM attributes it did not set.
- Keys are handled inside each component only. No artboard adds a global keydown listener.

### Reference

| Element | Class form | Attributes | Slots | Events / keys | Example |
|---|---|---|---|---|---|
| `ds-button` | `.o-btn` `--{default,outline,ghost,destructive,danger,link,caption,caption-close}` `--{sm,lg,tap,icon,block}` | `variant`, `size` (sm/md/lg/tap), `icon`, `icon-end`, `disabled`, `loading`, `pressed` (true/false), `label` (aria for icon-only), `block` | default | native click | `<ds-button variant="outline" icon="git-branch" size="sm">main</ds-button>` |
| `ds-button-group` | `.o-btn-group` (bordered `--panel-2` strip, hairline dividers; children ghost icon buttons) | `label` | default (buttons) | none | `<ds-button-group label="History"><ds-button variant="ghost" icon="arrow-left" label="Back"></ds-button>…</ds-button-group>` |
| `ds-icon` | `.o-icon` `--{sm,lg}` (wraps an inline svg) | `name`, `size` (xs 12, sm 14, md 16, lg 20, xl 24, or px), `label` | none | none | `<ds-icon name="terminal" size="sm"></ds-icon>` |
| `ds-dot` | `.o-dot .o-dot--{running,waiting,blocked,done,idle,online,offline}` `.o-dot--pulse` `.o-dot--sm` | `state`, `pulse`, `size` | none | none | `<ds-dot state="running" pulse></ds-dot>` |
| `ds-pill` | `.o-pill .o-pill--{state}` `.o-pill--nodot` | `state`, `nodot` | default (falls back to the state) | none | `<ds-pill state="waiting">Needs you</ds-pill>` |
| `ds-chip` | `.o-chip` (+ `.o-chip__x`) | `removable`, `selected`, `icon` | default | `ds-close` | `<ds-chip removable>plan.md</ds-chip>` |
| `ds-kbd` | `.o-kbd > kbd` | none | text, split on spaces or `+` | none | `<ds-kbd>Ctrl K</ds-kbd>` |
| `ds-badge` | `.o-badge .o-badge--{add,del,attn,change,live,accent,neutral}` `--solid` `--square` | `tone`, `solid` | default | none | `<ds-badge tone="add">+128</ds-badge>` |
| `ds-dialog` | `.o-scrim > .o-dialog .o-dialog--{sm,md,lg,xl}` with `__head __title __sub __ico __body __foot __close` | `open`, `heading`, `sub`, `icon`, `tone` (danger), `size` (sm 480 / md 600 / lg 880 / xl 1200), `inline`, `persistent`, `nofocus` | `head`, default, `foot` | `ds-close {reason}` (cancelable). Esc, scrim click and × close it; Tab stays inside | `<ds-dialog open heading="New session" size="md">…<ds-button slot="foot">Start</ds-button></ds-dialog>` |
| `ds-sheet` | `.o-scrim.o-scrim--sheet > .o-sheet` with `__head __title __body __foot` | `open`, `heading`, `inline`, `persistent`, `nofocus` | `head`, default, `foot` | as dialog | `<ds-sheet open heading="Allow this command?">…</ds-sheet>` |
| `ds-tabs` / `ds-tab` | `.o-tabs > .o-tab[aria-selected]` | tabs: `value`, `label`; tab: `value`, `icon`, `count`, `disabled` | tab: default | `ds-change {value}`; ← → Home End | `<ds-tabs value="chat"><ds-tab value="chat">Chat</ds-tab></ds-tabs>` |
| `ds-seg` / `ds-seg-opt` | `.o-seg > .o-seg__opt[aria-checked]` `.o-seg--{block,tap}` | seg: `value`, `block`, `size` (tap), `label`; opt: `value`, `icon`, `disabled` | opt: default | `ds-change {value}`; ← → | `<ds-seg value="ask"><ds-seg-opt value="ask">Ask</ds-seg-opt></ds-seg>` |
| `ds-choices` / `ds-choice` | `.o-choices > .o-choice[aria-checked]` (`__text __title __sub`), `.o-choice--card` (stacked size card), `.o-choices--card` | choices: `value`, `label`, `card`, `columns` (grid, default 2); choice: `value`, `disabled` | choice: default (the card's content) | `ds-change {value}`; ← → ↑ ↓ Home End, Space | `<ds-choices value="desk" label="Run on"><ds-choice value="desk">…</ds-choice></ds-choices>` |
| `ds-input` | `.o-field > .o-label + .o-input + .o-hint/.o-error` (`.o-input--{mono,lg,tap}`, `.o-input-wrap` for an icon) | `label`, `placeholder`, `value`, `error`, `hint`, `mono`, `type`, `icon`, `size`, `disabled`, `readonly`, `name`, `required` | none | `ds-change {value}` on input, `ds-submit {value}` on Enter | `<ds-input label="Name" hint="Shown in the sidebar"></ds-input>` |
| `ds-textarea` | `.o-textarea` | as input + `rows` | none | `ds-change` | `<ds-textarea label="Prompt" rows="3"></ds-textarea>` |
| `ds-select` | `.o-select` | `label`, `value`, `error`, `hint`, `disabled`, `name` | `<option>` children | `ds-change {value}` | `<ds-select value="a"><option value="a">A</option></ds-select>` |
| `ds-switch` | `.o-switch` (`> input` or `__track` with `[aria-checked]`) | `checked`, `disabled`, `label` | default (label) | `ds-change {value: bool}` | `<ds-switch checked>Notify</ds-switch>` |
| `ds-checkbox` | `.o-check` (`> input` or `__box`) | `checked`, `indeterminate`, `disabled`, `label` | default | `ds-change {value: bool}` | `<ds-checkbox>Sign commit</ds-checkbox>` |
| `ds-menu` / `ds-menu-item` / `ds-menu-sep` / `ds-menu-label` | `.o-menu > .o-menu__item` (`--danger`, `.o-menu__key`), `.o-menu__sep`, `.o-menu__label` | item: `icon` (required: icon then text), `shortcut`, `danger`, `disabled`, `checked`, `value` | item: default | `ds-select {value}`; ↑ ↓ Home End | `<ds-menu><ds-menu-item icon="copy" shortcut="Ctrl C">Copy</ds-menu-item></ds-menu>` |
| `ds-tooltip` | `.o-tip` | `text`, `open`, `placement` (top/bottom) | default (the trigger) | shows on hover and focus, Esc hides | `<ds-tooltip text="New agent"><ds-button icon="plus"></ds-button></ds-tooltip>` |
| `ds-toast` | `.o-toast .o-toast--{info,ok,warn,error}` with `__ico __body __title __actions` | `tone`, `heading`, `icon`, `persistent` | default, `action` | `ds-close` (× hides it) | `<ds-toast tone="ok" heading="Pushed">3 commits</ds-toast>` |
| `ds-banner` | `.o-banner .o-banner--{info,ok,warn,attn,error,accent}` `--flat` | `tone`, `icon`, `flat`, `dismissible` | default, `action` | `ds-close` | `<ds-banner tone="attn">2 agents wait</ds-banner>` |
| `ds-skeleton` | `.o-skel` (`--circle`) | `lines`, `w`, `h`, `circle` | none | none | `<ds-skeleton lines="3"></ds-skeleton>` |
| `ds-spinner` | `.o-spin` `--{sm,lg}` (ring in the brand triad, like the mark; inside `.o-btn` it takes the button ink) | `size`, `label` | none | none | `<ds-spinner size="sm"></ds-spinner>` |
| `ds-empty` | `.o-empty` with `__ico __title __body __action`, `.o-empty--line` | `icon`, `heading`, `line` | default (what to do), `action` | none | `<ds-empty icon="layers" heading="No sessions">Start one…</ds-empty>` |
| `ds-card` | `.o-card` with `__head __title __body __foot`, `--hover`, `[aria-selected]` | `heading`, `icon`, `selected`, `hover` | `head`, `actions`, default, `foot` | none | `<ds-card heading="Machine"><ds-pill slot="actions" state="online"></ds-pill>…</ds-card>` |
| `ds-row` / `ds-set-group` | `.o-set-row` (`--wide`, `--dis`) with `__text __label __key __hint __ctl`; `.o-set-group` + `__head` | row: `label`, `hint`, `config` (mono key), `wide`, `disabled`; group: `heading` | default (the control), `hint` | none | `<ds-row label="Density" hint="…"><ds-seg>…</ds-seg></ds-row>` |
| `ds-list` / `ds-item` | `.o-list` (`--boxed`, `--rows`) `> .o-item[aria-selected]` with `__text __title __sub __meta`, `--tap` | list: `boxed`, `rows`, `label`, `static`, `bar` (nav look: panel-3 + hair-2 ring + 2.5px accent bar, `.o-item--bar`); item: `bar`, `selected`, `icon`, `meta`, `sub`, `value`, `disabled`, `size` (tap) | item: default, `start`, `end` | list: `ds-select {value}`; ↑ ↓ | `<ds-list boxed><ds-item icon="bot" meta="2m">planner</ds-item></ds-list>` |
| `ds-avatar` | `.o-avatar .o-avatar--{1..7}` `--{sm,lg,sq}` | `name`, `tone` (1–7 → `--id-*`; hashed from the name when absent), `size`, `square` | none | none | `<ds-avatar name="Driss Najih" tone="1"></ds-avatar>` |
| `ds-logo` | shadow DOM, native SVG | `state` (static · idle · thinking · running · needs-you · waiting · done · error · offline · loading · loader; aliases blocked, executing, boot, queued), `type` (default · pixel), `size` (px, default 24; with `wordmark` it is the font size), `wordmark` (the mark is the O of "rrery"), `plate`, `label` | none | none | `<ds-logo state="running" type="pixel" size="24"></ds-logo>` |
| `ds-mark` | — | kept for old markup: same as `<ds-logo>` with the static state | none | none | prefer `ds-logo` |
| `ds-meter` | `.o-meter` with `--v: 40%` (`--attn`, `--danger`, `--ok`, `--lg`) | `value`, `max`, `tone` (auto: attn ≥ 75%, danger ≥ 90%), `label`, `size` | none | none | `<ds-meter value="82" max="100"></ds-meter>` |
| `ds-filetree` | quiet tree: `.o-tree > .o-tree__row[aria-selected][data-status]` with `__chev __ico __name __add __del __status`, `.o-tree__dir[aria-expanded]`. Changes list (`mode`): `.o-changes` with `__head __title __list __row(--dir, --gone) __ico __name __dir(--from) __dname __counts`, `.o-state[data-state]`, `.o-addel` (`__add __del`), `.o-seg--xs` | `files` JSON `[{path, status: A/M/D/R, add, del, from}]`, `selected`, `flat`, `label`; `mode` (tree / flat) switches to the ADE changes list with `heading` (default Changed); `nohead` drops its head row (the host draws title and Tree / Flat, as the session rail does) | `empty` | `ds-select {path}`; with `mode`: `ds-change {mode}` from the Tree / Flat pills; ↑ ↓ ← → Enter Space Home End | `<ds-filetree mode="tree" heading="Changed" files="{{filesJson}}" selected="src/a.ts"></ds-filetree>` |
| `ds-diff` | `.o-diff > .o-diff__line--{add,del,ctx,hunk}` with `__num __sign __text`, `[data-current=1]`, `.o-diff__file`, `.o-diff__fold`, `.o-diff__comment`, `.o-diff--split` | `lines` JSON `[{t: add/del/ctx/hunk, a, b, text}]` or a slotted `<pre>` with unified diff text, `mode` (unified/split), `whole`, `file`, `context` (3), `nonum` (no gutters: sign and text only) | `<pre>` | `ds-select {line, index}` on a line click, `ds-change {value}` on a jump; n/j next change, p/k previous change, Enter opens a fold | `<ds-diff mode="split"><pre>@@ -1,2 +1,2 @@ …</pre></ds-diff>` |
| `ds-code` | `.o-code > .o-code__line` with `.o-code__num`, `[data-current=1]`, `--flat` | `lang`, `start`, `highlight` ("3,5-7"), `nonum`, `flat` | text or `<pre>` | none | `<ds-code lang="ts" highlight="3"><pre>…</pre></ds-code>` |
| `ds-terminal` | `.o-term > .o-term__line(--err/warn/sys/ok)`, `.o-term__input`, `.o-term__prompt`, `.o-term__cursor` | `prompt`, `cursor`, `flat`, `label` | default (line elements), `input` | none | `<ds-terminal prompt="$" cursor><div>$ orrery run</div></ds-terminal>` |
| `ds-composer` | `.o-composer` with `__input __bar __spacer`, `[aria-busy]` | `busy`, `placeholder`, `value`, `disabled` | `tools`, `meta` | `ds-submit {value}` (Enter; Shift+Enter is a new line), `ds-stop` (Stop, or Esc while busy), `ds-change` | `<ds-composer busy></ds-composer>` |
| `ds-message` | `.o-msg .o-msg--{user,agent,tool,system}` with `__head __author __time __body` | `kind`, `author`, `time` | default | none | `<ds-message kind="agent" author="planner" time="10:42">…</ds-message>` |
| `ds-tool-call` | `.o-tool[data-state=running/ok/error][data-open]` with `__head __state __name __arg __chev __body __row` | `name`, `state`, `arg`, `time`, `open`; `compact` = the 19px borderless one-line row (`.o-tool--row`: dot, name, mono arg, `meta`, chevron) with `meta` (e.g. "1.2k tok · 48 lines") | default (output) | `ds-change {value: open}`; the head toggles it | `<ds-tool-call name="Bash" state="running" arg="pnpm test"></ds-tool-call>` |
| `ds-consent` | `.o-consent` with `__head __age __cmd __rule __actions` | `command`, `rule`, `age`, `heading`, `tool`, `decided` (once/always/deny) | default (extra detail) | `ds-select {value: once/always/deny}` (cancelable, then sets `decided`); y / a / n, Esc denies | `<ds-consent command="pnpm install" rule="Bash(pnpm install:*)" age="12s"></ds-consent>` |
| (class form only) | `.o-band` with `__row __owner __body __age`: rows above the composer, one per mod, stacked in install order | none | none | none | `<div class="o-band"><div class="o-band__row"><span class="o-band__owner o-badge o-badge--accent">Release watch</span><span class="o-band__body">linux 62%</span><span class="o-band__age">4 s ago</span></div></div>` |
| (class form only) | `.o-attached`: a mod's line under a host part, after an `.o-tool` head or inside an `.o-msg`; the part above is never replaced | none | none | none | `<div class="o-attached"><span class="o-badge o-badge--accent">Exit code</span>exit 0 · 2.1 s</div>` |
| `ds-statusbar` | `.o-status` with `__item __spacer` | none | default (left), `right` | none | `<ds-statusbar><span class="o-status__item">main</span><span slot="right">LF</span></ds-statusbar>` |
| (class only) | `.o-table` (`--flush`, `--zebra`, `--hover`), cells `.o-table__key`, `__num`, `__muted` | spec and data tables: fs-meta, header ink-3 over `--hair-2`, rows ruled `--hair` | none | none | `<table class="o-table"><tr><th>Prop</th><th>Type</th></tr><tr><td class="o-table__key">size</td><td>sm / md / lg</td></tr></table>` |
| `ds-tabbar` / `ds-tabbar-item` | `.o-tabbar > .o-tabbar__item[aria-selected]` with `__ico __label __badge` | bar: `value`, `label` (default Sections); item: `value`, `icon`, `selected`, `badge`, `disabled` | item: default (label) | bar with `value`: `ds-change {value}` on click; without `value` each item's own `selected` rules (drive it from a hole; onClick works). ← → | `<ds-tabbar value="sessions"><ds-tabbar-item value="sessions" icon="message">Sessions</ds-tabbar-item></ds-tabbar>` |
| (class only) | `.o-split-btn` (`--primary`) > two `.o-btn` halves, `.o-split-btn__chip` (price / token chip) | one bordered unit, main action + alternate path | none | none | `<div class="o-split-btn"><button class="o-btn o-btn--ghost">Commit</button><button class="o-btn o-btn--ghost">AI message <span class="o-split-btn__chip">~1.2k · $0.004</span></button></div>` |
| (class only) | `.o-popover` with `__head __title __meta __body __row __foot` | floating panel on `--elev`, r 12, `--hair-2` | none | none | status-bar popovers (Language servers) |
| (class only) | `.o-search-trigger` + `.o-kbd--md` (14px keys; `ds-kbd size="md"`) | 26px top-bar trigger: icon + shortcut | none | none | `<button class="o-search-trigger"><ds-icon name="search" size="sm"></ds-icon><ds-kbd size="md">Ctrl K</ds-kbd></button>` |
| `ds-cmd-palette` / `ds-cmd-item` | `.o-scrim--palette > .o-palette` with `__input __list __item[data-active] __group __label __sub __empty __foot` | palette: `open`, `placeholder`, `inline`; item: `icon`, `group`, `sub`, `shortcut`, `value` | items | `ds-select {value}`, `ds-close`; typing filters, ↑ ↓ Enter Esc | `<ds-cmd-palette open><ds-cmd-item group="Git" icon="arrow-up">Push</ds-cmd-item></ds-cmd-palette>` |

Icon names: check x plus minus chevron-{down,up,left,right} search terminal shield git-branch git-commit
git-pull-request file folder folder-open play pause square stop bell settings layers columns message send copy
external more user cloud server relay phone sun moon maximize minimize arrow-{up,down,left,right} alert info
check-circle x-circle trash edit refresh clock lock eye download upload menu filter sparkle bot cpu globe link
key help home paperclip at zap puzzle history panel-left panel-right grip monitor repo. An unknown name logs a warning that lists them.


## Logo · ds-logo

One element draws the Orrery mark everywhere — in every agent state, as vector or pixel art.

- **Which mark** is not an attribute of the element: it is the nearest ancestor's `data-logo`
  (`monogram` · `eccentric` · `rings` · `parallel` · `stencil`). `<html>` carries
  `data-logo` set from `OrrLogo.fallback`, so changing that one value (or the attribute)
  switches every board; any section can override it with its own `data-logo`. `OrrLogo.use('rings')`
  does the same at runtime, and every live logo redraws.
- **State** is the element's `state`: colour is the state token (`--st-running`, `--st-blocked`,
  `--st-waiting`, `--st-done`, `--st-idle`, `--st-offline`, `--sem-del`), motion is what the agent is doing.
  `loading` is the app splash, `loader` replaces a spinner, `static` (default) is the plain logo.
- **Type** `pixel` draws it on a 20 × 20 grid with stepped frames (terminals, the Cloud landing).
- **Light surfaces** are read from the nearest `data-theme="paper"`: the planet takes the band's colour.
- **Text**: `wordmark` draws the name with the mark as its O (brand rule); vector uses the inherited
  font, pixel uses a matching pixel font.
- Motion stops under `prefers-reduced-motion`. Unknown `data-logo`, `state` or `type` warn once in the
  console with the valid values and fall back to the default.

## Brand fills

Two different things, so two classes. Both take dark ink, because white fails contrast on them.

| Class | What | Use |
|---|---|---|
| `.o-fill-gradient` | The three brand colours, flat | The mark's own colours; not for chrome |
| `.o-fill-shader` | Nine colours under the streak texture, as on `<ds-logo shader>` | A rare call to action |

Limits:
- `.o-fill-shader` embeds the texture, about 16 KB in `components.css`.
- The texture is the logo's 320 × 160 copy, stretched to 420 × 210, so it looks soft on a very large area.
- A 30% white veil over the shader keeps dark ink at 4.5:1, so it is a little softer than the landing page's button. Measured on the tray row; check again on a new size, because the streaks vary.
- `.o-fill-shader` sets `position: relative`, and uses `::before` for the veil, so it can't take its own `::before`.
- Static: an animated drift is the landing page's own, and the Motion spec has no decorative loops in the app.
