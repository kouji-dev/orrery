# Settings › Cost: what the app and your extensions asked your agent

Item: `Fmya0u7zzism0`. Second of three runs of the ask service: the service and its record
([model-service.md](model-service.md), whose last section wins), **this panel**, then the call for extensions.

Paths are under `harness/` unless they start with `docs-site/`, `design/`, `docs/` or `product/`. Code was read on
2026-12-31 in the worktree `improvements` (branch `orrery-loop`, run 25 uncommitted in it). Nothing was built or run,
except the colour check of §6.5.

**Read §6.1 before the service is built.** It names what the record must hold from its first line. A line written
without those fields cannot be repaired later.

## 1. Problem

| Who | Today | Done means |
|---|---|---|
| A person on a plan | The app spends from the plan and nobody can say on what | Settings › Cost shows tokens, questions and what it would have cost with a key, over a day, a week, a month or a year |
| A person who signs in with a key | Sees it on the bill, mixed with everything else | Sees what part of it the app asked for |
| Someone with extensions that ask | Cannot tell which one spends | Each is named, in the chart and in the list |

The user's words that decide: "a chart display over time", "KPI tiles on the top", "an estimation of price based on
which models have been used, input, cache", "the cost would take a dialog dimensions", "no restriction for now".

So: tiles, chart, list, in the size of the Settings dialog. No number for a day, no switch, no question.

Limits of the work: config is the setup (0003), and this panel adds no key: there is nothing to set. Nothing on the UI
thread. Nothing read, watched or kept while the page is closed. The app knows no agent by name (0148).

What sank the old view (0185) and must not return: guessed numbers, and a page that stays empty.

## 2. Patterns found (checked 2026-12-31)

| Candidate | What it is | Fits |
|---|---|---|
| **`nsh/base/plot`**, in nsh 0.6.1, which the app already links | `Plot` with `Bar` (`stack`), `PlotAxis`, `Grid`: drawn natively, no JS per point; a tooltip slot kept inside the plot; one keyboard stop with ← → Home End Esc; `accessibilityLabel` and `accessibilityValue`, and a screen reader's increment and decrement step the rows (`nsh-base-0.6.1/src/plot/mod.rs`, `keys.rs`, `bar.rs`) | Yes. On by default (`Cargo.toml`, feature `plot`), served as a submodule of the set the window registers (`clients/app/src/window.rs:522`, `:545`, `:853`) and the build compiles with (`clients/app/build.rs:13`). Chosen |
| The catalog's `chart` (`clients/app/ui/catalog/node.tsx:132`, drawn in cells by `desktop.tsx:633`) | One text line per value, `█` repeated | No: 30 days by 3 callers is 90 lines, no stack, no axis |
| Boxes (`View` with a height), as the idea's card draws it | Up to 31 × 5 boxes | Works, but the axis, the tooltip, the keys and the screen reader are ours to write |
| `Canvas` (as `Icon` uses it) | Draw it all | The same, and nothing in it can be read or focused |
| `TableView`, `Seg`, `Pick`, `Empty`, `Notice`, `Loading` (`clients/app/ui/sdk/ui.tsx:1930`, `:929`, `:1719`, `:2007`, `:1114`, `:2151`) | The kit's parts | Yes, all as they are |
| `Cache` and `file_stamp` (`clients/app/src/cache.rs`) | A value kept while its file's time and size hold | Yes, for the parsed record |

What would change the choice of `plot`: its import not resolving in the shell's build. Then boxes, same screen, and the
keys and labels of §6.7 written by hand. **First step of part B is that import, before anything else.**

## 3. Impact

| Area | What changes |
|---|---|
| The service (run before) | §6.1: fields, the fold into days, one event. Nothing else |
| App host | `clients/app/src/ask_usage.rs` (new, reads and sums), one handler in `clients/app/src/host.rs` beside `orrery.launchers` (`:784`) |
| Shell | One page in Settings (`clients/desktop/ui/screens/settings.tsx:56-142`), its own file, and a file of pure functions |
| Kit | `ds.series`, four colours for each theme (`clients/app/ui/sdk/ui.tsx:50`, `:139`) |
| Config, manifest, CLI, node, wire, TUI, views' SDK | Nothing |
| Decisions | One proposed, 0213: amends one consequence of 0185. No invariant moves |
| Platforms | The desktop app only. `orrery` in a terminal has no part of it: `/cost` there is about its own session and stays |

