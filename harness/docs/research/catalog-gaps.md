# The catalog's gaps: what extensions cannot compose yet

**Source.** Our side was read from this branch on 2026-10-31: `core/crates/orrery-proto/src/ui.rs`
(`NodeKind`, `TIER1_ELEMENTS`, `CORE_IDS`, `ELEMENTS`), `core/crates/orrery-proto/src/surface.rs`
(`SurfaceKind`), `core/crates/orrery-ext-api/src/wire.rs` (`UiShowParams`),
`clients/cells/src/el/` (what the ratatui client draws), decisions
[0002](../decisions/0002-declarative-ui-tree.md), [0085](../decisions/0085-the-client-draws-extensions-place.md),
[0086](../decisions/0086-tier-2-fallback-then-text.md), [0088](../decisions/0088-one-call-places-a-surface.md)
and [0090](../decisions/0090-chart-raster-and-image.md). Outside sources were read on the same day,
cited per row of §2. The kouji-ui list is the component folders of the kouji-ui repo's
`packages/components/src` on its `main` branch. Nothing was installed or run.
**Scope.** An inventory to choose catalog v1 (`orrery/1`) from. Nothing here is decided; §5 is a
proposal.
**Convention.** *Inference* marks a conclusion drawn from what a source leaves out or implies, not
from what it says. "Have" means an extension can compose it today.

## Short answer

An extension composes **15 surface kinds** today. They cover text, tables, trees, diffs, charts and a
form with five field types, but **not the basic layout and text vocabulary** every other catalog
starts with: no box, tabs, divider, heading, badge, callout, link, key-value, code block, list or
button that an extension can place. Most of what is missing is cheap to draw in a terminal. The
proposal in §5 is **32 component ids**: the 16 extensions have (several widened, `stack` as `row`
and `column`), 4 host nodes opened to extensions, and 12 new.

## 1. What an extension can compose today

`ui.show {id, placement, surface, fallback?}` carries an `orrery_proto::Surface`
(`orrery-ext-api/src/wire.rs`, `UiShowParams`). So the extension vocabulary is `SurfaceKind`
(`orrery-proto/src/surface.rs`), drawn by `clients/cells/src/el/content.rs` and `chart.rs`:

| Kind | What it holds | Notes |
|---|---|---|
| `text` | `value`, `style?` | Style is a hint, never a colour: `plain`, `muted`, `emphasis`, `code`, `error`, `success`, `warning`. One style per run, no inline spans |
| `table` | `columns`, `rows` of `{text, style?}` | No alignment, widths, selection, sort or narrow-screen rule |
| `tree` | `nodes` of `{label, id?, expanded, children}` | Read-only: nothing sends a choice |
| `diff` | `path`, `hunks` of `{old_start, old_lines, new_start, new_lines, lines}` | One file per surface |
| `progress` | `label`, `done?`, `total?` | Indeterminate when both absent (the spinner) |
| `stream` | `id` | Content arrives by `SurfacePatch::Append` |
| `task` | `items` of `{id, label, status}` | Status: pending, running, done, failed, cancelled |
| `question` | `prompt`, `choices`, `multi`, `free`, `default?`, `deadline_ms?` | The one multi-select today |
| `form` | `fields`, `submit` | Field kinds: `text`, `secret`, `number`, `bool`, `choice` |
| `stack` | `dir` (row or column), `title?`, `collapsed`, `children` | The only layout; no weights, gap or wrap |
| `markdown` | `value`, `complete` | Streams; a half-open fence is not trusted |
| `custom` | `kind` (`<ext>.<name>`), `payload`, `fallback?` | Drawn natively only by a client that lists it (0085); else fallback, else `key value` text (0086) |
| `chart` | `kind`, `title?`, `unit?`, `series`, `labels?` | Kinds: bars, columns, stacked, line, area, scatter, sparkline, donut, gauge (0090) |
| `raster` | `w`, `h`, `cells`, `labels?`, `legend?`, `alt` | Capped size; `alt` is its text form |
| `image` | `mime`, `data` (base64), `alt`, `title?`, `w?`, `h?` | Inline only, never a path |

**In the host's tree, not in an extension's reach.** `NodeKind` (`orrery-proto/src/ui.rs`) has four
Tier 2 nodes the host uses but `ui.show` cannot carry: `List` (a navigable list that sends an
action), `Button`, `Command` (a command line, its output, its exit code) and `Collapsible`. They are
the first gaps to close: the drawing already exists in `clients/cells/src/el/content.rs`.

**Host-only, by rule.** `TIER1_ELEMENTS` (`ui.rs`): `banner`, `thread`, `message`, `status`,
`dock`, `consent`, `input`, `footer`, `trust`, `toast`, `retry`, `update`, `exit`, `notify`,
`mode`, `agentview`, plus the structure ids `layout`, `fullscreen`, `overlay`. They speak for the
host or the policy engine, so an extension that could emit one could fake them.

