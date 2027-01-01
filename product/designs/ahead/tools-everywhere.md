# A tool you add works in your other agents too

Item: `Fmyanwv3yq93i`. Big, so split in four parts (§4). **This page builds part 1**, which is whole on its own.

Paths are under `harness/` unless they start with `docs-site/`, `design/`, `docs/` or `product/`. Code was read and web pages
were opened on 2026-12-31, in the worktree `improvements`. **Nothing was built or run, and no agent CLI was started.** What
needs a real CLI is step T0, before any code. Build it after run 32 (`product/designs/run33.md`) and the accounts work, which
change some of the same files (§12).

## Review first

1. **The person turns it on for each extension** (`allAgents = true`), and nothing is on by itself. An install is a yes for
   Orrery's agent today; it would be a surprise to find the tool in Codex.
2. **Only tools that ask for reading, or for nothing.** Of Orrery's own extensions that is `git` (5 of its 8 tools). The
   language servers (`lsp`), the web and `git commit` wait for part 2. So part 1 mostly serves **the tools a person wrote**.
3. **Orrery cannot hold a program to "only reads".** A Node or native extension runs with the person's rights, as it does for
   Orrery's agent today. Only a WASM one is truly held. The screen says so (§6).
4. **It changes the sentence of decision 0144** ("Does nothing for the other agents in your tabs"). The new decision is
   written as proposed (§5).

## 1. The problem