## 4. Options

Who sums:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| A. The host reads and sums on a thread, the shell gets one small answer | 5 | 5 | 5 | 5 | 4 | 5 | **29** |
| B. The shell gets every line and sums | 4 | 3 | 1 | 4 | 4 | 5 | 21: 16,000 lines parsed on the UI thread |
| C. The service keeps running sums in memory | 4 | 3 | 5 | 5 | 2 | 3 | 22: work for a page nobody opened |

Where the price is worked out:

| | Solves | Fits | Simple | Undo | |
|---|---|---|---|---|---|
| A. By the service, when it writes the line; the panel only adds up | 5 | 5 | 5 | 5 | **20** |
| B. By the panel, from tokens and a table | 2 | 4 | 3 | 4 | 13: an old total changes when a price does, which the item forbids |

Which day a question belongs to:

| | Solves | Fits | Simple | Undo | |
|---|---|---|---|---|---|
| A. The local time and its offset are in the line; the day is the first ten characters | 5 | 4 | 5 | 5 | **19** |
| B. UTC in the line, the reader's zone applied later | 3 | 5 | 2 | 5 | 15: a total for a whole day cannot be cut again after a trip or a time change |

## 5. Decision

| # | Choice | Why | What we give up |
|---|---|---|---|
| 1 | The chart is `nsh/base/plot`, stacked bars, tokens only | It brings the axis, tooltip, keys and screen reader. One axis: price is in the tooltip and the legend | Price has no curve of its own |
| 2 | The host sums and answers one page of 50 rows; the shell draws | The window never parses the record | A page turn is one call |
| 3 | The price is the one written with the line, never worked out again | "Keep the price of the day" | A model priced later stays without a price for its old questions |
| 4 | Today that price is only the one the CLI names. `[prices]` and the providers' sheets are **not** read in this run | See §6.3: no agent that can be asked today needs them, and the sheets are out of the app's reach | An extension's launcher that names no cost shows no price |
| 5 | Ranges end today: Day (today, 24 hours), Week (7 days), Month (30 days), Year (12 calendar months). Opens on Week, split by who asked | Never more than 30 bars, so each has 24 points at most and can be hit | No going back to an earlier week. The list still pages back |
| 6 | No Export button. It is on the card, not in the user's note, and the item says "It only shows" | The record is JSON, one object a line, and the page names its path | A spreadsheet needs one step more |

## 6. Design

### 6.1 What the record must hold (for the service, from its first line)

Against `model-service.md` §6.7 and its last section:

| # | Missing or unclear there | What the service writes | Why it cannot wait |
|---|---|---|---|
| 1 | `at` has no zone rule | `at` in **local time with its offset**: `2026-12-30T14:31:02+01:00`. `chrono::Local`: `chrono` is already in the app's tree through `nsh-core`, so naming it in `clients/app/Cargo.toml` adds no crate. Rust's own library has no local time, and Orrery has none today (`log.rs:427` and `update.rs:371` are UTC) | A day's total cannot be cut again |
| 2 | Nothing says who paid | `pay`: `"plan"`, `"key"` or `"other"` (Bedrock, a base URL), from the same check the first-use dialog uses. Left out when not known | "Your plan is not billed" is a lie for a question that a key paid |
| 3 | What `in` counts is not said | `in`, `cached` and `written` **do not overlap**: fresh, read from the cache, written to it. That is what Claude Code's pointers give. A CLI whose input includes the cache (Codex) has it taken out before the line is written | A total would count the cache twice |
| 4 | A number the CLI did not give | The field is **left out**, never `0`. Characters over 4 only for a question that was answered, with `exact: false`. A failed one with no numbers has none | `0` and "not said" are different, and a guess for a call that never ran is a false number |
| 5 | `model` | The model that ran (settled there), left out if the CLI does not name it. With several in one answer, the one with the most output; the cost is the whole | The split by model |
| 6 | The shape of a day's total | `{ "v": 1, "day": "2026-10-03", "who", "agent", "model", "pay", "n", "failed", "silent", "about", "unpriced", "in", "out", "cached", "written", "cost" }`. `silent`: no tokens reported. `about`: `exact` false. `unpriced`: no cost. One row for each day, caller, agent, model and way of paying | Without the counts a total cannot say it is partly a guess |
| 7 | How lines become totals | `<home>/usage/ask-days.jsonl`, first line `{ "v": 1, "folded": "2026-10-03" }`: every line of `ask.jsonl` up to that day is already in it. At 4 MB, whole days go in, oldest first, until the file is under 2 MB; **never today or yesterday** unless it passes 16 MB. Days older than 400 are dropped. Order: write the days (temporary file, rename), then rewrite the lines | A crash between the two would count a day twice; the first line stops that |
| 8 | A line cut by a crash | Before its first write in a run, the service adds a line break if the file does not end with one | Else the next good line is lost with the cut one |
| 9 | Nobody hears of a write | After each write, `shell.send("ask.recorded", {})` | The open page would have to look every few seconds |

