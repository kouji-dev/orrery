# The environment a session starts with

Items: `Fmyblr54p6xoh` (an agent starts with your default shell's environment) and `Fmyblxbvwgv3u` (your own variables,
per agent and per shell), group `Gmybm19fr`. It takes in `Fmy5ohg88vz` (a profile that never ends keeps the Mac app
from opening): same code. One run, three tasks.

Paths are under `harness/` unless they start with `docs-site/`, `design/`, `docs/` or `product/`. Code read and pages
opened on 2026-12-31. **Nothing was built and no Mac was used.** A few shell commands were timed on a Windows PC (§9).

**Build it after the accounts work** (`accounts.md`): both change `terminal.rs`, `pty.rs`, `wire.rs`, `ade.rs`,
`lifecycle.ts` and `settings.tsx`. Its parts are reused here: the host's `fill`, `launcher` in the window's request, the
"did not start" pane with a reason and a fix.

## 1. Problem
- `terminal/pty.rs` starts an agent's CLI itself, with the service's environment. No shell runs, so `~/.zshrc` is not read.
- The app asks the login shell for one variable, PATH (`orrery-platform/src/unix.rs`, `login_path`), from `$SHELL` and
  not from `[terminal] shell`, once, before the service starts. The service outlives the app, so it is old too.
- So `claude` typed in a zsh session has the person's variables and a Claude Code session has not. Changing the default
  shell, or Stop then Start, changes nothing.
- The person also has no place in Orrery to set a variable, for an agent or for a shell.

**A bug found while reading:** `login_path` ends the shell after 5 s, then waits for the end of its output with no
limit. A background job started by the profile keeps that output open, and the app never opens. §4 removes it.

