# Two accounts of one agent, side by side

Item: `Fmya48mky40kb`. It takes in `Fmy5n9t9ole` and `Fmy5qvw8kim`. One run: agents whose account is a folder, which
are Claude Code, Codex and pi.

Paths are under `harness/` unless they start with `docs-site/`, `design/`, `docs/` or `product/`. Code was read and web
pages were opened on 2026-12-31, in the worktree `improvements`. **Nothing was built or run for this design, and no
agent CLI was started.** Three things were tried on this Windows PC on 2026-12-30, for the item: `claude auth status`
with the usual folder (signed in) and with an empty one (signed out), and pi with a second folder (it got its own
`auth.json`).

The user's words that decide: "we need to check for each coded agent how the accounts can be separately stored",
"does it allow override in the folder path? If so, that's good great".

## 1. Does each agent allow it

**Yes, for the three of this run.** One variable moves the whole folder, the sign-in included.

| | Claude Code | Codex | pi |
|---|---|---|---|
| Variable | `CLAUDE_CONFIG_DIR` | `CODEX_HOME` | `PI_CODING_AGENT_DIR` |
| Usual folder | `~/.claude` | `~/.codex` | `~/.pi/agent` |
| Its maker says so | "To stay signed in to multiple accounts at once… give each account its own configuration directory… Each directory has its own settings, session history, and claude.ai login or API key" [1] | "Sets the root for Codex state, including config, auth, logs, sessions, skills" [2] | "Saved API keys and OAuth credentials" are in the folder's `auth.json` [3] |
| Sign-in kept by the system instead of the folder | On macOS, a Keychain entry keyed to the folder [1] | When set so: an entry whose name is a hash of the folder's path [4] | No |
| Folder that does not exist | Made at the first run, which "walks you through login and setup" [1] | **Must exist** [2] | Not read |
| Says whether it is signed in | `claude auth status`: 0 when signed in, 1 when not [5] | `codex login status`: 0 or 1, in its source [6] | No such command found |
| Wins over the folder | A provider variable, then `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_API_KEY`, `CLAUDE_CODE_OAUTH_TOKEN` and `ANTHROPIC_PROFILE`, all before `/login` [1] | `CODEX_ACCESS_TOKEN` in the terminal app. `CODEX_API_KEY` only for `exec` and the like: the terminal app switches it off [6] | Its page lists close to 40 key variables and **does not say which wins** [7] |
| Not kept apart | **A Console sign-in without a key**: "Claude Code stores that kind of sign-in outside the configuration directory" [1] | Nothing found | Keys in the environment, shared by every folder |

People ask for it: anthropics/claude-code#24963, 62 thumbs up, opened 2026-02-11 and closed as done on 2026-08-17 with
this same variable as the answer [8].

[1] https://code.claude.com/docs/en/authentication and `/env-vars` ·
[2] https://learn.chatgpt.com/docs/config-file/environment-variables ·
[3] https://docs.earendil.com/pi/latest/configuration ·
[4] `codex-rs/login/src/auth/storage.rs` on `openai/codex` main ·
[5] https://code.claude.com/docs/en/cli-reference ·
[6] `codex-rs/cli/src/login.rs`, `codex-rs/login/src/auth/manager.rs`, `codex-rs/tui/src/lib.rs`, same branch ·
[7] https://docs.earendil.com/pi/latest/providers ·
[8] https://github.com/anthropics/claude-code/issues/24963. All opened 2026-12-31.

## 2. Who is stuck

Someone whose company pays for a Claude account, and who has their own. Today they sign out and in again, or keep two
aliases in a shell. An alias works in a shell tab of Orrery, but that tab is a shell: no Continue, no state, no Allow and
Deny. And nothing on the screen says which account a running agent uses.

**Done:** New session, Claude Code, `+`, type `Work`, **Sign in**. Claude Code opens in its tab and asks to sign in as
it did the first time. From then on Work is a box in New session. A session on Work and one on the usual account run
side by side, each header says which, and the next session in that folder has Work picked.

## 3. Options (each out of 5)