`ask.1.jsonl` of §6.7 is not used. `ms` and `effort` stay; the panel does not show them. `cost` stays in dollars.
A question counts once its program started: the answer codes that start nothing are not in the record, as §6.7 says.

Size: a line is about 260 bytes, a day's row about 230.

| Use | Lines | Totals | Range the list covers |
|---|---|---|---|
| 200 questions a day | 4 MB in 80 days | 3 rows a day, 250 KB a year | 40 to 80 days |
| One every 5 s, all day (17,000) | 4.5 MB a day, so 9 MB with yesterday | The same | 2 days |

A year needs only the totals: about 1,100 rows at 3 a day.

### 6.2 The call

`orrery.ask.usage`, on the shell's channel only (no view and no agent can reach it):

| In | |
|---|---|
| `range` | `day`, `week`, `month`, `year` |
| `by` | `who`, `model` |
| `who?` | An id of `asked`: the list shows only its questions |
| `page?` | From 0, 50 rows each |
| `done?` | `true`: the page closed. The host drops what it kept and answers `{}` |

```jsonc
{
  "from": "2026-12-24", "to": "2026-12-30",
  "total": { "n": 212, "failed": 4, "silent": 1, "about": 0, "unpriced": 29,
             "in": 381000, "cached": 168000, "written": 0, "out": 57000, "cost": 1.42, "keyCost": 0.40 },
  "series": [ { "id": "app", "title": "Orrery", "tokens": 402000, "cost": 0.31 },
              { "id": "ext:backlog", "title": "Backlog", "tokens": 130000, "cost": 0.90, "removed": true },
              { "id": "", "title": "2 others", "tokens": 9000 } ],
  "buckets": [ { "at": "2026-12-24", "v": [22000, 6000, 0], "n": 31, "cost": 0.12 } ],
  "asked": [ { "id": "app", "title": "Orrery", "n": 140 } ],
  "unpriced": [ "some-model" ],
  "rows": [ { "at": "2026-12-30T14:31:02+01:00", "who": "app", "title": "Orrery", "what": "session-line", "tier": "simple",
              "agent": "claude", "model": "claude-haiku-5-5", "in": 1900, "cached": 800, "out": 60, "cost": 0.002,
              "exact": true, "result": "ok" } ],
  "rowsTotal": 212, "linesFrom": "2026-11-03", "skipped": 0, "file": "~/.orrery/usage/ask.jsonl"
}
```

| Rule | How |
|---|---|
| Time | "Today" and the list of days come from `chrono::Local` in the host. The shell does no date arithmetic. `at` of a bucket is `2026-12-30T14`, `2026-12-30` or `2026-12` |
| Buckets | Every hour, day or month of the range is there, empty ones too |
| Series | The four with the most tokens over the **whole** record, in that order, then the rest as one. The order is settled when the page opens and kept until `done`, so neither a range nor a new question repaints a bar |
| `title` | The extension's, from `Core::installed()`; not installed any more: its id, and `removed` |
| `cost` | The sum of the lines that have one; left out when none has. `keyCost`: the part with `pay` = `key` |
| `linesFrom` | Set when the range begins before the first single line |
| Bad `range` or `by` | Refused with the words it takes |