## 2. What others do
| Who | What | Where |
|---|---|---|
| VS Code | Runs the shell `-i -l -c` once, prints the environment between random marks, 10 s limit, keeps it for the app's life. Sets `VSCODE_RESOLVING_ENVIRONMENT` so a profile can skip slow parts. Not on Windows. On a timeout it goes on without | [shellEnv.ts](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/platform/shell/node/shellEnv.ts), [FAQ](https://code.visualstudio.com/docs/supporting/faq) |
| VS Code terminals | `env` on each terminal profile | [Profiles](https://code.visualstudio.com/docs/terminal/profiles) |
| Zed | The same per project folder (`cd` first), and prints with its own program (`zed --printenv`), kept per shell and folder. Settings win over the shell. `env` for each agent | [Environment](https://zed.dev/docs/environment), [shell_env.rs](https://raw.githubusercontent.com/zed-industries/zed/main/crates/util/src/shell_env.rs), [External agents](https://zed.dev/docs/ai/external-agents) |
| cmux | Types the command into an interactive shell. Its `--env` is set before the profile, which wins. Managed `CMUX_` names win over all. Secrets masked, never logged | [CLI contract](https://raw.githubusercontent.com/manaflow-ai/cmux/main/docs/cli-contract.md) |
| iTerm2 | A custom command can run through the login shell | [Profiles](https://iterm2.com/documentation-preferences-profiles-general.html) |
| Warp | Named sets of variables, loaded into a session | [Environment variables](https://docs.warp.dev/knowledge-and-collaboration/warp-drive/environment-variables) |

## 3. Options (each out of 5)
| | Right values | Safe | Hooks still work | Windows | Small | Sum |
|---|---|---|---|---|---|---|
| **A. The node reads the shell's environment, then starts the CLI itself** | 5 | 5 | 5 | 4 | 3 | **22** |
| B. The CLI runs through the shell (`zsh -lic 'exec claude …'`) | 5 | 2 | 1 | 1 | 4 | 13 |
| C. One read when the app starts, as VS Code | 2 | 5 | 5 | 3 | 5 | 20 |
| D. No shell; only variables set in Settings | 1 | 4 | 5 | 5 | 4 | 19 |

**A, plus D's variables on top.** The user asked for both.

Why not B:
- The profile runs after us and may put an older `orrery` first in PATH. That one refuses `node notify`, and the CLI
  takes the refusal as "block this prompt" (`pty.rs`, `own_first`).
- What must win over the profile (launcher, person, account) would have to be on the command line, where every program
  of the user can read it.
- What the profile prints, asks or starts (tmux) takes the agent's terminal.
- Aliases apply: Git Bash turns `node` into `winpty node.exe`, which failed here with "stdin is not a tty".
- Hook JSON would need quoting for each shell.

Why not C: a changed profile, or a changed default shell, would need the service to restart. The user asked for the opposite.

## 4. Decision
### 4.1 Reading a shell
New `core/crates/orrery-platform/src/shell_env.rs`. It replaces `login_path`, so there is one reader.

```rust
pub struct Shell { pub command: String, pub args: Vec<String>, pub env: Vec<(String, String)> }
/// Never holds what the shell printed. Its text names the shell and the reason.
pub enum Why { TimedOut(Duration), Ended(Option<i32>), NotFound, TooBig, HasItsOwnCommand, NotReadable }
pub fn read(shell: &Shell, dir: &Path, printer: &Path, limit: Duration) -> Result<Env, Why>;
```

It runs `<shell> <the person's args> -i -c "cd '<dir>'; '<orrery>' node environment <mark>"`. `node environment` is a
hidden command of the harness: mark, its own environment separated by NUL, mark. So there is no `env -0` to depend on,
and Git Bash converts PATH for a Windows program by itself (seen, §9). The path is always quoted, so no alias applies.

| Shell (by the program's name) | How |
|---|---|
| zsh, bash, sh, dash, ksh | Person's args, then `-i -c`. Login only when the args say so (the found rows have `-l`). No shell set: `$SHELL -l -i -c` |
| fish | The same, with `emit fish_prompt` first |
| tcsh, csh | `-i -c`, no `-l` |
| pwsh, powershell | Person's args, then `-NonInteractive -Command "& '<orrery>' …"`. The profile is read |
| Git Bash | As bash |
| cmd, wsl, `System32\bash.exe` | Not read: cmd has no profile, WSL is another system. The agent gets the service's environment and that shell's own variables |
| Any other | Person's args, then `-c`. Fails as any failure when it does not know it |

- Args that hold a command already (`-c`, `-Command`, `-File`, `-EncodedCommand`): not read, and said (§6).
- **Slow:** 10 s, then its whole process group is ended (`Lead::Session`, `Tree::kill`).
- **Prints:** all before the first mark is dropped. The mark is random, new for each read.
- **Waits for a key, or starts tmux:** its input is empty and it has no terminal, so both fail at once.
- **Leaves a background job:** reading ends at the closing mark, not at the end of the output. This is the fix of §1's bug.
- **Too long an answer:** 1 MB, then it fails.
- `ORRERY_READING_ENV=1` is set, so a profile can skip its slow parts.
- Dropped from the answer: `_`, `PWD`, `OLDPWD`, `SHLVL`, `TERM`, `ORRERY_*`.

The answer **replaces** the service's environment, so a variable taken out of `.zshrc` is gone at the next start.

### 4.2 When it is read, and which shell
- At each start of an agent, in the session's folder. Start after Stop takes the shell that is default **then**.
- The shell: the session's own `shell` when it has `run` too, else `[terminal] shell`, else on Mac and Linux `$SHELL`.
- **Mac and Linux: always.** Most people never set a shell in Settings, and they are the ones with the bug.
- **Windows: only when a shell is set.** Environment variables of a Windows account reach every program already. Nothing
  set: nothing runs, 0 ms. That is "defaults cost nothing".
- Two starts with the same shell, args, variables and folder share one read, kept 10 s at most. Ten sessions brought back in
  one folder cost one. The cache holds 32 reads, the oldest goes first. A failed read serves only those who waited for it,
  and a Stop, a Delete or a refused `$NAME` drops the reads kept: the Start after it reads again.
- **The account's shell** is asked of the account, not of `$SHELL`, which is as old as the service: a `chsh` counts at once.
- **What a shell starts from, on Mac and Linux:** PATH, HOME, USER, LOGNAME, SHELL, TMPDIR, LANG, LC_*, SSH_AUTH_SOCK, XDG_*,
  DISPLAY and WAYLAND_DISPLAY as the service has them, then the shell's own variables. A service started in a terminal by
  `orrery node up` would else pass on a variable since taken out of the profile. Windows: all the service has.
- **App start on a Mac** takes PATH alone, as before (limit 5 s). The service has it from birth, so a shell without `-l` still
  finds the agents. The rest of the answer is dropped: kept, it would outlive the profile it came from. So Orrery's own
  agent, and an agent whose shell cannot be read, have no variable of the profile, as before.
- **A repository's file never says which shell is read,** trusted or not: the person's file alone is asked (`in_force(None)`).

### 4.3 The person's variables
```toml
[terminal.agents.claude]        # an agent's id, as in `run`
env = { ANTHROPIC_BASE_URL = "https://gateway.example.com", ANTHROPIC_AUTH_TOKEN = "$GATEWAY_TOKEN" }

[[shells]]
name = "zsh"
command = "/bin/zsh"
args = ["-l"]
env = { NODE_ENV = "development" }
```
- `env` as in a launcher's manifest: no second kind of thing. `[terminal.agents]` is under `[terminal]` and not at the
  top, because 0.30.21 stops updates and reports for a top-level key it does not know (`kept.rs`).
- **A shell's variables are set before its profile runs**, so a profile that sets the same name wins. They are defaults,
  the user's word.
- **An agent started with that shell's environment has them too.** They are in the shell when it is read.
- `"$NAME"`, the whole value, is that variable on this computer: for an agent as its shell sets it, for a shell as the
  service has it. A literal is allowed because this is the person's file (decision 0060).
- Next start. A running session keeps what it has, and shows nothing.

### 4.4 What wins
| | From low to high | Set by |
|---|---|---|
| 1 | The service's environment (replaced by 3 when a shell is read) | the system |
| 2 | `[[shells]] env` | person |
| 3 | The shell's profile | person |
| 4 | The launcher's `env` | extension |
| 5 | `[terminal.agents.<id>] env` | person |
| 6 | The account: its `unset` names taken away, then its folder | person |
| 7 | `ORRERY_*`, and the service's own `orrery` first in PATH | Orrery |

A shell session has 1, 2, 7, and then its profile runs. 5 is over 4 because the person decides over an extension. 6 is
over 5 because an API key set for every Claude session would else pay for an account the person picked by name.

### 4.5 Refused names
| Name | What is said |
|---|---|
| `PATH`, any case | PATH comes from your shell: add the folder in its profile, like ~/.zshrc. An agent gets it from there. |
| `ORRERY_…` | Orrery sets the ORRERY_ variables itself: use another name. |
| `my-key`, `1A`, empty | A name has letters, digits and _, and starts with no digit: my_key. |
| Twice (on Windows without case) | HTTP_PROXY is there twice: remove one. |
| A NUL in the value, over 32 KB, over 100 rows | said the same way, with the limit |

**No PATH additions.** With §4.1 the profile's PATH arrives, which is what they would be for.

### 4.6 Secrets
- They live in `config-ade.toml` and its last good copy, both readable by the person alone (0600; on Windows the
  profile's own rights). `"$NAME"` keeps a key out of the file.
- The host never gives the window a saved value: it gives `{ name, ref? }`. The eye asks for one value, on the press.
- **Never** through `orrery.setting`: Settings says `✓ key = value` after it. Two calls of their own (§5).
- Never in a log, an error, a report or a feedback mail: only the shell's name, the time, the number of variables and
  names. `Debug` of the wire types prints names, as `TerminalAccount` does.
- `configLines()`, the TOML Settings shows, has the names and dots.
- **Nothing of this computer goes to another machine:** no variable, no shell command (§4.7).
- A repository's file cannot set them: `of_a_repository()` drops `terminal.agents` and marks a `[[shells]]` row that has
  `env` as one that does not start, with "Take env out of it, or put the shell in your own file".
- An agent can read its own environment, so what is given to it may be seen by its model. Said on the docs page.

### 4.7 Another machine (SSH or relay)
- The request says only "with your shell": that machine's node reads its own `$SHELL`. `[terminal] shell` names a
  program of this computer.
- The person's variables stay here, and it is said once for each machine and agent (§6).
- A remote Windows machine: not read, as today.

## 5. How it is built
**Wire** (`core/crates/orrery-proto/src/terminal.rs`, `docs-site/automate/wire.md`). `terminal.open` gains two optional fields:
```rust
/// Start with the environment of this shell. No `command`: the login shell of the machine's account.
shell: Option<TerminalShell>,          // { command?: String, args: [], env: {} }
/// The person's variables, over `env`. A whole value "$NAME" is read in the shell's environment.
vars: Option<BTreeMap<String, String>>,
```
The answer gains `environment: { shell, ms }` or `{ shell, why }`. `node.info` lists `terminal.open.shell`
(`orrery-transport/src/node.rs`, `requests()`), as `terminal.open.account`.

**Node.**
- `terminal/pty.rs`: `Spec` takes the composed base and `vars`. One function `compose(base, launcher, vars, account)`
  holds §4.4, and is tested alone.
- `terminal/shells.rs`, new: the cache and the shared read, about 60 lines.
- `transport/src/node.rs`: a `terminal.open` with `shell` is answered beside the connection, as `terminal.left` is. Today
  it is awaited there, and a slow profile would hold what is typed in every other terminal.
- `orrery-cli`: `node environment <mark>`, hidden.

**Host.** `clients/app/src/agent_env.rs`, new:
```rust
/// Puts the shell and the person's variables in a `terminal.open`. The window sends names only: `launcher`, `shell`.
pub(crate) fn fill(core: &Core, node: Option<&Node>, request: Value) -> Result<Value, String>;
/// The same environment for a program the app runs itself.
pub(crate) fn of(core: &Core, launcher: &str, dir: &Path) -> Result<Env, String>;
```
- `host.rs` calls it before `accounts::fill`, on the same thread off the UI.
- `agent_ask.rs`: a question to the agent uses `of`, and `set_here` (who pays) looks in it and not in the app's own.
- `sessions.rs` (`CALLS`): `orrery.varsSave { agent | shell, set, remove }`, `orrery.varsShow { agent | shell, name }`.
  `list()` answers names, never values.
- The launcher's probe: a start no longer waits for "is it installed" (`lifecycle.ts`): the node's own "is not on the
  PATH" is the answer, with the right PATH. The probe costs one run of the CLI, which pays for the shell's. New session's
  cards look in the default shell's PATH when one is set.
- Orrery's own agent opens no terminal: it has the service's environment (limit, §10).

**Config** (`orrery-config/src/ade.rs`): `Terminal.agents: BTreeMap<String, AgentVars>`, `ShellDecl.env`. The names go
through the launcher's own `check_env`, split so that both use one check. A wrong variable leaves **that one** out and
marks its agent or shell; it does not fail the file.

**Settings UI.** Mockup: `agent-environment.html` and `.png`, handed over with this design; its board goes in
`design/desktop/desktop.dc.html` in the same change.
- **Terminals:** each shell gets `Variables` (with the number). New group **Agents** under the shells: a row for each
  agent found here, and each one that has variables.
- **New session:** `Variables` beside Run, for the agent picked. The same dialog.
- **The dialog** (`ui/screens/variables.tsx`, new; `Modal` md): Name, Value, eye, ✕; Add; Cancel, Save. From the kit:
  `Modal`, `Field`, `IconButton`, `Button`, `Scroll`.
- Tab goes Name, Value, eye, ✕, next row. Enter in the last value adds a row. Esc closes, and asks first when something
  changed.
- A paste of more than one line fills one row for each `KEY=value`. `export`, quotes, blank lines and `#` are read. A
  name already there gets the new value. What is left out is said with its line number, never its text.
- An empty value is a variable set to nothing. An empty row is dropped.
- Thirty rows scroll, title and buttons stay. Under 480 wide the value goes under the name.
- No hint texts.

## 6. When it fails
| What | What happens | What is said |
|---|---|---|
| The shell takes over 10 s | Starts with the service's environment | payments started without zsh's environment: zsh did not finish in 10 s. Run `zsh -l -i -c exit` in a terminal to see what holds it. |
| It ends before the mark | The same | …: zsh ended with code 1. Run … |
| Its program is gone | The same | …: /bin/zsh is not there. Pick another shell in Settings, Terminals. |
| Its args hold a command | The same | …: its arguments run a command already. Take it out in Settings, Terminals. |
| `$GATEWAY_TOKEN` is not set | **Does not start** | ANTHROPIC_AUTH_TOKEN is $GATEWAY_TOKEN, and zsh sets no GATEWAY_TOKEN. (Open Variables · Start) |
| Same, and the shell was not read | **Does not start** | ANTHROPIC_AUTH_TOKEN is $GATEWAY_TOKEN, and zsh's environment could not be read: it did not finish in 10 s. |
| The service is older, with variables set | **Does not start** | This computer's Orrery service is older than the app and does not know your variables. Restart it. |
| The service is older, none set | Starts as before | Restart the Orrery service: until then agents start without your shell's environment. Once. |
| Another machine, with variables set | Starts | payments runs on devbox: your 3 variables of Claude Code stay on this computer. Set them in devbox's own shell. |
| The file is broken | As every setting: the last good copy | what is said today |

A missing shell only warns, since an agent often works without it and a broken profile must not stop all work. A missing
variable stops it: the person set it on purpose, and the agent could else talk to another server, on another bill.

While a shell takes over 1 s the pane says "Starting · zsh is reading its profile".

## 7. Tasks
| | Task | Files it owns | When |
|---|---|---|---|
| 1 | Shell environment for agents | `orrery-platform` (`shell_env.rs`, `unix.rs`, `macos.rs`, `linux.rs`, `lib.rs`), `orrery-proto/terminal.rs`, `orrery-node/src/terminal/*`, `orrery-transport/node.rs`, `orrery-cli` (the hidden command), `desktop/src/main.rs`, `app/src/extensions.rs` | first; the wire types (both fields) are its first commit |
| 2 | Variables: config and host | `orrery-config/ade.rs`, `kept.rs`, `orrery-ext-api/manifest.rs`, `app/src/{agent_env,sessions,host,agent_ask}.rs`, `app/ui/panels.tsx`, `desktop/ui/lifecycle.ts` | beside 1, once the wire types are in |
| 3 | Settings | `desktop/ui/screens/{settings,variables,new-agent}.tsx`, `desktop/ui/{sessions.ts,stopped.tsx}`, `design/desktop/desktop.dc.html` | beside 1 and 2, on the calls named in §5 |
| 4 | Docs and changelog | §8 | last, by who puts it together |

`terminal.rs` and `pty.rs` have one owner, task 1, which also does `vars` there. 1 alone fixes the reported bug.

## 8. Proof
**Tests** (written with the code; the shells are small scripts made by the test)
- `orrery-platform/tests/shell_env.rs`: a printing profile; one that waits for input; one that sleeps (ends at the
  limit, no process left); **one that leaves a background job (returns at the mark)**; a value with new lines, `=` and
  no ASCII; an answer over 1 MB; args that hold a command; each family's command line; a folder with a quote and a space.
- `orrery-node/tests/terminals.rs`: the seven steps of §4.4, one variable set at every step; an older `orrery` put first
  by the profile does not win; a second start after the profile changed; ten starts, one read; keys typed in another
  terminal while a shell sleeps; `$NAME` unset does not start; no value in the answer or the log.
- `orrery-config`: both keys read; the file alone gives the same; a repository's are dropped; each refused name;
  `[terminal.agents]` in the last good copy.
- `clients/app/tests/{agent_env,agent_ask}.rs`: `fill` for this computer, another machine and an older node; a question
  has the same environment; `list()` holds no value.
- `clients/desktop/tests/{settings_terminals,lifecycle}.rs`: add, change, remove, paste, each error, 0 and 30 rows, the
  keys, narrow; `configLines()` masked; the default shell changed between Stop and Start; the pane that did not start.

**By hand, on a Mac** (it decides the fix): `export A=1` in `~/.zshrc`, start Claude Code, ask it for `$A`; change it,
Stop, Start; bash as default; fish; a profile that starts tmux; nvm; the app opened from the Dock.

**Targets**
| | Target |
|---|---|
| What Orrery adds to the shell's own time | under 30 ms |
| No shell to read (Windows, none set) | 0 ms, no process |
| Ten sessions back in one folder | one read |
| Longest wait | 10 s, then it starts |
| Keys in other terminals meanwhile | as fast as without |

Log line, no value in it: `environment: zsh read in 312 ms, 61 variables`.

**Docs:** `docs-site/use/desktop.md` (Shells, a new "Variables", Limits: the PATH line is replaced),
`reference/config-keys.md` (both keys), `reference/environment.md` (`ORRERY_READING_ENV`, §4.4), `automate/wire.md`,
`extend/launchers.md` (the person's variables win over `env`). Plan 20: a row "not recordable yet: the desktop app".

**Changelog, desktop:** *An agent now starts with the environment of your default shell, read again at each start, and
you can give each agent and each shell variables of its own in Settings, Terminals. If your shell's profile sets
`CLAUDE_CONFIG_DIR` or an API key, Claude Code now uses it: Continue looks in that folder, and that key pays.*

## 9. Cost of one start
Measured on a busy Windows PC, three runs each: pwsh with its profile 2.8 to 3.2 s, without it 1.8 to 2.7 s; Git Bash
as a login shell 2.0 to 2.3 s; `claude --version`, the probe a start no longer waits for, 2.1 to 2.8 s. So a start there
costs about what it did. Mac: not measured. A plain zsh is expected under 0.5 s; nvm or conda in the profile adds its own.

Seen there too: Git Bash run this way gave a Windows program a converted PATH and the right folder.

## 10. Limits, for the docs
- A start waits for the shell's profile, up to 10 s.
- Aliases and functions are not variables: they do not arrive.
- What sets variables when a prompt is drawn (direnv and mise in bash) does not arrive. In zsh and fish it should.
- cmd and WSL are not read. On Windows nothing is read until a shell is set in Settings.
- Orrery's own agent, and an agent whose shell cannot be read, have PATH from the profile and none of its other variables.
- Another machine uses its own shell, and never the variables set here.
- `$` and a valid name, and nothing else, is another variable: `$tr0ng!pw` is a value as it stands. `$NAME` inside a longer
  value is not replaced.
- A key written in Settings is plain text in `config-ade.toml`. An agent can read what it is given.
- A session with its own `shell` and `run` has them by hand; saving it in Edit session drops `shell`, as today.
- **Going back to an older version:** a `[[shells]]` row with `env` does not start there. Take `env` out first.

## 11. Impact, and the decision needed
Levels: none moves. Invariants: none moves. The policy engine, consent and trust are untouched; no extension gains a
right. Amends 0148, 0164, 0205 and 0213. Highest number seen in all worktrees: 0223.

> **0224 · The environment a session starts with**
>
> **Status.** proposed · **Date.** 2026-12-31
> **Amends.** 0148 (how an agent's CLI starts), 0164 (a session's shell), 0205 (the launcher's `env`), 0213 (what a
> question to the agent runs with)
>
> **Context.** An agent's CLI was started by the service with the service's environment. What a person sets in a shell's
> profile reached a shell session and never an agent. Orrery had no place for a person's own variables.
>
> **Decision.**
> 1. The node reads the environment of the person's default shell at each start of an agent and starts the CLI with it.
>    The CLI never runs through the shell.
> 2. On Mac and Linux always; on Windows when a shell is set.
> 3. A person sets variables for an agent (`[terminal.agents.<id>] env`) and for a shell (`[[shells]] env`), in Settings
>    or in the file. A shell's are set before its profile, and reach the agents started with it.
> 4. Low to high: service, shell's variables, shell's profile, launcher, agent's variables, account, Orrery's own.
> 5. PATH and `ORRERY_*` cannot be set.
> 6. A shell that cannot be read does not stop the start, and it is said. A `$NAME` that is not set does.
> 7. Nothing of this leaves the computer, and a repository's file sets none of it.
>
> **Consequences.** A start waits for the profile. A profile that sets an agent's folder or key now has its effect in the
> app. An older version does not start a shell that has `env`.

## 12. Attacks on this design
- *A profile that breaks something in the agent.* The same happens when `claude` is typed in that shell: that is what was
  asked. The way out is a variable of the agent, which wins, or another default shell.
- *A key in `.zshrc` now pays instead of the plan.* True, and the largest change for a person. It is in the changelog,
  and who pays (`set_here`) reads the same environment, so the app shows it.
- *An account loses to a variable of the profile.* No: `unset` runs after.
- *Another program of the user reads the values.* From the CLI's environment it can, as from any terminal. Never from a
  command line: the read has none in its arguments.
- *A repository plants a shell or a server address.* It names neither (§4.2, §4.6). Its `.envrc` or `mise.toml` acts only
  as far as direnv or mise trusts it, as in a terminal.

## 13. Not verified
- Everything on a Mac: times, `/etc/zprofile`, fish, tmux without a terminal, direnv's hook after `cd`.
- That Native Shell's `onPaste` gives the lines before the field takes them (`pasteBehavior = "report"` is there in
  0.6.1), and that `secureTextEntry` works in the kit's `Field`. Without it the dots are text and the value is asked for
  at the first key.
- What Claude Code's own `settings.json` `env` does over these: its docs say the file wins over the shell.

## 14. Way back
Settings, Terminals: remove the variables. For the shell part there is no switch: nobody asked for one, and the slow or
broken cases end by themselves. If it is needed, `[terminal] agent-shell = false` is one key.