| | A. The launcher says which variable moves its folder; the person lists accounts; a session names one | B. A second launcher per account, written by the person | C. A shell with an alias | D. Another home folder for the session |
|---|---|---|---|---|
| Works for the three agents | 5 | 5 | 4 | 5 |
| The person sees who pays | 5 | 3: a second tile "Claude Code Work" | 1 | 2 |
| The wrong account cannot pay unseen | 4: takes away what would win | 1: a launcher can set a variable, never remove one | 1 | 1 |
| Set up without writing files | 5 | 1: an extension folder and a manifest | 2 | 1 |
| Continue, state, Allow and Deny | 5 | 4: everything that knows the id `claude` stops knowing it | 1 | 3 |
| Nothing else breaks | 4 | 5 | 5 | 0: git, ssh and every tool look in the wrong place |
| Work | 2 | 5: works today | 5 | 3 |
| **Sum** | **30** | **24** | **19** | **15** |

**A.** B stays possible for whoever has it. A second way was tried for the folder's memory: take it from the last saved
session there instead of keeping a key. It saves a key and forgets when that session is deleted; the next one would then
go to the other account. The key stays.

## 4. The smallest complete version

**In:** adding an account with its proof, the field in New session and Edit session, the header, the folder's memory,
Continue and restart on the same account, the variables that would win taken away, `account` in `orrery.session.create`,
Orrery's own skill in the new account, the list in Settings.

**Left out, and said:**

- Agents whose account is a key (Copilot, Gemini) and Cursor, which has one account: no field for them.
- Accounts on another machine. They are that machine's folders.
- Finding `~/.claude-work` by itself. The person names it once in the dialog.
- Rename in the app: by hand in the file, with the sessions that name it.
- Usage, limits or cost for each account: no agent says them in a way we may read without opening its files.
- A question to "your own agent" on a second account (§5.9).

## 5. How it is built

### 5.1 The launcher says how: `[provides.accounts.<launcher>]`

As built: a table of its own, beside the launchers (0.6.1 and older refuse a manifest with a second key of `launchers`
they do not know).

```toml
[provides.accounts.claude]
folder = "CLAUDE_CONFIG_DIR"     # the variable that moves its folder
usual  = "~/.claude"             # where it is without the variable
ready  = ["auth", "status"]      # optional: exit 0 = signed in; it must cost nothing
signed-out = '"loggedIn": false'  # with `ready`: what it prints when signed out; any other failure proves nothing
unset  = ["CLAUDE_CODE_USE_BEDROCK", "ANTHROPIC_API_KEY", …]   # what would win over the folder
```

| Launcher | `ready` | `signed-out` | `unset` |
|---|---|---|---|
| `claude` | `auth status` | `"loggedIn": false` | `CLAUDE_CODE_USE_BEDROCK`, `_VERTEX`, `_FOUNDRY`, `_MANTLE`, `_ANTHROPIC_AWS`, `_ANTHROPIC_GOOGLE_CLOUD`; `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_API_KEY`, `ANTHROPIC_BASE_URL`, `ANTHROPIC_PROFILE`, `ANTHROPIC_FEDERATION_RULE_ID`, `ANTHROPIC_ORGANIZATION_ID`; `CLAUDE_CODE_OAUTH_TOKEN`, `CLAUDE_CODE_OAUTH_REFRESH_TOKEN` |
| `codex` | `login status` | `Not logged in` | `CODEX_ACCESS_TOKEN`, `CODEX_API_KEY`, `OPENAI_FEDERATION_RULE_ID`, `OPENAI_IDENTITY_TOKEN_FILE` |
| `pi` | none | none | the key variables of its providers page, all of them |

- `LauncherAccount { folder, usual, ready, signed-out, unset }` in `manifest.rs`, beside `LauncherAsk` (1049). `folder` and `unset`
  pass `check_env` (3332), so never `PATH` nor `ORRERY_*`. At most 64 in `unset`. A name both in the launcher's `env` and
  in `unset`, or `folder` in either, is refused with the key to remove.
- `usual` is `~/…`. When the app's own environment sets `folder`, that is the usual folder shown.
- No table: one account, no field. A launcher of anyone's can have it.
- **An older Orrery drops the table** and keeps the launcher, with one account.

### 5.2 Where an account is: the person's `config-ade.toml`

**The usual account's row says `usual = true`** (review, 2026-12-31). A session keeps only its account's name. A row without
`folder` named the usual account, so a deleted `folder` line, or the usual account named as a removed one was, moved that
account's sessions to the usual one, unsaid. Now a row with neither key is wrong, and naming the usual account refuses a name
that sessions or folders use. Not chosen: each session keeping that its account had a folder. That is one more key on every
session and folder, in each place that writes them, and it still would not say what the row of the file means.