### 6.3 Prices

| Source | Can the app use it | In this run |
|---|---|---|
| The CLI's own estimate (`/total_cost_usd` of Claude Code) | Yes: in the answer the service reads | Yes. It is an estimate made with the prices of that day, so the line's date is the price's date |
| `[prices."<model>"]` of `config.toml` (`core/crates/orrery-config/src/validate.rs:223-243`): `inputPerMillion`, `outputPerMillion`, `cachedPerMillion`, whole millionths of a dollar, **no date** | Readable, but the sum and the match on `prefix*` are in `orrery-kernel/src/budget.rs:142-250`, which the app does not link | No |
| What a provider declares (`PriceSheet`, `orrery-ext-api/src/def.rs:427`, with a source and a date) | No: it is code inside each provider's process (`orrery-ext-provider-anthropic/src/prices.rs`), not in its `orrery.toml`. The app would have to start it | No |

Claude Code is the only agent the service can ask today, and it names its cost. The second source comes in the same
change as the first launcher that names tokens and no cost (Codex): `Price::micro_usd` and the match then move from the
kernel to `orrery-ext-api`, beside `ModelPrice`, and **the service** prices the line. The panel changes nothing. The
kernel's `Usage` counts cache reads inside the input, so that call passes `in + cached + written` as input.

### 6.4 Reading

| Part | Rule |
|---|---|
| Where | A thread, as every handler beside it (`host.rs:784-800`) |
| Neither file is there | `total.n` = 0, at once. No folder and no lock file is made |
| Order | Under `atomic::locked` (`orrery-config/src/atomic.rs:90`), the days, then the lines: a fold in between would hide a day. The service's write waits a few milliseconds on its own thread |
| Kept | The parsed rows in one `Cache` of one key, stamped with both files' time and size. Gone at `done` |
| A line of a day already folded | Left out |
| The last line has no line break | Being written, or cut: left out, not counted |
| A line that is not JSON, has another `v`, or lacks `at` or `who` | Left out and counted in `skipped` |
| A day later than today (the clock moved) | Left out of the tiles and the chart; it stands in the list |
| A file that cannot be opened | The call is refused with the file and the system's words |
| Numbers out of range, negative, or a cost that is not finite | Taken as not reported |

### 6.5 The page

Settings' dialog is 880 by 640 (`MODAL_W.lg`, `sdk/ui.tsx:729`; `Frame`, `addons.tsx:22`), its nav 212. That leaves a
body of **630** points. In the smallest window (640 by 400) the body is **358**. The page scrolls in the `Scroll`
Settings already gives it; nothing of its own scrolls.

Nav: `cost`, "Cost", after "Your agent", icon `timeline` (the app has no `chart-gantt`). Its line: "What Orrery and
your extensions asked your agent".

| From the top | What | Size |
|---|---|---|
| Range | `Seg` Day, Week, Month, Year. At the right, dim: `24 to 30 December` | 28 |
| Tiles | Five, 119 wide, 8 between: label 12, number 18 bold, a line of 12 under it | 72 |
| Chart | A box: title and "split by" with `Seg` Who asked, Model; the plot; the legend | 236 |
| List | "Questions", the count, `Pick` "All who asked"; `TableView`; "1 to 50 of 212" with Newer and Older | 50 rows at most |
| Foot | Dim lines, only those that apply | |

Tiles:

| Tile | Number | Line under it |
|---|---|---|
| Tokens | `in + cached + written + out` | `212 questions`, or `212 questions, 4 failed` |
| Input | `in + written` | Its share |
| From the cache | `cached` | `costs less` |
| Output | `out` | Its share |
| Estimated price | `$1.42`. No cost at all: `–` | `your plan is not billed` when every priced question has `pay` = `plan`. `$0.40 of it on your key` when some have `key`. Else `an estimate` |

A tile that holds a count Orrery made has `≈` before its number, and the foot says how many questions.
Numbers: `940`, `1.9k`, `606k`, `1.4M`; whole in the tooltip. Price: two decimals; under one cent, three; under a tenth
of a cent, `<$0.001`.

The chart:

