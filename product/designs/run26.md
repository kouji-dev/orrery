# Run 26: the app asks your own agent, what that costs, and a folder an extension fills

| Item | Design | Built now | Left out, and why |
|---|---|---|---|
| `Fmya0u7x6ffue` The app asks your own agent for a sentence | [model-service.md](run26/model-service.md), and [sidebar-lines.md](run25/sidebar-lines.md) section 7 for the lines it writes | The service, off until the person says yes; its first caller, the lines of folders and sessions; Settings › Your agent | pi, answers by schema, `order`, `ask.cancel`, `orrery.ask` on the shell's channel (it has no caller). Views asking an agent: the person's review skipped it (`Fmya0u8298yzx`) |
| `Fmya0u7zzism0` Cost panel in Settings | [cost-panel.md](run26/cost-panel.md) | All of it | `[prices]`, Export |
| `Fmya7qopelltm` An extension can have a folder of its own | [extension-folders.md](run26/extension-folders.md) | Run A, with Browser | Run B, an extension that runs once: when a second extension needs it |

In each design the section "The attack on the design" and the settled answers override what stands above them.

**The service is built off.** Anthropic's terms on asking through a person's plan are not for the loop to settle: nothing
is asked before a yes in the dialog, no footer line offers it, and no release switches it on by default.

## Decisions, all proposed

`0213` the app asks the person's own agent, and writes lines with it · `0214` the Cost panel and its record ·
`0215` a folder an extension fills. Threads (next) take `0216`. The numbers written in the designs are older.

## Names two parts share

| Name | Shape |
|---|---|
| Launcher | `LauncherAsk` in `manifest.rs`, model-service 6.1 without `order` |
| Config | `[new-session.ask] on, agent, timeout, lines = "finish" \| "start" \| "never"`, `[new-session.ask.simple]`, `[new-session.ask.intelligent]` (`agent, model, effort`), `[[folders]] ask = false`, `[[folders]] view = "<ext>:<pane>"` |
| Node | `terminal.notify` + `prompt?`, `answer?`; `terminal.said { terminal }` → `{ prompt?, answer? }` |
| Record (`clients/app/src/ask_usage.rs`) | `pub struct Line {…}` (cost-panel 6.1), `pub fn append(home: &Path, line: &Line) -> io::Result<()>`, `pub fn usage(home: &Path, input: &Value, titles: &dyn Fn(&str) -> Option<String>) -> Result<Value, CallError>` |
| Service (`clients/app/src/agent_ask.rs`) | `Core::ask_agent(&self, ask: Ask, reply)`, `pub fn status(core, input) -> Result<Value, CallError>`, `pub fn again(core)` (Try again) |
| Written lines (`clients/app/src/agent_lines.rs`) | `pub fn write(core, input) -> Result<Value, CallError>`; the list's `folders[].written`, `sessions[].written` (text) and `writtenBy` |
| Shell's channel | `orrery.ask.status`, `orrery.ask.again`, `orrery.ask.usage`, `orrery.lineWrite`; events `ask.recorded`, `ask.changed` |
| Folders | extension-folders 6.11, as it stands |

## Who writes what

| Wave | Part | Files |
|---|---|---|
| 1 | Core | `orrery-ext-api/src/{manifest,proc}.rs`, `orrery-config/src/ade.rs`, `orrery-policy/src/view.rs`, `clients/app/src/layout.rs`, the claude-code `orrery.toml`, fixtures |
| 1 | Node | `orrery-proto/src/terminal.rs`, `orrery-node/src/terminal/*`, `orrery-node/src/cmd/node.rs`, `docs-site/automate/wire.md` |
| 1 | Record and its sums | `clients/app/src/ask_usage.rs` |
| 1 | Places, state | extension-folders 2C |
| 1 | Boards | `design/` |
| 2 | Service and written lines | `clients/app/src/{agent_ask,agent_lines,log,lib}.rs` |
| 2 | Places, host | `clients/app/src/{sessions,extensions,host}.rs`, also the four calls above |
| 2 | Places, SDK and Browser | extension-folders 2B, `clients/app/ui/sdk/app.ts` |
| 2 | Places, drawing | extension-folders 2D |
| 2 | Settings: Your agent and Cost | `screens/{settings,agent-ask-first,cost}.tsx`, `agent-ask.ts`, `cost.ts` |
| 3 | When a line is written, and where it shows | `lines.ts`, `strip.tsx`, `menus.ts`, `rail.tsx` |
| 3 | Paper | docs, decisions, changelog, patterns, plan 20 |

Tests are written and compiled with the code, and run once when all of it is built and reviewed.

## Found while building, and who takes it

- Host: `orrery.request` forwards any node request, so the window's JavaScript could ask `terminal.said`. It is refused there and in `machines.rs`: the texts go from the node to the service only.
- Paper: `--stdin` in `orrery-cli-core/src/args.rs` and `docs-site/reference/cli.md` also takes the prompt and the answer.
- Whoever may attach to a terminal may ask `terminal.said`. The screen says the same to them.
- With `--stdin` a state waits 500 ms at most for the JSON; over 64 KB it goes without text.