A person writes `count_words` for Orrery's agent. Their Claude Code, in the next tab, does not have it. They write it again as
a server, then add it to `~/.claude.json`, `~/.codex/config.toml` and `~/.copilot/mcp-config.json` by hand. People have the
same trouble with servers they already have: [agentsync](https://github.com/dallay/agentsync) and
[vsync](https://github.com/nicepkg/vsync) exist to copy them between agents (opened 2026-12-30).

**Done:** in Add-ons, the person opens Word tools and turns on **For every agent**. The next Claude Code, Codex or Copilot
session has `word-tools_count_words`. The agent asks before it uses it, as it does for any tool from outside (T0 has to show it: §12). No file of the
agent was changed.

## 2. What was checked

### In the code

| Fact | Where |
|---|---|
| A server over the registry exists, and no command starts it | `orrery-mcp/src/expose.rs:64-165`; only `tests/expose.rs` uses it |
| It lists and calls through the same scope, and a call goes through the seven steps of `dispatch`, audited | `expose.rs:83`, `:98`; `orrery-tools/src/dispatch.rs:261` |
| It answers one version whatever was asked, has no `ping`, no annotations, and no way to cancel | `expose.rs:142-155`; `client.rs:39` lists three versions |
| Its names are `status`, or `git.status` when two extensions have one | `orrery-tools/src/visible.rs:102` |
| A tool says what it needs in `requires`; no field says it only reads | `orrery-ext-api/src/tool.rs:17-36` |
| Needs: `git` status, log, show, diff, blame = read; commit, push, pr = spawn. All of `lsp` = read and spawn | `orrery-ext-git/src/lib.rs:313-402`; `orrery-ext-lsp/src/lib.rs:482` |
| A call made for a sub-agent is checked at the broker as that sub-agent, under its scope | `orrery-harness/src/broker.rs:383-420` |
| A scope whose grant does not name an aspect refuses it, whatever the rules allow. What was granted at install is kept apart: §7, step 3 | `orrery-policy/src/engine.rs:1441`, `scope_permits` |
| A light load of extensions without a session exists already | `orrery-harness/src/build.rs:859`, `load_providers` |
| An extension's process starts at the first call and stops 30 s after the last | `orrery-harness/src/features.rs:577-606`; `orrery-host-rpc/src/node.rs:685-705` (its tool list is kept in a cache) |
| Processes are ended as a tree. They are not in a sandbox | `orrery-broker/src/contain.rs` |
| A key read only from the person's layers, "a repository cannot grant" | `orrery-config/src/placements.rs:111-139`, test `:230` |
| A trusted repository's extension can hide the person's of the same id | `orrery-config/src/discover.rs:809-828` (`shadowed`) |
| The project's rules come from the first folder with `.git`, going up | `orrery-config/src/layer.rs:360`; `orrery-cli/src/main.rs:59` |
| In a session's terminal, `orrery` is the node's own program, first on `PATH` | `orrery-node/src/terminal/pty.rs:122-140` |
| Every agent start of the app goes through one function | `clients/app/ui/panels.tsx:65-104`, `openAgent` |
| Launcher rows are made in Rust; a repository's own is marked `workspace` | `clients/app/src/extensions.rs:423-499` |
| JSON on Claude Code's command line works through `claude.cmd`, without `\| & < > ^` | `orrery-ext-provider-claude-code/orrery.toml:20-27` |
| `orrery mcp serve` is already promised for `ui.show` | decision 0126 §7; plan 51 B7, not started |

### How each agent takes a tool for one run

| Agent | For one run, no file written | Asks before the tool runs | What the server is given | Source |
|---|---|---|---|---|
| Claude Code | `--mcp-config '<json>'`: "Load MCP servers from JSON files or strings (space-separated)". Without `--strict-mcp-config` the person's own servers stay | Its page on permissions has no row for these tools. Rules are `mcp__orrery__<tool>`. T0 looks at the prompt | `CLAUDE_PROJECT_DIR` is set. Names load at the start, definitions when needed. Over 50,000 characters, a result goes to a file | [1] [2] [3] |
| Codex | `--config mcp_servers.<name>.command=…`, the general option for one key | Yes, unless the tool says `readOnlyHint = true`: then it does not ask | Only a list of base variables (`HOME`, `PATH`, `USERPROFILE`…) plus `env_vars`. **No `ORRERY_*`.** 10 s to start, 60 s a call | [4] [5] |
| Copilot CLI | `--additional-mcp-config=<json>`: "Add an MCP server for this session only" | `--allow-tool='orrery'` exists to skip the question | "`$PATH` is included by default"; `env` takes `${VAR:-default}`. Inside its sandbox when that is on | [6] |
| pi | No option. A pi extension given with `-e <file>` can call `pi.registerMcpServer`: "Registrations are not saved" | No: pi has no questions of its own | Its MCP is built in | [7] [8] |
| Gemini CLI | None in its reference: `--allowed-mcp-server-names` only filters. `gemini mcp add` writes `settings.json` | Yes, unless `trust` | Hides variables that look like secrets | [9] [10] |
| Cursor | Not looked up | | | |

`GEMINI_CLI_SYSTEM_DEFAULTS_PATH` could point Gemini at a file of ours. Refused: it would hide the file a company put there.

[1] https://code.claude.com/docs/en/cli-reference · [2] https://code.claude.com/docs/en/mcp ·
[3] https://code.claude.com/docs/en/permissions · [4] https://learn.chatgpt.com/docs/extend/mcp?surface=cli ·
[5] `requires_mcp_tool_approval` in `codex-rs/core/src/mcp_tool_call.rs`, `DEFAULT_ENV_VARS` in
`codex-rs/rmcp-client/src/utils.rs`, `finalize_resume_interactive` in `codex-rs/cli/src/main.rs` (options before `resume` are
kept), on `openai/codex` main ·
[6] https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference ·
[7] `packages/coding-agent/docs/mcp.md` and [8] `docs/extensions.md` on `earendil-works/pi` main ·
[9] https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md ·
[10] `docs/cli/cli-reference.md` and `docs/reference/configuration.md`, same repository. The pages carry no date of their own;
all opened 2026-12-31.

The protocol: a server answers the version asked when it knows it; the client ends it by closing its input
([lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle)). Names: letters, digits, `_`, `-`, `.`,
and annotations are "untrusted unless they come from trusted servers"
([tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools)).

## 3. Options (each out of 5)

| | A. A server for one run, on the launcher's command line | B. `orrery command run git.status` through the skill | C. Write each agent's settings | D. Copy each tool as a script or a skill |
|---|---|---|---|---|
| The model sees the tool and its fields | 5 | 2: it writes JSON inside a shell command | 5 | 2 |
| Nothing of the agent's is changed | 5 | 5 | 1: also changes runs outside Orrery | 1 |
| The agent's questions stay exact | 5: one for each tool | 2: one "allow `orrery command`" covers every tool | 5 | 3 |
| The same consent and rules as Orrery's agent | 5 | 5 | 5 | 1: a copy obeys nobody |
| Works with the window closed | 5 | 2: the window carries out the actions | 5 | 5 |
| Agents reached | 3: three now, pi next | 5: any with a shell | 5 | 4 |
| Cost when unused | 5 | 5 | 3 | 5 |
| **Total of 35** | **33** | **26** | **29** | **21** |

- **A is chosen.** B stays as it is for the app's own acts (decision 0188). It is not extended to tools: its question is too
  wide, and it needs the window.
- **C is for the agents A cannot reach** (Gemini, maybe Cursor), in part 4, with a yes that shows the change and an undo.
- One server in the node for all sessions was looked at. It would save memory, but it needs a proof of who calls and a port or a socket that
  each agent can reach. `Fmya7qoyf9ddn` is that work. The command here does not change when it comes.

## 4. The split

| Part | What the person gets | Needs |
|---|---|---|
| **1. Tools that read** (this page) | The switch, and their reading tools in Claude Code, Codex and Copilot CLI | Run 32 merged; T0 |
| 2. Tools that act | `lsp`, `git commit`, the web: each call asks **in the app**, in Needs you, with the session's name | Part 1; run 32's proof of who is calling |
| 3. pi, and what the app itself can show | pi through one file in its launcher's package; `ui.show` of decision 0126 §7 on the same command | Part 1 |
| 4. Agents with only a settings file | Gemini CLI, with the change shown, a yes and an undo | Part 1 |

Part 1 leaves nothing half done: a tool it does not offer is listed with the reason.

## 5. The decision (proposed, next free number when it is built; run 32 takes 0218)

> **An extension's tools can go to every agent**
>
> **Status.** proposed · **Amends.** 0144 §2 and 0156 §1 (the sentence of the Orrery agent group); 0126 §7 (what
> `orrery mcp serve` offers) · **Builds on.** 0148 §5 (one more field of a launcher)
>
> 1. **The person says which extension.** `[extensions.<id>] allAgents = true`, off unless written, read from the person's,
>    the organisation's and the managed layers. A repository's value is not read.
> 2. **`orrery mcp serve` offers them** over standard input and output, for the folder it starts in. It is one command: what
>    0126 §7 wants is added to it later.
> 3. **The app gives it to an agent for one run,** with the launcher's own arguments (`tools`). It writes in no file of the
>    agent, and it passes nothing that skips a question of the agent.
> 4. **Same extension, same consent, less room.** What was granted at install, the person's rules and the trust of the folder hold. On top, a call from
>    outside can only read, only in the session's folder, and a rule that asks is a no.
> 5. **What a repository brings is not offered**: not its extensions, not its MCP servers. Where it hides one of the person's,
>    the person's is offered.
> 6. **The groups stay as they are.** The sentence of the Orrery agent group becomes: "For Orrery's own agent. Your other
>    agents get only the tools you turn on for them."

**Impact.** Level: tools. Invariants 1, 2, 4, 5, 10 and 11 were checked: each effect through the broker needs its token, core names no agent
(the arguments are in the launchers' manifests), a refusal is a value, and a new manifest field does not change what an old manifest means.
No invariant moves.

## 6. What the person sees

One new place: the details of an extension in Add-ons, under **It may**. A mockup comes first, on the existing board of Add-ons
in `design/desktop/desktop.dc.html` (no new file). It is the app's own `OnOff` switch, `Muted` text and list lines.

```
For every agent                                                   [ On ]
Claude Code, Codex and Copilot CLI get these tools in sessions you start from now on.
  ✓ status   ✓ log   ✓ show   ✓ diff   ✓ blame
  ✗ commit, push, pr: they start programs. Only Orrery's agent has them for now.
They say they only read. This extension is a program and has your rights: Orrery checks what it asks for, not what it does alone.
```

| State | What shows |
|---|---|
| Off (at first) | The switch, off, and "Your other agents do not have its tools." |
| Reading the list | The switch, and "Reading its tools…" in place of the names |
| On, a session of such an agent is open | One more line: "Open sessions get them when you start them again." |
| Turned off | "Sessions that are open are refused from now on." |
| No tool can go | The switch cannot be pressed: "None of its tools only read. Orrery's agent alone has them for now." |
| Comes with a repository | No switch: "It comes with this folder, so it stays with Orrery's agent." |
| Views only, no tool | Nothing at all |
| Unloaded | The switch cannot be pressed: "Unloaded: turn it on first." |
| Its tools cannot be read | "Its tools could not be read: <reason>. Press Refresh, or run `orrery mcp serve --list --ext <id>`." The switch still works |
| `config.toml` cannot be written | The refusal and fix `extEnabled` gives today, on the same line |
| WASM extension | The last line becomes "Orrery holds it to reading." |
| Many tools | The first 12 names, then "and 9 more"; the command lists all |
| Long name | One line, cut with "…", whole in the tooltip |

- **Keyboard and screen reader:** the switch is found by "Give Git to every agent". ✓ and ✗ are followed by words, so no
  meaning is in the colour.
- **A narrow window:** the names wrap; the switch stays on the first line.
- **The list:** a row that is on has the badge `every agent`. Nothing else changes in New session.
- **In the agent:** `/mcp` lists `orrery`. The agent asks its own question. Orrery adds none.
- **The terminal client:** no new screen. `orrery config set extensions.git.allAgents true` does the same, and
  `orrery mcp serve --list` answers in 80 and in 40 columns:

```
$ orrery mcp serve --list
git  5 of 8 tools
  git_status   What is different between HEAD, the index and the worktree.
  …
  ✗ commit     it starts programs: only Orrery's agent has it for now
Claude Code, Codex and Copilot CLI get them in the app.
```

Nothing turned on: "No extension gives its tools to other agents. Turn one on: `orrery config set extensions.<id>.allAgents true`",
exit 0.

## 7. Interfaces

### The key

`[extensions.<id>] allAgents = true | false`. Read in `placements.rs` beside `granted`, from Managed, Org and User only. A `false` of the organisation or
the managed layer wins over the person's `true`: the switch then cannot be pressed and says "Turned off by your organisation." Another type stops the read with the file and the line, as `resident` does. In doubt it is off.

### The command

```
orrery mcp serve [--list] [--ext <id>]
```

- Without `--list`: a server on standard input and output. Nothing else is ever printed on standard output; what it has to
  say goes to the log and to standard error. When standard input is a terminal it refuses, exit 2: "This is started by an agent. To see
  what it offers: `orrery mcp serve --list`".
- `--list`: the text above; with `--json`, `{ "extensions": [{ "id", "on", "held", "tools": [{ "name", "tool", "offered", "why" }] }], "failed": [{ "id", "why" }] }`.
- `--ext <id>` (only with `--list`): that extension even when it is off. Add-ons uses it before the switch is on.
- Folder: the one it starts in. Rules: `layers::rules`, so the project's own when the folder is trusted.
- It never asks: not about trust, not about a tool.

### The protocol (`expose.rs`)

| | Now | After |
|---|---|---|
| `initialize` | Always `2025-06-18` | The version asked when it is one of `SUPPORTED`, else the latest. Answered at once, before any extension is read. With `instructions`: one sentence, 300 characters at most |
| `ping` | Method not found | `{}` |
| `tools/list` | At once | Waits for the extensions, 8 s at most (Codex stops at 10 s). A late one is left out of this run and named in the log |
| `notifications/cancelled` | Ignored | Ends that call's token |
| Names | `status` or `git.status` | `<ext>_<tool>`; what is not a letter, a digit, `_` or `-` becomes `_`. Past 48 characters, or when two are the same: cut to 41, then `_` and 6 characters of the SHA-256 of `ext.tool` |
| `annotations` | None | `readOnlyHint: true` **only** when Orrery can answer for it: a WASM extension, or one of Orrery's own (`layer::trusted_at`) whose tool asks for reading alone |
| Description | Whole | Cut at 1,000 characters |
| Too many | | 64 tools at most, in the order of the ids; the log names the rest |

`McpServerHandle::new` stays. New: `with_names(BTreeMap<String, ToolRef>)`, `with_read_only(BTreeSet<ToolRef>)` and
`with_check(Arc<dyn Fn(&ToolRef) -> Result<(), String>>)`, called before each `dispatch`.

**Why the hint matters:** Codex skips its question for a tool with `readOnlyHint = true`. Writing it for a program that Orrery
cannot hold would take a question away from the person.

### Loading (`orrery-harness/src/outside.rs`, new)

```rust
/// The extensions a person gives to every agent, loaded without a session, a provider or a store.
pub struct Outside { /* registry, names, read_only, refused, hosts */ }
pub async fn outside(config: &ResolvedConfig, preview: Option<&ExtId>) -> Result<Outside, BuildError>;
```

1. Take the manifest's extensions of the personal layers, and **the personal ones among `shadowed`**. Keep those with
   `allAgents` on and not turned off.
2. Engine from `engine_for`, always with `ConsentMode::Never`, whatever the person's mode is. No prompter.
3. Scope: agent `outside`; grant `Tool` and `Read`, nothing else; `tools` = the exact references chosen in 5. The
   `PolicyBroker` gets this scope and `Subject::SubAgent("outside")` too, so what an extension does while it loads is held the same.
   **It answers `None` to `with_granted`:** the network and keys an extension declared at install are a yes for Orrery's agent, and
   that yes does not hold for a caller from outside.
4. `PolicyBroker::within(folder)`, new: a path outside `folder`, once links are resolved, is `denied` in `caller()`, whatever
   a rule allows. No secret store is set. The folder is a field that **every copy of the broker keeps** (`for_call`, `for_ext`,
   `with_granted` each build a new one): a copy without it is a broker without the limit.
5. Load as `load_providers` does (`host_with(…, spare: true)`), then keep the tools of `table.all()` whose `requires` is empty or `[Read]`. The
   others go in `refused` with the reason. Tools registered while running (decision 0020), core's, agents', tasks' and MCP servers'
   are not added.
6. Before each call, `with_check` compares the time and size of the person's `config.toml` with what was read, and reads it
   again when they moved. Turned off: "Turned off in Orrery. The person can turn it on in Add-ons."

The folder is where the session is, and the rules are those of the project it is in. Without `within`, a session in `repo/docs`
could read all of `repo` through a tool.

**`within` holds what is asked of Orrery, and Git's tools ask once.** They ask for `<folder>/.git`; when it is not there that is no
refusal, and gitoxide then looks for the repository going up, and opens its files itself (`orrery-ext-git/src/lib.rs:103-115`,
`repo.rs:96`). So in `repo/docs` they work, and they read the whole of `repo`. An agent there can do the same with `git log`.

### The launcher field

```toml
# Claude Code
tools = ["--mcp-config", '{"mcpServers":{"orrery":{"type":"stdio","command":"{orrery}","args":["mcp","serve"]}}}']
# Codex
tools = ["--config", 'mcp_servers.orrery.command="{orrery}"', "--config", 'mcp_servers.orrery.args=["mcp","serve"]', "--config", 'mcp_servers.orrery.env_vars=["ORRERY_HOME"]']
# Copilot CLI
tools = ['--additional-mcp-config={"mcpServers":{"orrery":{"type":"local","command":"{orrery}","args":["mcp","serve"],"tools":["*"],"env":{"ORRERY_HOME":"${ORRERY_HOME:-}"}}}}']
```

- **`{orrery}` is the whole path of the app's own `orrery`,** put in by the host with forward slashes, as text of JSON or TOML. With a bare
  name each agent would look for the program in its own way, and the session's folder or a `PATH` could decide which one starts. A path
  that holds one of the characters refused below: no `tools` in the row, and the switch says why.
- `LauncherDecl.tools: Vec<String>`, added **before** `args`. Claude Code's option takes several values, so an option must follow it: `--settings`
  does. Codex needs its options before `resume`.
- Checked at load: none empty, no NUL, and none of `| & < > ^`, with the sentence `claude.cmd` already has.
- An Orrery from before this field refuses the whole manifest (`deny_unknown_fields`), as for `ask` and `env`. The launchers
  ship with the app, so it touches only a launcher someone publishes: said in `docs-site/extend/launchers.md`.

### The app

- `launchers_probing` puts `tools` in a row when at least one extension is on, and never in a row with `workspace: true`.
- `openAgent` puts `launcher.tools` first when `machine === LOCAL`. Start, Continue, a saved agent and a restart all pass there.
- A session saved as a typed command (`claude --model …`) has no launcher, so it gets no tools. Said in Limits.
- `orrery.extAllAgents { id, on }` writes the key through `enabled.rs`'s own steps (lock, `toml_edit`, atomic write), taken out into one
  function for the two switches. It refuses an extension of a workspace.
- `orrery.extTools { id }` runs `orrery --json mcp serve --list --ext <id>` as `browse` runs `ext browse`, 10 s at most.
- Both are the shell's: a view and `orrery command` cannot call them, so an agent cannot give itself a tool.

## 8. Failures

| What | What happens |
|---|---|
| The extension does not start | Left out; the others are offered. The log and `--list` say why |
| It dies during a call | `isError`, with the reason. The next call starts it again |
| A call takes too long | Ended at 55 s, before Codex's 60 s, with "ended after 55 s" |
| Result over 48 KiB | Cut, and the text says so and to ask for less. Under Claude Code's 50,000 characters |
| Wrong arguments | `isError` with the field, so the model can try again; nothing ran |
| A write, a program or the network | "Refused: tools given to other agents can only read." Nothing ran |
| A path outside the folder | "Refused: `<path>` is outside this session's folder." |
| A rule that asks | "Refused: a rule asks before this, and there is nobody to ask from here." |
| `config.toml` does not read | No tool. `initialize` answers and the list is empty; standard error has the file and the line. The agent starts |
| The agent is closed or killed | Its input ends: every extension process is ended, then the server, within 2 s. Claude Code on Windows waits 300 ms and then ends the tree itself: nothing may need the 2 s |
| A tool with empty `requires` asks for what is not here (a model, an agent, a question to the person) | `isError`: "This needs Orrery's own agent." It is offered, since nothing says it beforehand |
| A person has their own server named `orrery` | Claude Code: not known which wins (T0). Codex: the two are mixed key by key. If theirs differs, they rename it |
| The folder's own files name a server `orrery` (`.mcp.json`, `.codex/config.toml`) | Not known which wins (T0). If the folder's does, the agent has none of our tools and the person may think it does: then the name is made of what a folder cannot guess, `orrery-<6 characters>`, new for each start |
| An older agent does not know the option | It stops with its own error. The person turns the switch off. T0 writes the oldest version that works in the docs |

## 9. Security

**What is guaranteed, and by what**

| | How | Test |
|---|---|---|
| Consent is the same for each agent | The same `granted`, `extension_grant` and `ext:<id>` denies | `a_grant_refused_at_install_is_refused_here` |
| A call can only read through Orrery | The scope's grant, checked again at the broker, which takes no yes given at install for the network or keys | `a_tool_that_lies_about_its_needs_cannot_write_or_spawn`, `a_declared_host_is_refused_from_outside` |
| Only the session's folder, for what is asked of Orrery | `PolicyBroker::within`, in every copy | `a_link_out_of_the_folder_is_refused`, `a_copy_of_the_broker_keeps_the_folder` |
| A repository brings nothing | Personal layers only, for the key and for the source; its `[mcp_servers]` are not read | `a_repository_offers_nothing_and_hides_nothing` |
| The agent's questions stay | No allow option, no `trust`, no approval mode; the hint only where it is true | `no_launcher_skips_a_question`, `a_program_does_not_say_read_only` |
| No setting of an agent is written | Arguments only | `starting_writes_in_no_agent_folder` |
| Turned off by the person means off | Checked before each call | `off_refuses_the_next_call` |

**What is not**

- **An extension that is a program** can read and write on its own, past the broker. It is true today with Orrery's agent.
  What is new is who can call it: an agent that reads a hostile web page can now call it with any arguments. That is why it
  is off, asked for by extension, and said on the screen.
- **An agent's sandbox does not hold it.** Codex and Claude Code start such servers beside their sandbox, as any MCP server
  the person adds. So the switch says "every agent", and no launcher may turn it on.
- **An answer "always" lives in the agent.** For Claude Code it is by name (`mcp__orrery__git_status`): an extension later
  installed with the same id and tool has that yes too.
- **A repository can answer the agent's question.** Once the person trusts a folder, Claude Code applies the `permissions.allow` of its
  `.claude/settings.json`, and `mcp__orrery__*` can be there ([3]). The answer is the agent's to refuse, not ours.
- **The agent's own rules on files do not hold a tool.** Claude Code's page: "Read and Edit rules don't cover files that an MCP
  server opens itself" ([3]). A folder closed to Claude's `Read` is open to a tool, unless Orrery's rules deny it too. The
  docs page says to write the deny in both.
- **A turn-off by the organisation, written during a session,** counts from the next start: only the person's file is looked at before
  each call.
- Results are data from the folder. An extension can hand back text that tries to lead the model, as a file can.

**Before anything starts**, `mcp serve` takes `ORRERY_SESSION`, `ORRERY_SESSION_PROOF`, `ORRERY_NODE_ID` and
`ORRERY_TERMINAL*` out of its own environment. Without it, an extension's process would hold the proof of run 32 and could act as the session.

## 10. Attacked, and what changed

1. *Why not add the tools to `orrery command`, no new process?* One "always allow `orrery command`" would allow all of
   them. Kept for the app's acts only.
2. *Mark all as read-only, so nobody is asked?* Codex would then run a stranger's program with no question. The hint is now only for what is held.
3. *Use the session's rules and nothing more?* The built-in rules allow `write(./**)` without asking (`orrery-config/src/merge.rs:216`). A
   tool would write while Codex is set to read only. So the grant has no write.
4. *"Its needs say read, so it only reads."* `requires` is the extension's word. The broker refuses anyway, and the screen
   names what is beyond the broker.
5. *A repository adds an extension called `git`.* It hides the person's in the list of extensions. The person's own is taken from `shadowed`.
6. *A session in `repo/docs`.* The project's root is `repo`. Hence `within`. It does not hold Git's tools, which find the repository themselves (§7).
7. *A session on another machine.* The arguments would name an `orrery` and extensions that machine does not have. Local
   only.
8. *The switch is turned off during a session.* The server had its list in memory. Now each call checks.
9. *A slow extension stops Codex.* `initialize` waits for nothing, and the list waits 8 s at most.
10. *Everybody pays.* With nothing on, the command line is the same, byte for byte, and no process starts.
11. *Is it worth it with five Git tools that every agent can do in a shell?* For Git alone, no. It is for the person's own
    tools, and it is the road for part 2, where `lsp` is worth more. If T0 fails for Claude Code **and** Codex, stop here.

## 11. Limits (these go on the docs pages)

- Claude Code, Codex and Copilot CLI. Not pi, Gemini CLI or Cursor.
- Sessions of the app on this computer, in a launcher's tab. In a plain terminal, or on another machine, the person adds
  `orrery mcp serve` themselves; the page shows the line for each.
- Tools that ask for reading or for nothing. A tool that needs a program, the network, a key or a write is listed with the reason.
- One switch for each extension, not for each tool nor for each agent.
- One more process for each session, plus the extension's own while it is used (30 s after the last call).
- Turning it on is seen by sessions started after. Turning it off counts at once.
- In a session opened below the project's root, a tool cannot ask Orrery for a file above its folder. Git's tools still read the
  whole repository.
- A session saved as a typed command, with no launcher, gets no tools.
- A tool can read a file that the agent's own rules close: write the deny in Orrery's rules too.
- With Copilot's sandbox on, the server is inside it and may not reach Orrery's folder: its list is then empty.
- A company can block it with its own list of allowed servers. The agent then says so.
- A result is text only: what Orrery would draw is not shown.

## 12. Tasks (no file in two of them)

Run 32 and the accounts work change `orrery-harness/src/{config,build}.rs`, `orrery-broker`, `cli-core/src/args.rs`,
`orrery-ext-api/src/manifest.rs`, `clients/app/src/{extensions,host}.rs` and `clients/app/ui/panels.tsx`: merge both first. Rust: check the
shared target folder, `-j 6`, `-p` only.

**T0 · A trial with the real CLIs, before any code.** In the dev home, with a small fixture server in place of
`orrery mcp serve`. **First Claude Code on Windows alone, about an hour, all the lines below.** If it fails, stop and read §10.11 again before the
others. Then Codex and Copilot, then the Mac: half a day. No message is sent to a model except in the last line, which is the person's.

- [ ] For each of the three, on Windows and on a Mac: start with the arguments of §7, open `/mcp`, see `orrery` connected.
  First with a command that needs no session if it takes the arguments: `codex --config … mcp list`,
  `copilot --additional-mcp-config=… mcp list`.
- [ ] The fixture writes down its folder and the names of its variables. Needed: the folder is the session's, and the home can
  be found.
- [ ] Continue and `resume` with the arguments. A folder with a space. `claude.cmd` and `copilot.cmd`.
- [ ] A person's own server is still there. Then one named `orrery` in the person's file, and one in the folder's: which wins.
- [ ] The path of `{orrery}` with a space, through `claude.cmd` and `copilot.cmd`.
- [ ] The oldest version that takes the arguments.
- [ ] **The gate: the agent asks before the first call.** §1 promises it and §9 leans on it. It needs a model, so the user does it
  once for each agent, with their own session. An agent that does not ask ships without `tools`, or with a line under the switch that
  says so. It is not left in Not verified.

An agent that fails ships without `tools`, and the page says so.

| Task | Files |
|---|---|
| **T1 · The key** | `orrery-config/src/placements.rs` |
| **T2 · The launcher field and the sentence** | `orrery-ext-api/src/manifest.rs`, `orrery-ext-api/tests/manifest.rs`; `extensions/launchers/{codex,copilot}/orrery.toml`; `extensions/crates/orrery-ext-provider-claude-code/orrery.toml` |
| **T3 · The protocol** | `orrery-mcp/src/expose.rs`, `orrery-mcp/tests/expose.rs` |
| **T4 · Loading** (hard: the security is here) | `orrery-harness/src/outside.rs` (new), `src/lib.rs`, `src/broker.rs` (`within`), `src/build.rs` (`engine_for`, `extension_grant` and the source mapping become `pub(crate)`), `tests/outside.rs` (new) |
| **T5 · The command** | `orrery-cli-core/src/args.rs`, `src/cmd/mcp.rs`; `src/cmd/ext.rs` (its test names the old sentence); `orrery-cli/tests/mcp_serve.rs` (new) |
| **T6 · The app, host** | `clients/app/src/{enabled,extensions,host}.rs` |
| **T7 · The app, window** | `clients/app/ui/{panels.tsx,panels.test.ts,extensions.tsx}`; `clients/desktop/ui/screens/{addons.tsx,addons-details.tsx}`; `clients/desktop/tests/{addons.rs,common/mod.rs}` |
| **T8 · Mockup, before T7** | `design/desktop/desktop.dc.html`; `design/design-system/components/bundle.js:5214` (the sentence) |
| **T9 · Words** | The decision and its row in `docs/vision.md` §5; the status lines of 0126, 0144, 0156; plan 51 B7; `product/patterns.md`; `clients/desktop/CHANGELOG.md`; `docs/plans/20-videos-pipeline.md`; `docs-site/`: `extend/mcp.md`, `extend/launchers.md`, `automate/agents-in-the-app.md`, `use/desktop.md`, `use/desktop-extensions.md`, `reference/cli.md`, `reference/config-keys.md` |

Order: T0; then T1, T2, T3 and T8 together; T4; T5 and T6; T7; T9.

**Choice left: all at once, or the command first.**

| | 1. As above | 2. The command first |
|---|---|---|
| Built | T1 to T9 | T1, T3, T4, T5 and their docs; T2, T6, T7, T8 when people use it |
| The person | Turns a switch on | Writes `allAgents = true` and adds one line to their agent once, which the page gives (`claude mcp add --scope user orrery -- <path> mcp serve`) |
| Works in | Sessions of the app on this computer | Every session of that agent, a plain terminal too |
| Given up | | The switch, "no file of the agent was changed", and turning on for the app's sessions alone |

I recommend 2. The security work is the same and gets its test in use, while the app, the launchers and the mockup wait for a sign
that people write tools that only read. Today five Git tools and the person's own are all there is to offer (§10.11).

- **Pattern to write down:** "A caller from outside gets the same consent and less room": one light load, a scope by grant, a
  folder, never a question. Part 2 and `ui.show` use it.
- **Clip:** `mcp-serve-list` on `extend/mcp.md`, recorded in the terminal with `--list`. The app is not recordable yet.

## 13. Tests (written with each task, run once at the end, one runner at a time)

- `orrery-config` placements: `all_agents_is_read_from_the_persons_layers_only`, `all_agents_that_is_no_boolean_says_where`.
- `orrery-ext-api/tests/manifest.rs`: `launcher_tools_are_read_and_checked`, `an_old_launcher_reads_as_before`,
  `no_launcher_skips_a_question` (no shipped `tools` has `allow`, `trust`, `approv` or `strict`).
- `orrery-mcp/tests/expose.rs`: `the_version_asked_is_answered`, `ping_is_answered`, `names_are_plain_unique_and_stable`,
  `a_long_name_keeps_its_hash`, `a_program_does_not_say_read_only`, `a_cancel_ends_one_call`, `a_refused_check_never_reaches_dispatch`.
- `orrery-harness/tests/outside.rs`: `only_tools_that_read_are_offered`, `a_tool_that_lies_about_its_needs_cannot_write_or_spawn`,
  `a_path_outside_the_folder_is_refused`, `a_link_out_of_the_folder_is_refused`, `a_grant_refused_at_install_is_refused_here`,
  `a_declared_host_is_refused_from_outside`, `a_copy_of_the_broker_keeps_the_folder`,
  `an_ask_is_a_no_even_in_always_mode`, `a_repository_offers_nothing_and_hides_nothing`, `an_untrusted_folder_changes_nothing`,
  `off_refuses_the_next_call`.
- `orrery-cli/tests/mcp_serve.rs`, the real program over pipes: `a_client_lists_and_calls` (with `extensions/examples/node-hello`),
  `nothing_but_json_on_stdout`, `closing_stdin_ends_it_and_its_children`, `at_a_terminal_it_refuses`, `list_says_why_a_tool_is_not_offered`,
  `the_sessions_proof_does_not_reach_an_extension`, `a_broken_config_still_answers_initialize`.
- `clients/app`: `the_switch_keeps_comments`, `a_workspace_extension_has_no_switch`,
  `tools_are_on_a_row_only_when_one_is_on`, `a_repositorys_launcher_gets_no_tools`, `the_path_of_orrery_is_whole_and_quoted`. `clients/app/ui/panels.test.ts` (new): `tools_come_before_args`,
  `another_machine_gets_none`, `nothing_on_changes_nothing`.
- `clients/desktop/tests/addons.rs`: `every_agent_is_turned_on_and_off_from_the_details`, `no_tool_that_reads_no_switch`,
  `starting_writes_in_no_agent_folder` (a fake `claude`, `codex` and `copilot` record their arguments; their folders are compared before and after).
- **By hand, in the running app:** each state of §6, light and dark, and one session of each agent with its `/mcp`.

## 14. Targets

| | Target | How |
|---|---|---|
| Nothing turned on | 0 arguments, 0 processes, 0 ms | The test of the command line |
| `initialize` | Under 300 ms | `mcp_serve.rs`, median of 10 |
| `tools/list`, lists in the cache, 4 extensions | Under 700 ms | Same |
| First call of a Node extension | Under 1.5 s | Same |
| Memory of an idle server | 40 MB at most. Not known today: measure first, and write the true number in Limits | Private bytes after 60 s |
| What the model is sent for Git's 5 tools | Under 4 KB of JSON | A test on the size of `tools/list` |
| Left after an agent is closed or killed | 0 processes in 2 s | `closing_stdin_ends_it_and_its_children` |
| Writes in agents' folders | 0 | `starting_writes_in_no_agent_folder` |

**Did it help?** Orrery sends no counts, so nobody can say from outside. On one's own computer, `orrery ledger` shows the calls.

## 15. Way back

- **A person:** the switch, or take the key out. The next start is as before; nothing is left in any agent.
- **One agent that breaks:** take `tools` out of its launcher's manifest. No code changes.
- **All of it:** remove the three `tools` lines and the switch. `orrery mcp serve` harms nobody when nothing starts it. A key left
  in a file does nothing.

## Not verified

- Everything in T0: that each CLI starts the server with these arguments, in which folder and with which variables. **Copilot's
  page lets one think that few variables pass**, and without a home the list is empty.
- Claude Code's behaviour when a server of the same name exists, in the person's file or the folder's.
- Whether Codex keeps "always" for a server given for one run. Its source looks for the server in a settings file.
- The memory of `orrery mcp serve`, and the 300 ms with an antivirus on a new build.
- Whether `allAgents` in an extension's table changes the key of its cached list (`fingerprint` takes the table's keys). If so, its first
  session after the switch starts it once.
- Whether `table.load` with the smaller grant leaves the cached list right for Orrery's agent. Read in the code: what is kept
  is the raw answer, before the grant is applied (`node.rs:707-713`). Not run.
- Cursor was not looked up. macOS was not looked at.

## 16. Attacked 2026-12-31

By a fresh agent, by reading. Nothing was built, no agent CLI was started. What changed:

- **Wrong:** Git's tools are not refused in `repo/docs`; they read the whole repository (§7, §10.6, §11).
- **The broker of this path** takes no yes given at install (§7, §9), and each of its copies keeps the folder limit (§7).
- **`command` is the whole path** of the app's own `orrery`, not a bare name (§7).
- **Added to what is not guaranteed** (§9): a repository's settings can answer the agent's question; the agent's own rules on files do
  not hold a tool; an organisation's turn-off counts at the next start.
- **Added to failures** (§8): a server of the same name from the folder; a tool that needs what is not here; 300 ms on Windows.
- **T0** starts with one agent, and the question before the first call is now a gate (§12).
- **New choice:** the command first, the app after (§12).