| Part | Rule |
|---|---|
| Plot | 150 high, 44 left for the axis, 18 under. Band scale with `maxBandWidth: 24` and a gap; the top of the last bar rounded by 4; 2 points of the ground between two parts (a stroke in `ds.panel`) |
| Left axis | 3 ticks, `0`, `50k`, `100k`; hairlines of `ds.hair` |
| Under it | Day: 0, 6, 12, 18. Week: every day (`24 Dec`). Month: every 7th. Year: `Jan` to `Dec`; every second one at 358 |
| Tooltip | `tooltipContent`, in the kit's raised box: the day in full, each series with its swatch and whole count, then questions and price. An empty day: `Nothing asked` |
| Colours | New `ds.series`. Dark `#a855f7 #1a9db0 #c2702a #3f7fe0`; light `#8236c4 #0085a5 #b04f12 #1f5fc0`; "others" is `palette.d` |
| Legend | Swatch, name, tokens, price: `Backlog 130k $0.90`. Not installed any more: `backlog, removed` |

The colours are measured, not chosen by eye: both sets pass the data-visualization check on `#17181a` and `#e8e8e8`
(lightness, chroma, colour blindness, contrast). The tokens the app has fail it: `lv` and `ch` side by side are 11.8
apart where 15 is needed, and `ok`, `at` and `er` mean a state.

The list has five columns, not the card's eight: 630 points do not hold eight with their 24 of padding.

| Column | Width | Holds |
|---|---|---|
| When | 120 | `14:31` today, else `30 Dec 14:31`, with the year when it is another |
| Asked | the rest | First line: who. Second, dim: `Session line · claude-haiku-5-5` |
| In, Cache, Out | 72 each | `1.9k`, `≈1.9k` when estimated, `–` when not reported. In is `in + written` |
| Price | 72 | `$0.002`, or `–` |

"For what" is the closed word of the record: `Session line`, `Folder line`; for an extension, `Simple work` or `Hard work`.
**The card's "Line of checkout-fix" and "Risks in 12 tickets" cannot be shown**: the record keeps no name of a session
and no words of an extension, on purpose. A failed question has `✕ Timed out`, `✕ Failed`, `✕ Not readable` or
`✕ Cancelled` on its second line, in `palette.er`.

Under a body of 480 points: tiles two in a row (the price takes the whole last one), the range line under its `Seg`, and
the list as rows: who and price, under them the kind and the model, under them `1.9k in, 0.8k cache, 60 out`.

Foot, each only when true:

| When | Words |
|---|---|
| Always | `The price is an estimate made by your agent's own program on the day of each question, as if you paid with a key.` |
| Always | `Not counted here: your own sessions, and an agent that a view started by itself.` |
| `unpriced` | `No price is known for some-model: 29 questions are not in the price.` |
| `about` | `12 questions did not say their tokens. They are counted from the length of the text and marked ≈.` |
| `silent` | `1 failed question did not say what it used.` |
| `linesFrom` | `Before 3 November only each day's total is kept, so those questions are not in the list.` |
| `skipped` | `3 lines of ~/.orrery/usage/ask.jsonl do not read and are left out.` |

### 6.6 States

| State | What shows |
|---|---|
| First opening | `Loading` after 150 ms; under that, nothing, so a quick answer does not flash |
| Another range, split, person or page | The old numbers stay until the new ones are here. An answer that is no longer the last asked is dropped |
| Nothing asked, ever | `Empty`: "Nothing asked yet", "When Orrery or an extension asks your agent something, it stands here with its tokens and price.", and a button "Your agent" that opens that page. No tiles of zeros, no empty chart |
| Nothing in this range | Tiles at 0, the axis with no bars, "Nothing asked in this week". The range stays there to press |
| One day | A week with one bar at its place, 24 wide |
| A year | 12 bars, from the totals and the lines together |
| Every question failed without numbers | Tokens `–`, price `–`, the count, and the list with each failure |
| The file cannot be read | `Empty` with `tone: "error"`, the words, "Try again" |
| Asked while open | `ask.recorded` reads again, at most once in 2 s, the last one never missed. The list follows on its first page; on a later page only tiles, chart and count move, so no row slides away under the eye |
| Midnight while open | The next question or press moves the range. Nothing runs for it |

### 6.7 Keys, screen reader, no colour