**An app started from a session on an added account** takes out the variables that `ORRERY_ACCOUNT_VARS` names, which the
node puts in such a terminal. Not every variable the launchers declare whenever `ORRERY_SESSION` is set: that would drop the
person's own export from a session on the usual account.

```toml
[[new-session.accounts]]
agent  = "claude"
name   = "Work"
folder = "~/.claude-work"

[[new-session.accounts]]      # optional: a name for the usual one
agent  = "claude"
name   = "Personal"

[[folders]]
name    = "payments"
account = { claude = "Work" }   # what New session picks there, for each agent

[[sessions]]
name    = "payments-api"
run     = "claude"
account = "Work"
```

- Writing this by hand does what the dialog does (0003). By hand, the proof of §5.4 is not run; a row that is wrong is §5.7.
- **A session on the usual account has no `account` key**, whatever its name. So it starts as today, on every version.
- `name`: 1 to 32 characters on one line, nothing hidden; one of a kind per agent, whatever the case.
- `folder`: `~/…` or a whole path. Refused: the usual one, the folder of another account of that agent, one inside or
  around either of those, and anything in Orrery's home. Compared on real paths, without case on Windows.
- `ade::accounts() -> Vec<Account { agent, name, folder }>` is the only reader. It reads `in_force(None)`, as `asking()`
  does (`ade.rs:385`): the person's file, never a repository's. A row that breaks a rule is left out and named, and a
  session on it does not start.
- `over()` (`ade.rs:1252`) drops `accounts` and `[[folders]] account` that come from a repository's file.

**Two versions of the app.** Read in `kept.rs:48` and `ade.rs` of the released 0.30.21:

| | 0.30.21 |
|---|---|
| `[[new-session.accounts]]`, `[[folders]] account` | Not known, ignored, named in the notice. Its updates and reports stay on: the key is not at the top of the file |
| `[[sessions]] account` | **The session does not start** (0200 §8). Right here: it would start on the other account |

That is why the list is under `new-session` and not a table of its own.

### 5.3 The start: the host turns a name into variables

1. The shell sends `terminal.open` as today with `launcher: "claude", account: "Work"`. It never sends a folder.
2. The host (`host.rs:684-710`, beside `saved::resume`) calls `accounts::fill(&mut msg)`: finds the row, checks the
   folder, and puts `account: { name, env: { CLAUDE_CONFIG_DIR: "C:/…/.claude-work" }, unset: […] }` in its place.
   A name it does not find, a folder that is not there, another machine: an error, nothing opened.
3. The node (`pty.rs` `Pty::start`) puts the launcher's `env`, removes `unset`, then puts the account's `env`. On Windows
   the variables of a terminal are read again from the registry, so the removal is on that list and not on the node's.
4. It answers `{ terminal, without: ["ANTHROPIC_API_KEY"] }`: the names that were set and are gone, never a value.
   `TerminalInfo.account` holds the name, so after the app starts again the header still says what **this process** uses.

New in the protocol: `TerminalAccount { name, env, unset }`, optional in `TerminalRequest::Open` (`terminal.rs:111-139`),
and `account: Option<String>` in `TerminalInfo` (570-589).

**A node of before would ignore the field and start on the usual account.** So `node.info` lists one more name,
`terminal.open.account` (`orrery-transport/src/node.rs:1165`), and the host opens nothing until it has **seen** it:
`Node::lists(name) -> bool`, false when the node has not said what it knows. The words: "This computer's Orrery service
is older than the app and would use your usual account. Restart the service, then start payments-api again." with the
button that exists for it.

A terminal on an account also carries `ORRERY_ACCOUNT_VARS=CLAUDE_CONFIG_DIR`. `detached()` (`cmd/node.rs:2407`) removes
what it names when a service is started from inside that session: else every later session would be on Work.

### 5.4 The proof, before an account is kept

`orrery.accountAdd { agent, name, folder, usual? }`, in the new `clients/app/src/accounts.rs`:

1. The rules of §5.2.
2. With `ready`: run it with `unset` removed and the variable on **an empty folder made for this**. It must say signed
   out. If it says signed in, the sign-in does not follow the folder: nothing is added. The empty folder is deleted.