## The reviews, and what was done

Three agents that wrote none of it. One serious finding, all fixed except where a reason stands.

| Finding | Weight | Done |
|---|---|---|
| Use my agent showed On before any yes; the first press wrote a no, the second opened the dialog. The test faked a state the host never sends | serious | Off until an agent is named; the test uses the real state |
| A trusted repository with its own folders or its own `browser` could make an extension folder's saved page start as an ordinary tab, its address open to agents | medium | Such a page starts only for the person's own extension and the person's own list |
| With the feature on, a program in an agent's terminal could cause question after question | medium | One in 60 s for a session, unless asked from the menu |
| The page started sign-in checks before the yes | low | Nothing starts before an agent is named or the dialog is open |
| Turning asking off left written lines on screen | medium | The list follows the switch at once |
| Two windows asked twice; a row renamed or removed meanwhile got the line under its old name; a folder's no came too late for a waiting question | medium, low | Checked again just before the program starts, under the lock |
| Closing an extension's unpinned folder dropped its page without the question about unsaved items | medium | It asks |
| The agent's own words went to the log | low | Our words and the code only |
| `user:pass@` stayed in a page's address; the mask missed five shapes | low | Out; added |
| The window shown again asked for every line at once: past 17 the rest were lost | serious at 1,000 | One after the other, kept until answered |
| Each written line loaded the whole list; the setup file parsed four times a line; three programs for one question | medium | One row; a cache; two |
| Tests that rested on timing or could pass for nothing | | Wait for the event; assert that it came |

**Kept as it is:** the yes belongs to the launcher's id, not to its extension: an extension the person installs later under the same id takes it over (two at once are refused). In the Limits. Cost reads its record again after a question, at most once in 2 s and only while open.

## The one test pass

2,448 tests passed the first time and 9 failed. One was the app's: a restored pane held an empty list of items whatever
its kind, so an extension's page came back with an empty 32-point bar over it, in a folder and beside a session (older
than this run, `itemed` in `tabs.ts`). Two were one cause of ours: `[new-session]` answered an empty `ask` table with none in the file.

The other six were the tests': the sample of `config-ade.toml` in the docs read as a `config.toml`; two scripts with a
view's rights where the app's were meant, or that waited for the wrong refusal; a page in no tab, which counts as a
folder's own; an agent with no answer to its sign-in check; and the Cost chart opened as a phone, which has no keyboard
focus.

The design's list of tests was checked against the code: 24 of its names are not there. Three are of the part left out
(an extension that asks, 2A to 2C) and one of answers by schema. The others stand under other names, in
`clients/app/tests/agent_ask.rs`, `agent_ask.rs`, `ade.rs`, `terminal.rs` (`plain_line`) and `settings_agent.rs`; the
`.cmd` shim is the fixture agent itself on Windows. No test measures that a key is answered in the same frame while a
question waits: the call only hands it to the service's thread.

**Timed on this PC, release build:** the Cost page from 16,000 questions and 1,100 totals 100 ms the first time (limit
200, off the window's thread), 1.4 ms for another range; the list of 200 folders and 1,000 sessions 9 ms, and 0.6 ms more
for 400 written lines (22 ms the first time, once); 48 extension folders kept in place among 1,000 tabs, 20 of them put back: 2.6 ms, only
when tabs move. With asking off, or no folder of an extension, none of it runs. Not timed: the press on such a folder in
the real window (it is the tab switch), and a hidden page's thread.

## Used as a person would

The dev build in its own window and its own home, with a made-up agent (a script, nothing paid):

- **Your agent:** Use my agent opens the dialog; the yes writes `agent` and `on` in `config-ade.toml` and nothing else.
- **A line:** a session that reports a prompt and an answer got its line in the header, its folder one in the sidebar, and
  Cost counted both questions.
- **Cost:** 230 questions of ten days, the tiles, the bars and the list.
- **Browser:** its folder came by itself, pinned, and its page fills the window.

Two things found there and fixed: the agent's boxes were blank before the yes (now `none yet`), and Cost said Nothing
asked yet over a record no line of which reads (now it says so, with the file). Not seen there, tested headless only: a
bar's tooltip and the menus, which need the real pointer. Not tried at all: Claude Code itself, and macOS.

## Together

A fresh agent read the change as one and ran every suite, one after the other: it works together. 2,749 tests pass; the
two that fail are `sidebar_sections.rs`' two flaky ones, which fail the same way in a build older than this run.
`xtask platform-check` still finds its 55 old violations, none of this run. Fixed after it: the leader's `1` to `9`
counted the tabs of every folder, an extension's hidden page too; now those of the strip in front. Two texts were
missing on the boards.

## What to look at in the review

- **Decisions 0213, 0214 and 0215** are proposed, not accepted.
- **Anthropic's terms** for asking through a person's plan are not settled, and the changelog and the docs tell people how
  to turn Your agent on. To release without it, take out the lines about Your agent and Cost.
- **Claude Code was never asked for real**: its flags that leave it without tools are from its documentation.
- **After the update, everyone who has Browser gets its folder, pinned.** Extensions can never pin one themselves.