| Need | How |
|---|---|
| Reach it | As every page of Settings; Tab goes range, chart, split, person, Newer, Older |
| The chart | One stop. ← → step the bars, Home and End the ends. Esc first lets go of the bar, then closes Settings: `plot` binds Esc only while a bar is chosen (`keys.rs`) |
| Screen reader, the chart | Label: "Tokens each day, 24 to 30 December, by who asked. Most on 29 December: 73 thousand." Value, on each step: the tooltip's words in one sentence |
| Screen reader, the numbers | Each tile has one label ("Tokens, 606 thousand, 212 questions"). The list is the chart's table. `≈` is read as "about" |
| No colour | Nothing is told by colour alone: the parts of a bar are in the legend's order, the tooltip and the legend give names and numbers, a failure has ✕ and its word |
| Motion | None: bars do not grow. `motion` is left out |

### 6.8 Failure paths

| Case | What happens |
|---|---|
| Two windows on one home | The other window's questions show at the next reading: its event reaches only its own shell |
| A question ends while the host sums | The stamp differs, so the next reading makes it again; the event asks for it |
| The person deletes the files while it is open | The next reading says "Nothing asked yet" |
| An extension updated with another title | The new title everywhere: the record keeps the id |
| Another extension with a removed one's id | It takes over its history. Said in Limits |
| Travel, summer time | Each question keeps the day it had where it was asked. The hour that comes twice is one bar |
| No zone can be read from the system | UTC, as `chrono` answers |
| A newer app wrote `v: 2` | Those lines are left out and counted |

### 6.9 Security

| | |
|---|---|
| Trusted | The host's own service, the only writer |
| Not trusted | The bytes in the file (another program may write it), the model's name from a CLI, an extension's title |
| Where they meet | `ask_usage.rs`: typed fields, 200 characters at most for a name, control and direction characters taken out with the service's `clean`; drawn as text |
| Who can call it | The shell alone. Not views, not `orrery command`: how much a person spends is theirs |
| Never there | A prompt, an answer, a session's name, a folder |

## 7. Shared patterns

| Pattern | Change | Where |
|---|---|---|
| New: **a number that was not given is left out, never zero, and a guess carries its mark** | For `product/patterns.md` | The record, the totals, this page; next, any usage shown to a person |
| New: **a day is the person's own**: local time with its offset in the line, the day is its first ten characters | For `product/patterns.md` | The record |
| `Cache` and `file_stamp`; `atomic::locked` | Used as they are | `ask_usage.rs` |
| `ds.series` | Four colours, in that order, for things without a state | This chart, and any later one |

## 8. Tasks

Three parts at the same time, sharing no file; the wire is §6.2. The boards of C come before B draws. Tests are written
and compiled with the code and run once at the end of the run.

| Part | Files | Steps |
|---|---|---|
| **A. Host** | `clients/app/src/ask_usage.rs` (new), `clients/app/src/host.rs`, `clients/app/src/lib.rs` | 1. `Line`, `Day`, the reader. 2. `summary(days, lines, ask, now) -> Value`, pure, `now` given. 3. The cache and `done`. 4. The handler |
| **B. Shell** | `clients/desktop/ui/screens/cost.tsx` (new), `clients/desktop/ui/cost.ts` and `cost.test.ts` (new), `clients/desktop/ui/screens/settings.tsx`, `clients/app/ui/sdk/ui.tsx` (`ds.series`), `clients/app/ui/nsh-host.d.ts` (`declare module "nsh/base/plot"`), `clients/desktop/tests/settings_cost.rs` (new) | 1. Import `Plot` and build: it stops here if it does not resolve. 2. `cost.ts`: numbers, prices, dates, the foot's lines, the chart's words. 3. The page. 4. The event. 5. Under 480 points |
| **C. Paper** | `design/desktop/desktop.dc.html`, `design/design-system/components/bundle.js`, `design/design-system/tokens.json` and `tokens.css` with their copies in `design/ds/orrery/`; `harness/docs/decisions/0213-*.md`, `harness/docs/vision.md` §5; `docs-site/use/desktop.md`; `product/patterns.md`; `clients/desktop/CHANGELOG.md`; `docs/plans/20-videos-pipeline.md` | Boards first |