3. Make the folder if it is missing (for the person alone where the system has that). One that is there is used as it is.
4. Run `ready` on it: signed in, or not yet.
5. Write the row. If the app closes between 3 and 5, an empty folder stays and no account: adding again uses it.
6. If Orrery's skill is in the usual folder, put it in this one (§5.8).

It answers `{ account, signedIn: true | false | null }`. `null`: this agent does not say.

- Two seconds and one probe at a time for each command, as `detect` has. Its output is thrown away: only the exit code is
  read. So a card never shows an address, a plan or a key.
- **Orrery opens no file of the folder.** The folders are listed by nobody; the only thing written there is the skill.
- Signing in is done by the agent, in the session's own terminal.

`orrery.accountState { agent, name? }` is step 4 alone, kept for a minute. New session asks it for the picked box only,
after it is drawn. `orrery.accountRemove { agent, name }` removes the row and the skill, and leaves the folder.

### 5.5 New session and Edit session

Under Run, a field **Account**, when the agent's launcher has the table and the session is on this computer. With no
account yet it is one line: `~/.claude` and `+ Add an account`. With one: the boxes, the usual one first.

- Picked at the start, the first that is there: the folder's `account` for this agent, else the usual one. The line under
  it says why: "payments used Work the last time."
- Create writes `account` on the session, and the folder's when it changed. Picking the usual one removes the folder's
  entry. A folder of a repository's list is not written, so it does not remember.
- Not signed in, with a first prompt typed: Create refuses beside the prompt and keeps it: "Work is not signed in yet.
  Create the session without a prompt, sign in, then send it." Where the agent does not say, it goes on: nobody knows.
- **Edit session** has the field. Another account is a restart (`needsRestart`, `spawn.ts:190`) and drops the saved
  conversation id: "Its conversation stays in Personal. It starts a new one in Work."

### 5.6 Continue, resume, restart

They go through the one start (`launch`, `lifecycle.ts:97-140`), so `--continue`, `resume --last` and a saved id are read
in that account's folder. Sessions opened again when the app starts too. A conversation of one account is not in the
other. `heal.ts` starts through the same door, and its test covers it.

### 5.7 When something is missing: it never starts on another account

| What | The session | What it offers |
|---|---|---|
| The folder was deleted or moved, or the row was written by hand and it was never made | Does not start: "Work's folder ~/.claude-work is not there." | **Make it** (empty: you sign in again) · **Edit session** |
| No account of that name | "No account Work of Claude Code in your file." | **Edit session** · **Open config-ade.toml** |
| The launcher no longer has the table | "Claude Code's extension does not know accounts." | **Add-ons** |
| It is on another machine | "Accounts are for this computer." | **Edit session** |
| It is in a repository's file | "The repository's file names an account. Only your own file does." | **Open the file** |
| The folder is deleted while it runs | Goes on, the header the same. The next start is the first row | |

The repository's row is marked by the host as rows with an unknown key are (`odd()`, `sessions.rs:2034`).

### 5.8 Orrery's own skill

The skill that lets an agent use `orrery command` is in `~/.claude/skills`. A second folder does not have it, and there
the agent would know nothing of the app. So `agents.rs` gets `Place { agent, root }`: the usual roots, then every
account's folder. Install, update, status and uninstall go over places instead of agents, in the app and in
`orrery skills`. Codex reads its skills from `~/.agents/skills` whatever `CODEX_HOME` says; only its `AGENTS.md` block is
added. A place is filled only when the agent's usual folder has it: nobody gets a skill they removed.

### 5.9 Asking your own agent, and cost

Lines and suggestions (0213) go on being asked on the usual account. **A session on an account of its own is never in
such a question**, nor in one about its folder: else the words of the company's session would be read by the private
account. Pressed in the menu, it says: "payments-api is on Work, and Orrery asks on your usual account." Settings, Cost
counts the same questions as today and says in one line that they are the usual account's. The record keeps no account.

`agent_lines.rs`: `session_row()` answers `No::Account`; `folder_sessions()` leaves those rows out.

### 5.10 Agents that create sessions

`orrery.session.create` takes `account`: "The name of one of the person's accounts of that agent." Left out, the first
that is there: the caller's own when it runs the same agent, the folder's, the usual. A wrong name is refused with the
names there are. **Naming another account than the one it would get asks the person first**, in the question that exists
for sessions made by agents: which account pays is theirs to say, and Undo does not give back what was spent. What the app says after it has the account: "api created payments-tests · Claude Code · Work". The
question asked over the limit says it too. `orrery.session.list` answers `account` for each session.