**Host screens, not composable.** The rest of `ELEMENTS` are the host's own flows and pickers,
drawn by `clients/cells/src/el/{chrome,input,agent,context,sessions,feedback,extensions}.rs`:
`fold`, `slash`, `queue`, `mention`, `attach`, `palette`, `search`, `help`, `vim`, `actions`,
`rewind`, `plan`, `todos`, `editapprove`, `toolcard`, `agents`, `bg`, `steer`, `ctxmeter`,
`context`, `cost`, `models`, `compact`, `resume`, `tree2`, `oauth`, `mcp`, `skills`, `firstrun`,
`theme`, `git`, `statusline`, `tasks`, `extensions`. Their props are view models of host state; an
extension reaches none of them through `ui.show`.

## 2. The sources, in short

Codes used in §3 are in the first column.

| Code | Source | What it offers | What it teaches us |
|---|---|---|---|
| RW | ratatui 0.30 built-ins: `ratatui-widgets` 0.3.2 ([docs.rs](https://docs.rs/ratatui-widgets/latest/ratatui_widgets/)) | BarChart, Block, calendar::Monthly, Canvas, Chart, Clear, Fill, Gauge, LineGauge, List, Paragraph, Scrollbar, Sparkline, Table, Tabs (+ logo, mascot) | The terminal floor: box, tabs, list, table, scrollbar and charts are built in; no inputs |
| RE | ratatui ecosystem ([awesome-ratatui](https://github.com/ratatui/awesome-ratatui)) | ~50 crates: tui-textarea, tui-input, tui-tree-widget, tui-scrollview, tui-scrollbar, tui-big-text, ratatui-image, tui-logger, tui-popup, tui-overlay, throbber-widgets-tui, tui-term, tui-menu, tui-prompts, tui-checkbox, tui-slider, tui-skeleton, tui-qrcode, tui-cards, tui-box-text, Ratagrid, ratatui-widgettable, ratatui-form, ratiform, ratatui-explorer, ratatui-markdown, ratatui-code-editor, boxmaid, tui-nodes, tui-piechart, toasters, hyperrat | Inputs, trees, scroll views and logs exist as libraries: our ratatui client need not hand-draw them |
| INK | Ink core ([readme](https://github.com/vadimdemedes/ink)) | Box, Text, Newline, Spacer, Static, Transform | Flexbox only; everything else is a package |
| IUI | @inkjs/ui ([repo](https://github.com/vadimdemedes/ink-ui)) | TextInput, EmailInput, PasswordInput, ConfirmInput, Select, MultiSelect, Spinner, ProgressBar, Badge, StatusMessage, Alert, UnorderedList, OrderedList | The minimal TS terminal set: inputs, badge, alert, lists |
| IP | ink-* packages (Ink readme, "Useful Components") | text-input, spinner, select-input, link, gradient, big-text, picture, tab, multi-select, divider, progress-bar, table, ascii, markdown, quicksearch-input, confirm-input, syntax-highlight, form, task-list, spawn, titled-box, chart, scroll-view, scroll-list, stepper, virtual-list, color-picker | Tabs, titled box, code highlight, task list and scroll are all common in the TS terminal world |
| BB | Bubbles ([repo](https://github.com/charmbracelet/bubbles)) | Spinner, Text Input, Text Area, Table, Progress, Paginator, Viewport, List (filter, paginate), File Picker, Timer, Stopwatch, Help, Key | Viewport and list filtering are first-class; help is generated from keys |
| LG | Lip Gloss ([repo](https://github.com/charmbracelet/lipgloss)) | `table`, `list`, `tree` sub-packages; borders (normal, rounded, thick, double, markdown, ASCII); JoinHorizontal/Vertical, Place | Layout is joins and boxes; ASCII borders exist for plain terminals |
| TX | Textual ([gallery](https://textual.textualize.io/widget_gallery/)) | Button, Checkbox, Collapsible, ContentSwitcher, DataTable, Digits, DirectoryTree, Footer, Header, Input, Label, Link, ListView, LoadingIndicator, Log, Markdown, MarkdownViewer, MaskedInput, OptionList, Placeholder, Pretty, ProgressBar, RadioButton, RadioSet, RichLog, Rule, Select, SelectionList, Sparkline, Static, Switch, Tabs, TabbedContent, TextArea, Tree | The richest terminal catalog; proves switch, radio set, selection list, log and tree all work in cells |
| A2 | A2UI basic catalog v0.9 ([spec](https://a2ui.org/specification/v0.9-a2ui/), catalog id `https://a2ui.org/specification/v0_9/catalogs/basic/catalog.json`) | Text, Image, Icon, Video, AudioPlayer, Row, Column, List, Card, Tabs, Divider, Modal, Button, CheckBox, TextField, DateTimeInput, ChoicePicker, Slider | The agent-UI baseline: row/column/card/tabs/list are table stakes; data bound by path, like ours |
| EM | Empryo morph blocks ([morphs](https://empryo.com/docs/tools/morphs)) | stats, progress, badges, divider, text, kv, heading, field, select, table (5×12), list, button, buttons, tabs (≤6), accordion, chart, levels, countdown, steps, callout, avatars, links, image, markdown, frame, view, grid; kanban on a surface | The agent-tool view of a catalog: stats, kv, steps and callout are what agent panels use most. Desktop only |
| CC | Claude Code mods element table (`Elements` in the plugin-authoring `claude-code.d.ts`) | terminal: Box, Text, Button, Input, Select, Link, Code, Markdown, Client, Raster, Image; desktop adds Svg, drops Raster/Image; mobile has no Input/Select | A very small primitive set plus an escape hatch (`Client`) that draws |
| AC | Adaptive Cards (schema explorer, [adaptivecards.io/explorer](https://adaptivecards.io/explorer/); the page 404'd, list from memory, see §6) | TextBlock, RichTextBlock/TextRun, Image, ImageSet, Media, Container, ColumnSet/Column, FactSet, Table, ActionSet; Input.Text, Input.Number, Input.Date, Input.Time, Input.Toggle, Input.ChoiceSet; Action.OpenUrl, Action.Submit, Action.ShowCard, Action.ToggleVisibility, Action.Execute | FactSet (key-value) and RichTextBlock (inline spans) are what a card format needs early |
| SN | MetaMask Snaps JSX ([custom UI](https://docs.metamask.io/snaps/features/custom-ui/)) | Address, Avatar, Banner, Bold, Box, Button, Card, Checkbox, Container, Copyable, Divider, Dropdown, Field, FileInput, Footer, Form, Heading, Icon, Image, Input, Italic, Link, RadioGroup, Row, Section, Selector, Skeleton, Spinner, Text, Tooltip, Value | A security-minded host's catalog: no free layout, `Copyable` and `Address` as domain nouns, the host keeps the footer |
| KU | kouji-ui (the kouji-ui repo, `packages/components/src`) | accordion, action-sheet, alert, avatar, badge, breadcrumb, button, button-group, calendar, card, carousel, cascade-select, chart, chat, checkbox, color-picker, combobox, command-palette, confirm-popup, date-picker, date-range-presets, datetime-picker, dialog, direction-toggle, divider, drawer, dropdown-menu, editor, empty-state, field, file-upload, form, icon, input, input-group, input-mask, input-otp, kbd, link, list, menubar, number-input, overflow, overlay, overlay-badge, pagination, password-input, popover, progress-bar, radio, rich-text, select, sheet, skeleton, skip-link, slider, speed-dial, spinner, stepper, table, tabs, tag, textarea, time-picker, toast, toggle, tooltip, tree-select, typography | Web parity: most generic candidates exist; the dev-specific ones (tree, diff, code block, key-value, log, stat, file ref) do not |

## 3. The gap list

One row per candidate. "Terminal" says how it draws at 80 columns, at 40, and with no colour.
Keys are those a component takes **only while it has focus**; none takes a key from the prompt.

### Layout

| Name | Today | For in Orrery | Terminal (80 · 40 · no colour) | Keys | kouji-ui | Sources | Priority |
|---|---|---|---|---|---|---|---|
| row | `stack` row | Side-by-side panels: a status beside its numbers | Children side by side, 1-column gap; weights split width · below each child's minimum it wraps to a column · nothing colour-bound | none | missing (CSS flex) | INK, LG, A2, SN, AC, CC, EM | **v1**: widen `stack` with `weight`, `gap`, `wrap`; every catalog has it |
| column | `stack` column | The default arrangement of a panel | Stacked; `gap` blank lines · same · same | none | missing (CSS flex) | INK, LG, A2, SN, AC, CC | **v1**: same change as row |
| grid | missing | Equal tiles: stat tiles, shortcuts | 2–4 equal columns · 1 column · same | none | missing | EM, TX (CSS), LG | **v2**: a wrapping row covers it |
| box / card | `stack.title` only | A titled, bordered group: one panel's section | `┌─ Title ─┐` single line · side borders kept, title truncated with `…` · border glyphs carry it; ASCII `+-|` where Unicode is off | none | card | RW, RE, IP, LG, A2, SN, AC, EM | **v1**: the most common container everywhere |
| tabs | missing | One panel, several views: Log / Tests / Env | `[ Log ]  Tests  Env` · only the active tab and `‹ 2/5 ›` · active in brackets and reverse video | ←/→ or 1–9 | tabs | RW, RE, IP, TX, A2, EM | **v1**: placements are narrow; tabs are how they hold more |
| accordion / collapsible | `stack.collapsed`; `Collapsible` node not in `ui.show` | Folded detail: a test's output, a tool's args | `▸ Title (3)` / `▾ Title` · same · ▸▾ glyphs, `+`/`-` in ASCII | Enter/Space toggles | accordion | TX, EM, AC (ToggleVisibility), KU | **v1**: have via `stack`; "only one open" is v2 |
| scroll area / viewport | missing | A long log or list inside a short placement | Bounded height, `↓ 12 more` last line or a 1-col scrollbar · same · text marker, no colour needed | ↑/↓, PgUp/PgDn, Home/End | missing (`overflow` is a menu, *inference*) | RW (Scrollbar), RE, IP, BB (Viewport) | **v1** as a `max_rows` prop on stack/list/table/stream, not a component |
| divider | missing | Separate groups; label a section | `──── Label ────` · same, label truncated · `----` in ASCII | none | divider | TX (Rule), IP, A2, SN, EM, AC (separator) | **v1**: one line, zero risk |
| spacer | missing | Push a child to the edge | Blank cells / flex fill | none | missing | INK (Spacer, Newline) | **no**: `gap` and `justify` on row/column do it |
| split pane | missing | Two resizable panes | Needs width a 40-column screen lacks | drag, resize keys | missing | RE (rat-widget), EM (focus panes) | **no**: panes are the host's placements (0087) |
| modal / dialog | missing | A blocking popup | Overlay over the thread | Esc, Enter | dialog, confirm-popup | A2 (Modal), EM (popup), RE (tui-popup, tui-overlay), AC (ShowCard) | **no**: `overlay` is Tier 1; a question goes to the dock (0004) |
| drawer / sheet / action sheet | missing | Side or bottom panels | As modal | as modal | drawer, sheet, action-sheet | EM (sheet, drawer) | **no**: placements cover it |
| popover / tooltip | missing | Hover detail | No hover in a terminal | hover | popover, tooltip | SN (Tooltip) | **no**: not terminal-drawable; use a collapsible |
| carousel | missing | Swipe through cards | One card and `‹ 1/4 ›` | ←/→ | carousel | none of the terminal sources | **no**: tabs do it |
| stepper / wizard | missing | A multi-step form | `● Account ─ ○ Keys ─ ○ Done` · `Step 1/3 · Account` · ● ○ glyphs | Enter next, Esc back | stepper | IP (ink-stepper), EM (steps) | **later**: the host's flows already step (0004); an extension can chain forms |

### Text

| Name | Today | For in Orrery | Terminal (80 · 40 · no colour) | Keys | kouji-ui | Sources | Priority |
|---|---|---|---|---|---|---|---|
| text with inline spans | `text` (one style per run) | `Ran 3 tests in **2.1s**`: mixed weight, code and key in one line | Spans styled bold/dim/reverse · wraps · bold, dim, underline and reverse are attributes, not colours | none | typography | INK (Text), SN (Bold, Italic), AC (RichTextBlock/TextRun), CC (Text) | **v1**: `text.spans` of `{text, style}`; today it takes a stack of texts per line |
| heading | `text` emphasis or `stack.title` | Section titles in a panel | Bold, level 1 adds a `═` underline · same, truncated · bold + underline rule | none | typography | A2 (Text variant), SN (Heading), EM (heading), AC (TextBlock size) | **v1**: structure readable without colour |
| link | missing | Open a PR, a CI run, docs | OSC 8 hyperlink where the terminal supports it, else `text ‹url›` · URL on its own line · underline | Enter opens, through the host | link | CC, IP (ink-link), RE (hyperrat), TX, SN, AC (OpenUrl), EM (links) | **v1**: the shown URL is the real target; opening goes through the host |
| badge / tag | missing | `passing`, `draft`, `v0.24` | `[passing]` · same · brackets carry it; tone glyph `✓ ✗ !` | none | badge, tag | IUI, EM (badges), KU | **v1**: status at a glance, in tables too |
| callout / alert | missing | "Token expires in 2 days: run `orrery auth`" | `▌ ! Title` bar, then text · same, wrapped · a glyph per tone: `i`, `!`, `✗`, `✓` | none | alert | IUI (Alert, StatusMessage), SN (Banner), EM (callout) | **v1**: "fail loudly, with the fix" needs a place to say it |
| key-value (fact list) | `table` with two columns | Env, config, a run's metadata | `Branch ····· main` aligned · key line, value indented under it · nothing colour-bound | none | missing | EM (kv), AC (FactSet), SN (Value) | **v1**: the most common panel shape; a table is the wrong fallback at 40 |
| kbd | missing | "Press `Ctrl+R` to retry" | `[Ctrl+R]` or reverse video · same · brackets | none | kbd | BB (Help/Key) | **v1** as a span style of `text`, not a component |
| code block | `text` style `code`, markdown fences | A snippet, a stack frame, a config excerpt | Monospace, optional line numbers, highlighted lines with `▶` · wraps with `↩` or truncates with `…` · numbers and `▶` survive no colour; syntax colour is a bonus | ↑/↓ when scrollable; `c` copies (OSC 52) | editor (*inference*: a code editor, heavier than needed) | CC (Code), IP (ink-syntax-highlight), RE (ratatui-code-editor) | **v1**: `code {text, lang?, start_line?, highlight?}`; central to dev panels |
| quote | markdown `>` | Quoting a reviewer or a log line | `│ text` · same · bar glyph | none | typography (*inference*) | markdown in IP, TX, CC | **no**: markdown has it |
| copyable | missing | A token, a command, a hash | Value plus `⧉` hint · same · hint text | `c` copies (OSC 52 where allowed) | missing | SN (Copyable) | **v2**: an action on code and kv first |
| big text / digits | missing | A splash number | 3–8 rows per glyph | none | missing | RE (tui-big-text), IP (ink-big-text, ink-ascii), TX (Digits) | **no**: wastes rows and breaks at 40; use a stat tile |
| gradient / colour text | missing | Decoration | Colour only | none | missing | IP (ink-gradient), LG (Blend) | **no**: meaningless without colour |
| icon | missing | A glyph before a label | Unicode glyph, ASCII fallback · same · glyph | none | icon | A2, SN, EM | **v2**: glyph width varies by terminal; badges and tones cover it |
| avatar | missing | Who: a reviewer, an agent | `(DN)` initials · same · same | none | avatar | SN, EM (avatars) | **later**: little value in a terminal |

### Data

| Name | Today | For in Orrery | Terminal (80 · 40 · no colour) | Keys | kouji-ui | Sources | Priority |
|---|---|---|---|---|---|---|---|
| table (features) | `table` (plain) | Test results, PRs, processes | Add: column `align`, `width`, `priority` (dropped first when narrow), cell tone · at 40 columns low-priority columns go, or each row becomes a key-value block · header bold, selection in reverse | ↑/↓ select, Enter sends the row's action | table | RW, RE (Ratagrid, widgettable), BB, TX (DataTable), IP, LG, EM, AC | **v1**: alignment, priority, row action; sort and filter **v2** |
| list | `List` node not in `ui.show`; `task` | Bulleted or numbered points; a list to choose from | `• item` / `1. item`; selectable gets a `›` cursor · same, wrapped · cursor glyph | ↑/↓, Enter sends `action`, type to filter (v2) | list | RW, IUI (Unordered/OrderedList), BB, TX (ListView, OptionList), LG, A2, EM, RE | **v1**: promote the existing `List` node |
| tree (features) | `tree` (read-only) | File trees, symbol trees, test suites | `├─ ▸ src` guides · indent 1 column per level, deep paths `…` · guides are glyphs | ←/→ fold, Enter sends the node's `id` | tree-select only: tree view **missing** | RE (tui-tree-widget), TX (Tree, DirectoryTree), LG (tree), BB (tree, *inference*: undocumented) | **v1**: add selection with an action |
| log | `stream` (plain append) | A process's output, CI logs | Lines with level tag `ERR`/`WRN` and time · time dropped at 40 · level as text tag | `f` follow tail, filter (v2) | missing | RE (tui-logger), TX (Log, RichLog), IP (ink-spawn) | **v1**: add `level` and `ts` to appended lines; filtering **v2** |
| JSON inspector | `tree`, `custom` | A tool's input and output, an API response | `▸ data {…3}` · same, values truncated · glyphs | ←/→ fold | missing | TX (Pretty), RE (ratatui-markdown collapsible JSON) | **v2**: tree covers it; a native one would cut payload size |
| stat tile | missing | Tokens, cost, pass rate, open PRs | Label, big value, delta `▲ 12%` in a box; 3–4 per row · one per line `Tokens 12.4k ▲3%` · ▲▼ carry direction | none | missing (card + typography) | EM (stats) | **v1**: usage and CI panels open on numbers |
| sparkline / gauge / charts | `chart` | Trends, ratios | 0090 | none | chart | RW, RE, IP, TX, EM | have |
| timeline | missing | A run's history, deploys, a session's events | `12:01 ● build started` · time above the event · `●` glyphs | ↑/↓ | missing | EM (steps, partly) | **v2**: a list with a time column covers it |
| steps / pipeline | `task` (vertical) | CI stages | `✓ lint ─ ● test ─ ○ deploy` · vertical, as `task` · glyphs | none | stepper | EM (steps), IP (ink-task-list) | **v2**: `task` already shows it vertically |
| calendar | missing | Schedules | Month grid, 20 columns · fits · today in reverse | arrows | calendar | RW (calendar::Monthly) | **later**: rarely an agent's need |
| kanban | missing | Issue boards | 3–4 columns of ~18 cells · one column at a time with tabs | arrows; no drag | missing | EM (kanban) | **later**: an app-level view; no drag in a terminal |
| pagination | missing | Paging a long table | `‹ 2 / 9 ›` · same · glyphs | `[`/`]` | pagination | BB (Paginator), RE (Ratagrid) | **v2**: a `page` prop on table/list, not a component |
| countdown / timer / stopwatch | `question.deadline_ms`, `status.since_ms` | "Retry in 0:42", a build's elapsed time | `⏱ 0:42`, counted by the client from a timestamp · same · text | none | missing | BB (Timer, Stopwatch), EM (countdown) | **v2**: a span kind `elapsed`/`until` on text; no patch per second |
| QR code | missing | Pairing a phone, sharing a link | Half-blocks, ~29×15 cells · fits · needs reverse video, not colour | none | missing | RE (tui-qrcode) | **v2**: pairing is the host's flow; extensions rarely need it |
| diagram / graph | missing | Mermaid, dependency graphs | Box-drawing layout; illegible at 40 | pan | missing | RE (boxmaid, tui-nodes) | **later**: `image` or `custom` until a client needs it |

### Inputs

| Name | Today | For in Orrery | Terminal (80 · 40 · no colour) | Keys | kouji-ui | Sources | Priority |
|---|---|---|---|---|---|---|---|
| button | `Button` node not in `ui.show`; `form.submit` | "Re-run", "Open PR", "Stop" | `[ Re-run ]` · same, buttons stack · brackets; focus in reverse | Tab to focus, Enter | button | all | **v1**: promote the existing node |
| button row | missing | Two or three actions | Buttons in a row · stacked · same | Tab, ←/→ | button-group | EM (buttons), SN, AC (ActionSet) | **v1** as a row of buttons, no new kind |
| toggle / switch | `form` bool | A setting that acts at once | `[on ]` / `[ off]` · same · the words, not the colour | Space | toggle | TX (Switch), AC (Input.Toggle) | **v1** as a field kind style; acts on change |
| checkbox | `form` bool | Opt in | `[x] label` · same · same | Space | checkbox | TX, A2, SN, RE (tui-checkbox) | have |
| radio | `form` choice | One of few, all visible | `(•) a  ( ) b` · one per line · glyphs | ↑/↓, Space | radio | TX (RadioSet), SN (RadioGroup), A2 (ChoicePicker), AC | **v1** as a `choice` display hint |
| select | `form` choice | One of many | `Model: sonnet ▾`, opens a list below · same · glyph | Enter opens, ↑/↓, type to jump | select | IUI, BB, TX, A2, SN (Dropdown), EM, CC | have |
| multiselect | `question.multi` only | Pick files, tests, checks to run | `[x] a  [ ] b` list · one per line · glyphs | Space toggles, Enter submits | missing as a field (*inference*: `select` may take multiple) | IUI, IP, TX (SelectionList), A2, SN (Selector, *inference*) | **v1**: add a multi `choice` field to `form` |
| combobox / autocomplete | missing | Choose from hundreds (branches, models) | Field with a filtered list under it · same · same | type to filter, ↑/↓, Enter | combobox | IUI (TextInput autocomplete), IP (quicksearch) | **v2**: a filterable select covers it |
| text field (features) | `form` text | A name, a URL, a query | `Branch › feat/x_` · same · same | typing while focused | input, field | all | **v1**: add `placeholder`, `pattern`, `error` (the fix) |
| secret | `form` secret | API keys | `••••` · same · same | typing | password-input | IUI, AC | have |
| textarea | `input.multiline` (host) only | Commit message, PR body, a note to the agent | Bordered box, 3–8 rows · same · border | typing; Enter adds a line; the client's submit chord sends | textarea | RE (tui-textarea), BB, TX, AC | **v1**: needed for any extension that writes for the person |
| number (features) | `form` number | Retry count, timeout | `Timeout › 30 s` · same · same | ↑/↓ steps | number-input | AC, A2 (Slider) | **v1**: add `min`, `max`, `step`, `unit` |
| slider | missing | A range | `├───●──┤ 40` · shorter bar · glyphs | ←/→ | slider | A2, RE (tui-slider) | **v2**: number with min/max covers it |
| date / time | missing | Schedule a run, filter by day | Text with format check, picker optional · same · same | typing; arrows in a picker | date-picker, time-picker, datetime-picker | A2 (DateTimeInput), AC | **v2**: rare in dev panels |
| confirm | `question` with two choices | "Delete branch?" | `Delete branch? (y/N)` · same · same | y, n, Enter | confirm-popup | IUI (ConfirmInput), IP | have (`question`); document the pattern |
| search / filter field | host `search` element | Filter a list or table | Field above the list · same · same | `/` focuses, Esc clears | input-group (*inference*) | BB (List filter), TX (Input) | **v2**: a `filterable` prop on list/table |
| file picker | host `mention`, `attach` | Choose a file | Tree of the workspace | arrows | file-upload | BB, TX (DirectoryTree), RE (ratatui-explorer), SN (FileInput) | **no**: reading the file system is the host's, through `@` mention |
| colour picker | missing | Themes | Colour only | arrows | color-picker | IP | **no**: not readable without colour |
| masked / OTP input | missing | Codes | `[_][_][_]` · same · same | typing | input-mask, input-otp | TX (MaskedInput) | **later**: OAuth codes are the host's flow |
| rating, cascade select, tree select | missing | — | — | — | (cascade-select, tree-select) | AC (Rating, *from memory*) | **later**: no agent use found |

### Feedback

| Name | Today | For in Orrery | Terminal (80 · 40 · no colour) | Keys | kouji-ui | Sources | Priority |
|---|---|---|---|---|---|---|---|
| spinner | `progress` indeterminate | "Fetching checks…" | `⠋ label`; ASCII `|/-\` · same · motion, not colour; static `…` when animation is off | none | spinner | all terminal sources | have |
| progress bar | `progress` | Downloads, test counts | `████░░ 12/40` · shorter bar · glyphs and numbers | none | progress-bar | all | have |
| skeleton | host draws a placement's loading state (0088 §5) | Before data arrives | `░░░░░░` rows · same · glyph | none | skeleton | RE (tui-skeleton), SN | **v1** as a `loading` flag on any surface, not a component |
| empty state | missing | "No PRs open. `gh pr create` to open one." | Muted line plus an optional button · same · text | Enter on the button | empty-state | KU | **v1** as an `empty` prop on list/table/tree: every empty says what to do |
| status message | `text` success/error | "✓ Saved" | Tone glyph + text · same · glyph | none | — | IUI (StatusMessage) | have |
| toast | `ui.notify` (host) | Transient news | Host's notices | dismiss | toast | RE (toasters) | **no** as a component: Tier 1 (`toast`, `notify`) |

### Media

| Name | Today | For in Orrery | Terminal | Keys | kouji-ui | Sources | Priority |
|---|---|---|---|---|---|---|---|
| image | `image` | Screenshots, plots | Kitty/iTerm2/Sixel, else half-blocks, else `alt` (0090) | none | — (`<img>`) | RE (ratatui-image), IP (ink-picture), A2, SN, EM, CC | have |
| raster | `raster` | Heatmaps, coverage grids | Cells, else `alt` | none | — | CC | have |
| video / audio | missing | — | Not drawable | play | missing | A2 (Video, AudioPlayer), AC (Media) | **no**: not terminal-drawable |
| svg | missing | Diagrams | Not drawable in cells | none | — | CC (desktop, mobile) | **no**: send `image` |
| frame / webview | missing | Embedding a web page | Not drawable | — | — | EM (frame), CC (Client draws) | **no**: an extension never draws (0085); security |
| embedded terminal | missing | A live shell in a panel | Draws, but takes every key | all keys | — | RE (tui-term) | **no**: captures input; processes are the host's (`bg`, `agentview`) |
| animation / effects | missing | Equaliser, shimmer, rain | Motion | none | — | RE (tui-rain, tui-shimmer), EM (levels) | **no**: animations are the host's wire (0043) |

### Navigation

| Name | Today | For in Orrery | Terminal (80 · 40 · no colour) | Keys | kouji-ui | Sources | Priority |
|---|---|---|---|---|---|---|---|
| menu (action list) | host `actions`, `palette` | An extension's own actions | A selectable list in the panel · same · cursor glyph | ↑/↓, Enter | dropdown-menu, menubar | RE (tui-menu), TX (OptionList) | **v2**: a selectable list covers it; a popup menu would need the overlay |
| breadcrumbs | missing | Where in a tree: `repo › src › lib.rs` | Truncate from the left: `… › lib.rs` · same · `›` | none (links inside, v2) | breadcrumb | — | **v2** |
| shortcut tiles | missing | Quick links | Grid of links · list | Enter | — | EM (links) | **v2**: links in a list |
| command palette, help sheet, key hints | host `palette`, `help`, footer | — | — | — | command-palette | BB (Help) | **no**: the client's and host's own |

### Agent and dev-specific

| Name | Today | For in Orrery | Terminal (80 · 40 · no colour) | Keys | kouji-ui | Sources | Priority |
|---|---|---|---|---|---|---|---|
| file ref | missing | `src/lib.rs:42` that opens in the editor or the ADE | Path with line, middle-truncated `src/…/lib.rs:42` · same · underline | Enter opens, through the host | missing | none of the generic catalogs; Claude Code and our thread draw paths (*inference*: no element) | **v1**: the core noun of a dev panel; a span kind of `text` and a cell kind of `table` |
| changed files (diff stats) | `diff` (one file), host `git` | A branch's or a PR's changes | `M src/lib.rs  +12 −3 ███▒` · stats bar dropped at 40 · status letters `M A D R ??` and `+`/`−` carry it | ↑/↓, Enter opens the diff | missing | Claude Code, our `git` element (host) | **v1**: list of `{status, path, added, removed}`; Enter shows a `diff` |
| command | `Command` node not in `ui.show` | "ran `cargo test`, exit 101" with its output | `$ cargo test` then output, `✗ exit 101` · output wrapped · `$`, ✓/✗ glyphs | Enter folds output | missing | IP (ink-spawn) | **v1**: promote the existing node |
| diff | `diff` | A proposed or past change | 0002 | ↑/↓ | missing | — | have |
| test results | missing | Pass/fail counts and failing tests | Composes: stat tiles + a tree of suites + code for the failure · same · glyphs | fold, Enter opens a file ref | missing | — | **v2**: composable from v1 parts; a dedicated one later if every CI extension rebuilds it |
| PR / issue card | missing | Title, number, state, checks | Composes: box + badge + key-value + task | — | card | — | **v2**: a composition, documented as an example |
| stack trace | missing | An error's frames | Code + file refs per frame | Enter opens a frame | missing | — | **v2**: code and file refs first |
| cost / usage meter | host `cost`, `ctxmeter`, footer | An extension's own spend (an API it calls) | stat tile + gauge | none | — | — | **no** new kind: stat tile + `chart` gauge |
| tool card | host `toolcard` | — | — | — | — | — | **no**: a tool call's state (running, denied, approved) speaks for the host; an extension could fake one |
| approval / consent | Tier 1 `consent`, `editapprove` | — | — | — | — | — | **no**: spoofing an approval is the attack (Tier 1) |
| agent status, model picker, session tree, plan, todos, mentions | host elements | — | — | — | — | — | **no**: host screens over host state |

## 4. What not to add, and why

- **Host-only Tier 1.** Banner, thread, message, status, dock, consent, input, footer, trust,
  toast, retry, update, exit, notify, mode, agentview, the overlay and the layout. They speak for the
  host or the policy engine; an approval, a tool state or a "trusted" mark that an extension could
  draw is a spoof. Tool cards and edit approvals belong here even though they are not in
  `TIER1_ELEMENTS` today.
- **Where things go is the host's.** Modals, drawers, sheets, split panes, popovers and toasts are
  placements (0087, 0088) or Tier 1, not components.
- **Not terminal-drawable.** Video, audio, svg, web frames, colour pickers, gradients, hover
  tooltips, drag-and-drop (kanban), big text at 40 columns.
- **Captures input meant for the prompt.** An embedded terminal, a global key handler, an
  auto-focusing field. Every v1 input takes keys only while focused, never takes focus on arrival,
  and gives it back on Esc.
- **Security.** File pickers (the file system is the host's, through `@` mention); links and file
  refs open only through the host, and the shown target is the real one; no copy to the clipboard
  without a key the person pressed; no `view`-style code (0085: an extension never draws).
- **Duplicates.** Quote (markdown), spacer (`gap`), pagination and search (props on list/table),
  skeleton and empty state (props, not components), confirm (`question`).

## 5. Proposed v1: 32 component ids

New ones in **bold**; "widened" means a kind we have gains props.

**Layout (6)**
- `row`, `column`: `stack` widened with `weight`, `gap`, `wrap`, `max_rows`: every catalog starts here, and 40 columns needs `wrap`.
- **`box`**: titled border; the most common container in every source.
- **`tabs`**: narrow placements need more than one view.
- `collapsible`: have in `stack.collapsed`; expose the existing node.
- **`divider`**: one line, no risk.

**Text (8)**
- `text`, widened with inline `spans` (bold, dim, code, kbd, file ref, elapsed): one line, mixed meaning, no colour needed.
- **`heading`**: structure that reads without colour.
- **`link`**: PRs, CI runs, docs; opened through the host.
- **`badge`**: status in a word, also inside table cells.
- **`callout`**: where "the fix" is said.
- **`kv`**: config, env, metadata; reflows at 40 where a table cannot.
- **`code`**: snippets with line numbers and highlighted lines.
- `markdown`: have.

**Data (7)**
- `table`, widened with `align`, `priority`, row `action`, `empty`, `loading`: the workhorse.
- **`list`**: bulleted, numbered, selectable; promote the `List` node.
- `tree`, widened with a selection action.
- `stream`, widened with `level` and `ts` per line: logs.
- `chart`: have (0090).
- **`stat`**: label, value, delta; usage and CI panels open on numbers.
- `task`: have; also the vertical pipeline.

**Inputs (5)**
- **`button`** (and a row of them): promote the node; extensions have no action today outside a form.
- `form`, widened: `placeholder`, `pattern`, `error`; number `min`/`max`/`step`; choice `multi` and a radio hint; toggle style for `bool`.
- **`textarea`**: commit messages, PR bodies.
- `question`: have; confirm and pick-one.
- `progress`: have; bar and spinner.

**Media (2)**
- `image`, `raster`: have (0090).

**Agent and dev (4)**
- **`files`**: changed files with status and `+/−`; Enter shows a `diff`.
- `diff`: have.
- **`command`**: promote the node; a command, its output, its exit.
- `custom`: have; the door for anything else (0085, 0086).

File refs and `kbd` ride on `text` spans and `table` cells, so they add no kind. `empty` and
`loading` are props every data kind takes.

## 6. Limits

- **Adaptive Cards** was listed from memory: the explorer redirected to a page that returned 404 and
  the Microsoft Learn schema page only links back to it. Badge, Rating and the 1.6 additions are
  unverified.
- **Ink packages, Bubbles, Textual, @inkjs/ui** were read from their READMEs and gallery pages, not
  from code. Bubbles' `tree` and `cursor` directories are listed with no description; Textual's
  gallery page was truncated near its end (Tree read from the table of contents).
- **ratatui 0.30 ↔ `ratatui-widgets` 0.3.2**: the mapping is *inference* from docs.rs showing the
  latest `ratatui-widgets`; the list was not checked against a 0.30 lockfile.
- **kouji-ui** was listed from the folder names on its `main` branch, not by reading each component.
  Whether `select` takes multiple values, what `editor`, `overflow` and `typography` cover, and
  whether `input-group` serves search are *inference* from the names.
- **Snaps' `Selector`** as a multi-select and **A2UI's** unspecified properties (Image, Tabs, Modal,
  DateTimeInput, Slider) were not checked beyond the pages cited.
- **Empryo**'s blocks are from its docs page; nothing was run. Morphs are desktop-only, so its
  terminal drawing is not evidence for ours.
- **Terminal drawings** in §3 are designs, not measurements: no mockup or ConPTY run backs them.
  Each v1 component needs its board in `design/` at 80 and 40 columns before it is built.
- **Ink and the web shell** were not checked for whether they already draw the host-only `List`,
  `Button`, `Command` and `Collapsible` nodes; promoting them assumes they do (*inference* from
  0085: every first-party client draws every core element).
- **Data binding by JSON Pointer** and the `orrery/1` catalog name come from the brief; neither is
  in the code on this branch yet, so how props bind is not covered here.