If the service was built without §6.1, that comes first, as a change to the service before anybody has a record.

## 9. Targets

| Target | Today | With it | Checked by |
|---|---|---|---|
| Work while the page is closed | None | None: no read, no timer, nothing kept | `nothing_is_kept_after_the_page_closes` |
| 16,000 lines and 1,100 totals, first answer | – | Under 200 ms, off the UI thread, release build | `ask_usage.rs`, timed by hand once |
| Another range, same file | – | No file read | `a_second_range_reads_no_file` |
| The answer | – | Under 40 KB | `the_answer_is_small_for_a_year` |
| Rows drawn | – | 50 at most | `settings_cost.rs` |
| Readings while questions come | – | One in 2 s at most | `cost.test.ts` |
| A total after a price changed | – | The same to the cent | `an_old_total_does_not_move` |

| Where | Tests |
|---|---|
| `ask_usage.rs` | `an_empty_home_answers_nothing_and_makes_no_file` · `the_tiles_add_up_and_the_cache_is_not_counted_twice` · `a_question_belongs_to_the_day_it_was_asked_in` (two offsets, a 25-hour day) · `a_year_adds_totals_and_lines` · `a_folded_day_still_in_the_lines_counts_once` · `a_cut_last_line_is_ignored_and_a_bad_line_is_counted` · `a_missing_number_is_missing_and_never_zero` · `a_failed_question_counts` · `a_model_without_a_price_is_named` · `only_a_key_is_called_billed` · `the_fifth_caller_goes_to_others_and_no_range_changes_the_order` · `a_removed_extension_keeps_its_id` · `one_person_filters_the_list_and_not_the_tiles` · `a_date_after_today_is_only_in_the_list` · `an_old_total_does_not_move` |
| `cost.test.ts` | `tokens_and_prices_in_words` · `each_foot_line_shows_only_when_true` · `the_chart_in_one_sentence` · `an_older_answer_never_replaces_a_newer_one` · `events_read_once_in_two_seconds_and_the_last_is_not_lost` |
| `tests/settings_cost.rs` (the real window, a record written by the test) | `cost_shows_tiles_a_chart_and_the_list` · `cost_with_no_record_points_to_your_agent` · `cost_fits_the_smallest_window` · `the_arrow_keys_walk_the_bars_and_escape_lets_go_first` · `a_question_asked_while_open_appears` · `a_later_page_does_not_move` · `a_record_that_cannot_be_opened_says_so` |

No paid call: the tests write the record themselves. By hand, in the running app: both themes, 640 by 400, a year.

## 10. Way back

| To undo | How |
|---|---|
| The page | Delete `cost.tsx`, `cost.ts`, `ask_usage.rs`, the handler and the nav entry. The record goes on |
| The history | Quit and delete `<home>/usage/`. The page then says nothing was asked |
| An older app on the same home | Has no page; what it wrote or did not write is as the service's own file says |
| A new field in the record | It is added beside the others; `v` changes only when a field changes its meaning |

## 11. Limits (for the docs page)

- It counts what Orrery and your extensions asked through Orrery. Your own sessions are not in it, and neither is an agent that a view with the right to start programs ran by itself.
- The price is an estimate. On a plan nothing of it is billed; with a key the bill is the company's, not this number.
- A model whose program names no price shows none, and prices set in `config.toml` are not used here yet.
- A price is kept as it was. Setting one later does not change old questions.
- Tokens are exact only when the agent's program says them. Others are marked ≈ and do not hold what the program adds by itself.
- A failed question may have used tokens it did not report. It is counted as a question.
- Single questions are kept while the file is small (about 16,000 of them, always at least today and yesterday), days for 400 days. Older ones are gone.
- A question belongs to the day on your computer's clock when it was asked. A clock set wrong puts it in the wrong day.
- It does not say which session or ticket a question was about: names and texts are never recorded.
- An extension you removed stays under its id. Another one with the same id takes over its history.
- Four names have a colour; the rest are "others" in the chart. The list has them all.
- No way to look at an earlier week in the chart, no export, no limit you can set.
- A second window's questions show at the next reading.
- Cost: the record is parsed into memory while the page is open (about 5 MB at most in usual use), and nothing after.