## 6. Screens and states: board first

In `design/desktop/desktop.dc.html`, before any code. Existing boards are edited; the dialog is a new figure on
`new-session`.

| Board | States |
|---|---|
| `new-session` | No account yet · two boxes, one picked with "payments used Work the last time." · picked and not signed in · asking (the box keeps its size, no spinner before 300 ms) · five accounts and a name of 32 characters · refused prompt · an agent with one account: no field |
| The dialog **Add an account of Claude Code** | Name, Its folder (filled in as `~/.claude-work` while the name is typed, until the person changes it), "Settings, conversations and the sign-in of this account stay in it. A folder that is there already is used as it is." · optional **The one you use now is called** · checking · added, not signed in · added, already signed in · refused: the two do not stay apart · refused: a folder of another account · agent that does not say (pi) |
| `edit-session` | The field, and the line about the conversation |
| `agent-session`, `pane-menu` | The header's tag |
| `settings-new-session` | The list: name, agent, folder, sessions on it, **Remove** · none · a row that is wrong, with why |
| `play-stop` | Each row of §5.7 |

**The dialog's words.** Under the fields: "Orrery keeps the name and the folder. It never reads the sign-in." Buttons:
Cancel, **Sign in**. Sign in adds the account and picks it in New session; **Create** opens Claude Code, which asks to sign
in. Refused: "Claude Code says it is signed in with an empty folder, so two folders would share one account. A Console
sign-in without a key does this. Nothing was added." pi: "pi does not say whether it is signed in, so this was not
checked."

**The header.** A tag with the account's name between the session's name and the path, in `PaneHead` (`pane.tsx:155-230`).
It is not in the part that is cut first, and at the narrowest it is cut last, after the path and the model. When an agent
has an added account, every session of that agent has a tag, the usual one too ("Usual" when it has no name): no tag would
read as "I do not know". It is a word, so it needs no colour. Its tooltip: the folder, and what was taken away.

**The sidebar.** The card asked for the name there. The sidebar has folders and no sessions (0179, 0210), and a folder can
hold both accounts. So the name is in the tab's tooltip, in Go to and in the session's menu, and a folder says nothing.

**Taken away variables.** Footer, the first time in a run of the app for each account: "payments-api runs on Work, without
ANTHROPIC_API_KEY from your environment: that key would have paid instead." Then only in the tooltip.

**Remove** asks when sessions are on it: "2 sessions are on Work. They will not start until you pick another account for
them. Its folder and its sign-in stay on your disk." Undo puts the row back.

Keys: the boxes are one tab stop and arrows move in them, as Run's tiles; `+` is the last. 760 px wide and less: one box a
line. No terminal client draws this: accounts are the desktop's, and `orrery`'s own agent has its own sign-ins.

## 7. Parts, no shared file

| Part | Files |
|---|---|
| **1. Core and node** | `core/crates/orrery-ext-api/src/manifest.rs`, `orrery-config/src/ade.rs`, `orrery-proto/src/terminal.rs`, `orrery-node/src/terminal/{mod,pty,wire,registry}.rs`, `orrery-node/src/cmd/node.rs`, `orrery-transport/src/node.rs`, `orrery-skills/src/agents.rs`, `orrery-cli-core/src/cmd/skills.rs`; the three `orrery.toml` |
| **2. Host** | new `clients/app/src/accounts.rs`; `clients/app/src/{sessions,host,node,extensions,agent_lines}.rs`; `clients/desktop/src/{session_actions,skills}.rs` |
| **3. Shell** | `clients/app/ui/{panels.tsx,wiring.ts}`; `clients/desktop/ui/{sessions,lifecycle,spawn,create,session-actions,session-acts,goto}.ts`, `{pane,strip,session-menu}.tsx`, `screens/{new-agent,settings}.tsx`, new `screens/add-account.tsx`; its Rust tests in `clients/desktop/tests/`; the board, first |
| **Main agent** | The decision, docs, changelog, `product/patterns.md`, the version that brings the launchers |

**Names fixed between them.** Config: `Account { agent, name, folder: Option<String> }`, `Session.account`,
`Folder.account: BTreeMap<String, String>`. Wire: `account: { name, env, unset }`, the answer's `without`,
`TerminalInfo.account`, `terminal.open.account`. Host calls: `accountAdd`, `accountState`, `accountRemove`; `sessionSave`
and `folderSave` take `account`; `orrery.sessions` answers `ownDefaults.accounts`; `orrery.launchers` answers
`account: { usual }`, and never `unset`. Part 2 starts when part 1's types compile; part 3 works on the names above.

## 8. Proof

No real agent: a small program stands for the CLI. It prints its variables' **names**, and its `ready` answers from a
file in the folder it is given.

| Level | Tests |
|---|---|
| Manifest | `a_launcher_says_which_variable_moves_its_folder`, `an_accounts_variable_is_never_path_or_orrerys`, `a_variable_is_not_both_set_and_taken_away`, `the_three_launchers_of_ours_have_accounts` |
| Config | `accounts_are_read_from_the_persons_file_only`, `a_repositorys_folder_names_no_account`, `an_account_on_the_usual_folder_is_refused`, `two_accounts_in_one_folder_are_refused`, `a_folder_inside_anothers_is_refused`, `a_wrong_account_is_named_and_the_others_stay`, `a_renamed_folder_keeps_its_accounts` |
| Node | `an_account_moves_the_folder_of_its_program_only`, `what_would_win_is_gone_and_named_without_its_value`, `a_terminal_says_its_account_after_a_client_comes_back`, `a_service_started_in_a_session_leaves_its_account`, `node_info_lists_terminal_open_account` |
| Host | `a_node_that_does_not_list_accounts_opens_nothing`, `a_node_that_says_nothing_opens_nothing`, `a_folder_that_is_gone_opens_nothing`, `an_unknown_account_opens_nothing`, `a_repositorys_session_with_an_account_does_not_start`, `an_agent_that_mixes_two_folders_adds_nothing`, `adding_makes_the_folder_and_keeps_one_that_is_there`, `a_probes_output_is_not_kept`, `removing_leaves_the_folder`, `an_accounts_session_is_in_no_question`, `the_skill_goes_to_a_new_account_when_the_usual_has_it`, `create_takes_an_account_and_names_the_ones_there_are` |
| Shell, headless | `new_session_picks_the_folders_account`, `an_agent_with_one_account_has_no_field`, `sign_in_adds_and_picks`, `a_prompt_waits_for_the_sign_in_and_is_kept`, `another_account_is_a_restart_and_a_new_conversation`, `continue_stays_on_its_account`, `the_header_says_the_account_of_the_process`, `the_header_keeps_the_account_when_narrow`, `a_missing_folder_offers_make_it`, `undo_of_a_deleted_folder_brings_its_accounts_back`, `an_agents_session_says_its_account` |
| By hand, by the person | Two real Claude accounts side by side, for an hour; the same with Codex; 0.30.21 opened on the file; macOS |

The first row by hand cannot be done by the builder: no paid call, and the sign-ins are the user's.

**Targets.** With no account: no process, no read and no line more than today at the start, and the message to the node is
the same byte for byte. With one: opening a session takes under 5 ms more in the host. New session draws at once and
waits for no probe. Adding takes under 5 s, or says which command did not answer. Zero files of an account's folder opened
by Orrery besides the skill's (checked in the test with a folder whose `auth.json` cannot be read).

**Docs, in the same change.** `docs-site/use/desktop.md`: "Two accounts of one agent" and its limits, and line 1409.
`docs-site/extend/launchers.md`: the table, and its "Other command", which the app does not have, goes. `config-keys.md`:
the three keys. `reference/cli.md:219`: the default folders and your accounts' folders. `providers.md:236` stays true. Plan 20's
Clip coverage: a row, "not recordable yet": the desktop app.

**Changelog:** "Two accounts of Claude Code, Codex or pi at the same time: add one in New session, and each session says
which it uses."

## 9. Limits, for the docs

- Claude Code, Codex and pi only, on this computer, in the desktop app.
- **An account is a whole folder.** Settings, permissions, MCP servers and conversations of one are not in the other. A new
  one starts empty.
- A Console sign-in without a key is not kept apart by Claude Code. Adding refuses when it sees one, but making one later,
  in either account, reaches both, and signs the claude.ai one out.
- **Variables are taken away for everything the agent runs.** A test of yours that needs `ANTHROPIC_API_KEY` does not find
  it in a session on an added account. Put it in the project's own file.