## 12. Boards, docs, clip, decision

| | |
|---|---|
| Boards | In `design/desktop/desktop.dc.html`, a section `#settings-cost` after `#settings-new-session` (`:485`), with the same frame and "not built" until B is in. Stills: a week with three callers and its tooltip; split by model, one without a price; nothing asked yet; one day; a year; a failed and a `≈` row; cannot be read; the body at 358; the same with no colour. The nav gains the entry on each Settings board, from the one place in `bundle.js`. No new board file |
| Differs from the card | Week for "2 weeks" (the item's words), two lines for who and what, no Export, the app's own icon |
| Docs | `docs-site/use/desktop.md`: "What Orrery asked your agent" after "Your agent", with where the files are, how to delete them, and §11. `reference/config-keys.md`, `cli.md` and `environment.md`: nothing new |
| Clip | None: the desktop app is not recordable yet. Plan 20 gets the row `desktop-cost` |

Decision **0213** (0210 to 0212 are taken by run 25 and by designs ahead; check when building),
`0213-what-the-app-itself-asks-has-a-cost-shown.md`, **proposed**, amends 0185:

1. 0185's consequence "No cost per session anywhere in the app" stays true for sessions. What the app and its extensions ask by themselves is shown, in Settings › Cost.
2. Each question keeps the price it had on its day; a price is always called an estimate, and none is made up.
3. A number that was not reported is shown as missing, or marked when Orrery counted it.
4. The panel shows. It has no limit, no switch and no question.

## 13. The attack on the design

By the author, once: a subagent starts none.

| Attack | Settled |
|---|---|
| "Your plan is not billed" would be said to somebody whose key pays | True of the card. `pay` is in the record (§6.1, 2), and without it the tile says "an estimate" only |
| Tokens counted twice when the input includes the cache | §6.1, 3, and a test |
| A crash while days are folded counts a day twice | The `folded` line and the order (§6.1, 7) |
| At one question in 5 s, 4 MB is under a day and the Day chart would have holes | Today and yesterday are never folded |
| A failed start would get an estimated input that nobody was charged for | Left out; the count stays |
| Ranking callers by the range repaints a bar when the range changes | Ranked over the whole record, once an opening |
| The list slides while someone reads page 3 | Only the first page follows |
| `[prices]` is asked for by the item and left out | Yes, on purpose (§6.3): dead code today. Question 1 |
| `plot` is new to this app | It is, and it is the riskiest part. The import is the first step, with boxes as the way out |
| A plain table would do | The user asked for the chart and the tiles |

## 14. Not verified

- `import { Plot, Bar, PlotAxis, Grid } from "nsh/base/plot"` in the shell's build and window: read in nsh's source, never compiled here. `clients/app/src/compile.rs:60-80` lists primitives by module and has no line for it.
- How a stroke between stacked bars looks, whether only the top part of a stack can be rounded when the top series is 0 that day, and the plot at 125 % and 150 % scaling.
- That the plot's Esc wins over the dialog's, which is bound with `when: "always"` (`sdk/ui.tsx:735`).
- That Headless can press the arrow keys on a plot and read its value.
- That `chrono`, as `nsh-core` turns it on, has its `clock` feature in every build of the app.
- That Claude Code's usage pointers do not overlap: from the service's design and the API's docs, not from a run.
- How the service tells a plan from a key: its design says the dialog shows it, not where the value comes from.
- The 200 ms and the 5 MB are estimates.

## Open questions for the user

1. `[prices]` waits for the first agent that names no cost (Codex cannot be asked yet). Agreed, or build it now for extensions' own launchers?
2. The list cannot say "Line of checkout-fix" or "Risks in 12 tickets": the record keeps no names and no words of an extension. Keep it so?
3. No Export button in this run. Agreed?
4. The price of a model set later does not reach old questions. Agreed?

## Its questions, settled by the builder

- `[prices]` waits for the first agent that names no price; until then such a question says "no price known".
- The history names the kind of work ("a session's line") and who asked, not the session's name or an extension's words: the record never holds text. The card's two examples are redrawn on the board.
- No Export: the note does not ask for it, and the record is a file one can open.
- A price stays as it was on the day of the question.