- The usual account starts as before, with what your environment has: a key there still wins on it.
- A company's managed settings, and a project's settings that name a key or a key's program, hold in every account.
- Cloud sign-ins (AWS, Google, Azure) are the computer's and are not taken away.
- pi does not say whether it is signed in: nothing is checked and nothing warns before a prompt.
- "Signed in" is what the agent says of itself. Orrery does not know whose account it is: two folders signed in to the
  same person are not noticed.
- Older versions of the app do not start a session on an added account. Remove its `account` line to use it there.
- Removing an account deletes nothing on disk. To sign out, do it in the agent first.
- `claude --continue` typed by you in a shell reads the usual folder.

## 10. Impact, and the decision needed: draft, proposed, next free number

**Accounts are the person's, and a launcher says how.** 1. A launcher may declare the variable that moves its folder, how
to ask whether it is signed in, and the variables that would win (amends 0148). 2. Accounts are in the person's file: a
name and a folder; a repository's file names none, and a session of its that does, does not start. 3. The host turns the
name into variables; `terminal.open` may take variables away (amends 0205). 4. What cannot be done on the account named
is not done at all: never another account in its place. 5. Orrery reads no sign-in: it reads one exit code. 6. The header
says the account of the running process. 7. An agent that creates a session may name an account of the person's, by its
name; another than the one it would get asks the person first (amends 0207 and 0209). 8. A session on an added account is in no question to the person's agent (amends 0213).

- **Invariants:** none moves. Trust, consent and policy are not touched; what a repository brings still does nothing by itself.
- **Defaults cost nothing:** no account, no work.
- **DX:** any launcher gets accounts from one table of data. `orrery.launchers` for views does not change.
- **`vision.md` §5:** one row. **`product/patterns.md`:** under "What a repository brings does not act by itself", accounts.

**For the user to settle:**

1. Point 7: may an agent choose which account pays without a press? The builder's choice (2026-12-31): no, it asks. The
   card lets an agent name an account, and it still can; the press is what is added.
2. The name in the header, tooltip and Go to, not in the sidebar (§6).
3. Taking keys away from everything an added account runs (§9). The other way is to refuse to start while one is set.

## 11. Attacks on this design

| Attack | Answer |
|---|---|
| "It is an environment variable. An alias does it" | An alias gives a shell tab: no Continue, no state, and nothing says who pays. The variable is the easy tenth; not using the wrong account unseen is the rest |
| The user said "rework or remove" | Then: "now I understand the idea and I think it's really good", if the folder can be moved. §1: it can, for three |
| A lying header is worse than none | So it says what the node started the process with, not what the file says now |
| Someone runs `/login` as another person in Work | It says "Work": the folder's name, never a person's. Same in the docs |
| `unset` gets old when a maker adds a variable | It is data in an extension, released without the app. A drift is caught at adding, when the variable is set then |
| `ready` on an empty folder writes something elsewhere | Read as asking only. Not seen on macOS: §12 |
| Two windows add the same account at once | The write is under the file's lock and the rules are checked there again. The second is refused |
| Too much for one run | What can go first, in this order: Edit session's field, `orrery.session.create`'s field, §5.8. Never §5.3, §5.4 or §5.7 |

## 12. Not verified

- Two real accounts at the same time, for any of the three. The makers' pages say yes; nobody here saw it.
- macOS: that `claude auth status` with an empty folder says signed out. Two comments on #24963 said the Keychain entry
  was shared; the page now says it is per folder. The proof of §5.4 catches it if they are right.
- Codex and pi with a new folder on this PC: Codex was read in its source, on its main branch, not in a release.
- Which wins in pi, a key in the environment or its `auth.json`. The design does not depend on it.
- Whether `ANTHROPIC_CONFIG_DIR` in the account's folder would keep Console sign-ins apart. If a try says so, it is one
  more variable, and a limit goes.
- That sending a folder's path in the form `C:/…` suits each of the three on Windows.

## 13. Way back

Remove the field, the dialog and `accounts.rs`; the launchers' table then does nothing. Sessions that have `account` must
keep refusing to start, or lose the line by the person's hand: dropping the key quietly would move them to the other
account. The folders are the agents' own and work in a shell with the variable. Nothing of the person's is converted, so
nothing has to be converted back.
