# Orrery patterns

Each shared pattern, when to use it, and where it is used.

## A credential belongs to an address, not to a name

- **What:** a token, a key or a header is looked up by the address it was given for, and never follows a request elsewhere.
- **When:** anything that sends a credential to an address a repo, a server or an extension can choose.
- **How:** `orrery_mcp::oauth::address_of` for a whole address, `url::Url::origin` for scheme, host and port.
  Compare parsed addresses, never text. No match means nothing is sent.
  What decides who answers there (`routes` in `cmd/mcp.rs`) is not a repo's to set for an address given outside it.
  Read what each file wrote (`Provenanced::all`, `keys_under`), not the merged table, which can forget it.
  A sign-in code belongs to the issuer that made it: `AuthServer::issued` is asked before the code goes anywhere.
- **Used by:** MCP tokens (`token_grant`), MCP headers (`drop_strays` in `cmd/mcp.rs`), the MCP SSE endpoint
  (`resolve_endpoint`), redirects (`same_origin_redirects` in `net.rs`), MCP sign-in (`login` in
  `orrery-harness/src/mcp.rs`).

## Orrery's own folder is closed to file tools

- **What:** settings, sign-ins and trust answers cannot be read or written by an agent's file tools, whatever the rules say.
- **When:** anything that opens a file whose path a model, a repo or an extension can choose.
- **How:** ask the policy engine; `outcome` refuses through `Homes` (`orrery-policy/src/home.rs`). Never compare the path yourself:
  links, `..` and case are settled by `real_path`. Open what `real_path` gives, never the path as written: `LocalBroker` does it
  for every tool. A new folder in Orrery's home is closed until it is added to `READABLE`, which only takes what holds no
  setting and no sign-in.
- **Limit:** an agent over ACP opens files in its own program; Orrery answers its question and cannot hold it to the answer.
- **Used by:** every file tool, ACP agents, skills' scripts and mods' feeds. Views have a stricter check of their own (`guarded` in `view.rs`).

## A session's settings come from its own folder

- **What:** a session in a folder runs on that folder's settings, trust and rules, as `orrery` started there would, and never on those of the program that hosts it.
- **When:** anything that starts, resumes or reads settings for a session whose folder a person or a client chose.
- **How:** `layer::locate` gives the project root and the working folder, `apply_layers` (`orrery-cli-core/src/cmd/mod.rs`) turns the
  folder's layers into a setup, and `rules_for` (`orrery-node/src/cmd/node.rs`) the rules, by whether a profile was named at the start.
  Settings that do not resolve refuse the session: never fall back to the host's. Trust is asked and stored for the project root.
- **Used by:** the terminal's own start (`setup_from`), folder sessions at start and at resume, the desktop's trust answer (`trust` in `app/src/sessions.rs`).

## Ending a session waits until it is over

- **What:** an end is answered once nothing of the session runs: its turn, its processes, its servers. After it, no client can give it work.
- **When:** anything that stops, deletes, moves or restarts a session, or removes the folder it works in.
- **How:** node side `sessions.end` (`end_and_wait`, then `stop`), each part with a time limit; for a terminal `terminal.close` with `tree`, about 4 s at most. App side `end` in `app/ui/panels.tsx`;
  `closeForGood` when what follows cannot be undone: it fails when the end fails, and the caller keeps the session and its folder.
- **Used by:** Stop, Delete, Edit's restart, Stop all and quit, containers, Cloud's stop and handoff. While a session is being deleted, `goingAway` in `lifecycle.ts` refuses a start, a restart and a second delete.

## Text for a program goes through one door

- **What:** text a person pastes or drops, or that a view, an extension or New session sends, reaches a program as text only: no control
  character but tab and line breaks. Text plus Enter is never written while the program's agent asks something.
- **When:** anything that writes to a terminal and is not a key the person pressed.
- **How:** a paste: `forProgram(tab, text, true)` (`app/ui/terminal.tsx`), the only place that writes the paste marks. Text plus Enter:
  `sendText` (`app/ui/panels.tsx`), which asks the person, then sends `terminal.input` with `guard`; the node checks it as it writes
  (`Signals::refuses`). Never call `typeTo` with text, and never check only what the tab shows: it can be late.
- **Limit:** an agent that reports nothing cannot be guarded; the question warns only of what is known.
- **Used by:** Ctrl+V, right click, nsh's own paste, dropped files, pasted images, `agent.send`, a surface's `prompt.send`, the first prompt.

## A no holds while the file cannot be read

- **What:** a setting that stops something from acting by itself still stops it while its file cannot be read. And no setting is lost
  when two files are put together.
- **When:** anything that sends, updates or restarts without being asked, and every function that copies settings by hand.
- **How:** what sends refuses on the load's error (`target_of`, `look` in `desktop/src/feedback.rs`); a reader that must go on takes
  `AdeConfig::unread`, never the defaults. A merge takes the struct apart by name, with no `..` (`AdeConfig::over`), and one test
  sets every key. A window's code acts on a yes, never on the absence of a no.
- **Limit:** a folder's own no is not seen while its trust cannot be read.
- **Used by:** error reports, Send feedback, update checks, extension updates, the service's restart.

## A command is checked with its folder

- **What:** a rule that names a command holds in the workspace. A command that runs elsewhere is a question of its own, which shows the folder.
- **When:** anything that starts a command in a folder a model, a repo or an extension can choose.
- **How:** `PendingCall::spawn(line).in_folder(real, roots)` with the folder from `real_path`, and start in that same folder. In the
  harness `PolicyBroker` does both (`command` in `orrery-harness/src/broker.rs`): go through `spawn` or `spawn_background`.
- **Not for:** a folder Orrery itself chose (a skill's own folder for its script).
- **Used by:** `bash`, `tasks.start`, the git tools, graders, extensions, ACP terminals, `permissions explain`. Views have a check of their own (`check_exec_cwd`).

## One way to start a program

- **What:** a program that may be a shell, a `.cmd` or a `.bat`, or that an agent or an extension chose, is started through `orrery_ext_api::proc::command` or `tokio_command`.
  It opens no console window, and on Windows `cmd` never takes a program from the current folder (a `git.bat` in a repository).
- **When:** any new launch. After `env_clear` or a whole new environment, call `no_current_dir_lookup` again.
- **Not for:** a person's own shell in a terminal, which stays as Windows made it. So the node itself starts without the variable
  (`detached` in `orrery-node/src/cmd/node.rs`), and `Pty::start` sets it only for a `.cmd` or `.bat`: an agent's npm launcher.
- **Also not needed for:** an `.exe` we name ourselves (`git`, `explorer`): Rust never looks for it in the current folder.
- **Look a name up** without the empty entries of `PATH` (they name the current folder), and refuse a bare name found nowhere.
- **Used by:** the broker, extensions, tool and language servers, ACP agents, terminals, views' programs, the check for installed agents.

## A question that appears by itself does not take the keys of someone who is typing

- **What:** with text in the message, keys go on to the message and a key (Tab) hands them to the question. With an
  empty message the question has them after half a second without a key. Esc and Ctrl+C still stop.
- **When:** anything that asks and was not opened by the person's own key.
- **Where:** `bar_has_keys` in the terminal client (`harness/clients/ratatui/src/app.rs`), the web chat's
  `consent.component.ts`. Still to do: lists of choices an extension opens (`Fmy5zweqr2q`).
- **Limit:** the first letter of a message begun at an open question still answers it.

## An answer typed into another program's prompt needs to know the prompt

- **What:** keys are typed into another program's prompt only when the program said which prompt it is, and that one is on a
  list of prompts whose keys are known. No record, no button.
- **When:** anything that answers, confirms or picks in a program Orrery does not own, from outside its terminal.
- **How:** the launcher names them (`orrery node asking --tools`), the node checks (`orrery-node/src/terminal/signals.rs`), the
  window only draws what the ask carries.
- **Limit:** the list is kept by hand, and the keys are observed rather than documented.
- **Used by:** Allow and Deny in Needs you.

## A yes counts only for what was shown to its end

- **What:** a question wraps the whole request. One that does not fit is paged; allowing does nothing until every row was drawn,
  and does not turn the page, so a key held down never allows. Deny works at once. Characters that would not show are written out.
- **When:** anything a person allows from text somebody else wrote.
- **Where:** `Request` in `harness/clients/ratatui/src/app/screen.rs`, `request_rows` in `cells` and `cells-ts`. Still to do: the
  keys of the web and desktop cards (`Fmy64je8ad9`).
- **Limit:** shown is not read.

## One sandbox for WebAssembly, with every limit in one place

- **What:** one engine and one set of ceilings for tools and views. A limit counts for the whole guest, not for one part of it: one memory, a
  capped table. Language features our guests do not use are off, and stay off when a new version turns them on.
- **When:** anything that runs a component somebody else built.
- **Where:** `WasmHost` and `Ceilings` in `harness/core/crates/orrery-host-wasm`; the desktop's views use both
  (`harness/clients/app/src/wasm_views.rs`).
- **Limit:** a new version of `wasmtime` needs its new defaults read, and even dozens (48) are the versions that get fixes for two years.

## Settings are read through one door that cannot fail

- **What:** a reader of the settings always gets a setup: the file's, else the last one that did read, else the defaults, with why.
  In trouble nothing is saved over the file, and every switch that lets something act by itself is off.
- **When:** any file a person edits by hand and the app needs to start.
- **How:** `in_force` for the values, `text_in_force` for the document, `edit` to write (it refuses in trouble). What decides on
  removing something reads the file strictly, never the copy. In the window: `saveRefusal` before anything is made or removed,
  `held` before a save that nobody pressed.
- **Where:** `harness/core/crates/orrery-config/src/kept.rs`; `trouble.ts` and `config-sync.ts` in `harness/clients/desktop/ui`.
- **Limit:** one copy. A file that reads with less in it is taken as it is.

## A security update is checked where the code runs

- **What:** after an update, look for the old copy in what is built: a library can carry its own copy that a lock file does not show
  (Monaco has its own DOMPurify). Never force a version to quiet a report.
- **When:** any update made for a security report.
- **Where:** `product/designs/run10.md`. A check that does this for every change: `Fmy68o8t743`.

## A command the person typed is not the agent's

- **What:** a command line a person gives Orrery on their own command line starts unless a rule that matches it says otherwise. The built-in
  "ask before a command", the closed default and the agent's scope are about what an agent wants.
- **When:** Orrery runs something the person wrote themselves, in this very start. Never for text from config, a repository, a file or a model.
- **How:** `Harness::allows_command` before anything is spent, `Harness::check_command` to run it. Both go through
  `PolicyEngine::check_typed`, so a deny holds and the audit has it. It keeps the end of the output, and ends with everything it started.
- **Where:** `orrery run --until` (`orrery-cli-core/src/cmd/run.rs`, `orrery-harness/src/until.rs`). Next: `/until` in a session (`Fmy6kb98icm`).
- **Limit:** runs that belong together share one budget only after `Agents::share_budget`.

## The built-in rules never outrank what a person wrote

- **What:** the built-in ask before a command is a rule with its own source name. Whatever a person wrote about commands is read first.
- **When:** anything that treats a default differently from a written rule: the order, a consent mode, what "always" keeps, an extension's own program.
- **How:** `floor_spawn_ask` (`orrery-policy/src/engine.rs`) is the one test for it, `ResolvedRules::names_commands` says whether somebody lists commands, and
  `PolicyEngine::in_mode` is the one place a consent mode answers. When the default goes away is `floor_for` in `orrery-config/src/merge.rs`.
- **Where:** `check`, `check_typed`, `check_own_spawn`, `settle_as`, `explain`.
- **Limit:** commands only. For the other aspects a list still replaces the default.

## Every key of `config.toml` is in one table

- **What:** a key, the type its reader takes, and whether a profile can set it. The start, `config set`, `config explain` and the test of the reference page
  read the same table, so they agree. `nearest` there is the one "did you mean".
- **When:** a new key goes in the table in the change that reads it, and on the reference page. In doubt its kind is `Any`: a false note teaches people to
  ignore them all.
- **How:** `orrery-config/src/keys.rs`. A mistake is a note. A limit that cannot be read is an error (`validate::amounts`): it is never taken as "no limit".
- **Used by:** the start of every command and session, `orrery config set` and `explain`, `orrery-runner` for a manifest's keys (`nearest`).
- **Limit:** `config-ade.toml` has its own reader. Which file may set a key is not in the table yet.

## What an extension offers is read when it is used, and what the config says of it when it starts

- **What:** the registry of what extensions registered is asked at each use (`covers` for interceptors), never judged once at the session's start. What
  `config.toml` says of an extension (where, settings, `granted`, `resident`) is one record, `Installed::of`, for every load after the start.
- **When:** a new thing an extension can offer or the config can say of it. A question such as "does any extension have one" asked at the start is a bug:
  `/extensions reload` attaches more later.
- **How:** `orrery-harness/src/stage.rs` and `build.rs` (`Installed`, `reload`). A part that costs something when nobody uses it asks once a pass, at its start,
  and keeps that answer for the pass (`build_context` in `orrery-kernel/src/turn.rs`).
- **Used by:** interceptors and their rules, tools, commands, providers.
- **Limit:** context sections, and the context, router and driver taken by name, are still taken once at the start.

## A wait that ends hands over what it waited for

- **What:** a call can wait for long work. When the call ends first, the result is not kept for it: it goes where background results go.
- **When:** any call that waits for something that goes on without it: an agent now, a background command next.
- **How:** a guard dropped with the wait (`Joining` in `orrery-harness/src/build.rs`) calls `Agents::leave`, and `hand_over` gives the report to the producer,
  busy or idle. A stop that ended both is silent: the end is stored with `quiet`. The state is read again under the lock that marks the work done.
- **Used by:** `agents.join`, for Rust and Node extensions and typed commands.
- **Limit:** a wait that never began hands over nothing.

## A branch numbers on from where it forked

- **What:** a row's number rises along its whole ancestry, so "up to here" means the same for a parent and a fork. The order is the ancestry's, never a sort by number.
- **When:** any store of sessions, and any code that compares numbers of rows.
- **How:** `next_seq` in the store, `effective_mark` in `orrery-session/src/algebra.rs` for the summary a branch stands on, the conformance suite for every store.
- **Limit:** forks stored before 0.6.0 number from 1.

## One reader of a terminal's state

- **What:** everything that says what a program in a terminal is doing ends in one small state machine, which knows which source wins and when a question is over.
- **When:** a new source of state (a hook, an escape sequence, a key). Never a second copy in a client.
- **How:** `Signals` in `orrery-node/src/terminal/signals.rs`. Order: hooks, the program's record (OSC 7501), OSC 9;4 with 9 and 777, the bell. Clients draw `terminal.state`.
- **Used by:** Orrery Desktop, its notifications and tray; the terminal client sends the record.
- **Limit:** text a program prints can fake a state, so it never gives an Allow.

## A tool sizes its page to what the model gets

- **What:** the kernel tells each call how large its result may be before it is cut (`result_bytes`, in bytes of JSON). A tool with more to say answers one page
  that fits, and its last line names the next call.
- **When:** any tool whose answer can be longer than a small model's cap: a file, a list, a log.
- **How:** `ctx.budget.result_bytes`; `read` in `orrery-ext-tools-builtin/src/files.rs` measures the page as the kernel does (`Outcome::model_len`).
- **Used by:** `read`. `grep` and `glob` keep their counts and are cut by the kernel.
- **Limit:** absent on a host before 0.6.0; a hook that adds text after the tool can still push a page over.

## A session has an id; a name is only shown

- **What:** each `[[sessions]]` row has an `id` that stays through a rename, a restart and a stopped terminal. The app writes it once; a row it cannot write (a repository's file, a file that does not read) gets one made from its name, starting `n-`.
- **When:** anything that points at a session from outside the shell: an action, a call, something stored.
- **How:** `give_ids` in `clients/app/src/sessions.rs`; `sessionOfId` and `resolve` in `clients/desktop/ui`. The id is tried first; a name is only answered with "its id is …".
- **Used by:** `orrery.session.list`, `open`, `focus`, `rename`; `desk.sessions()[].sessionId`; the threads of a session (`state/threads/<id>.json`). Not yet: `[[tabs]] panes`, `desk.sessions()[].id`, the match of a terminal to its session.
- **Limit:** an older app does not start a row that has `id`.

## A line nobody pressed for never replaces the person's own offer

- **What:** the footer holds one offer. One made for an agent or an extension is not shown while the person's own Undo shows: it goes to the notices.
- **When:** any line with a button that an agent, an extension or the app raises by itself.
- **How:** `offerUndo`'s "who asked" in `clients/desktop/ui/lifecycle.ts`.
- **Used by:** the rename line, the Show line, a view's notice with an action.
- **Limit:** the caller's Undo is given up in that case; the rename stays in the notices.

## The host asks the shell and waits for its answer

- **What:** an action of the app that only the window can carry out asks the shell, waits 20 s at most, and is refused at once when the shell does not listen yet. At most 16 wait.
- **When:** an app action that needs what only the shell knows: what is open, what has the keys.
- **How:** `ShellAsk` in `clients/desktop/src/shell_ask.rs`; the shell answers on its own channel, which no view can reach.
- **Used by:** `orrery.feedback`, the six `orrery.session.*` actions (`create` and `remove` wait 35 s).
- **Limit:** a call that timed out may still be carried out by the window.

## A pinned folder reads as open everywhere, and one function orders the folders

- **What:** `pinned` wins over `open` in what the host answers, and the order "pinned folders, places, others, each in the file's order" is written once.
- **When:** anything that lists the open folders, draws them, or closes, deletes, moves or renames one for someone else.
- **How:** `list` in `clients/app/src/sessions.rs` answers `open` for a pinned folder; `inOrder` in `clients/desktop/ui/pins.ts`, through `shownFolders`. Pinned or unpinned and moved in one save: `folderMove` with `pinned`. A close or delete is refused by the row's `pinned` in the host.
- **Used by:** the sidebar and its groups, the top bar, next and previous folder, the folder shown after a close, Go to, the lists of folders in menus and dialogs; `folderOpen`, `folderRemove`.
- **Limit:** `folders()` and `drawnFolders()` stay in the file's order: "the first folder" does not move with a pin, and a view is not told what is pinned.

## One start of a session

- **What:** the two steps every new session goes through, adding its worktree and starting it once saved, are written once.
- **When:** anything that makes a session.
- **How:** `addWorktree` and `startSaved` in `clients/desktop/ui/create.ts`. A caller of them keeps its own checks and flow around the two; a picked model or effort reaches the command line only through `pickedArgs`.
- **Used by:** the New session dialog, `orrery.session.create`.
- **Limit:** the save between the two is each caller's: a failure there, or the app closing, leaves the worktree.

## A caller's limit becomes a question

- **What:** an act an agent or an extension can repeat is counted in the host, for all callers together, and past the count the person is asked instead of the call being refused. After a no, further calls over the limit are refused for ten minutes with no question.
- **When:** any exposed action whose repetition costs something: money, processes, disk, the person's rows.
- **How:** `Recent` (the last N instants in a window) and `Limits` in `clients/desktop/src/session_actions.rs`: checked and counted under one lock; the shell gets `ask: { n, per }`, writes no number of its own, and answers `declined` on a no.
- **Used by:** `orrery.session.create`, `orrery.session.remove`.
- **Limit:** in memory, so a restart forgets; "who" is not proven, so one caller can use up everyone's count.

## A line beside an answer is the question's own words, or ours

- **What:** where the person answers a question (Needs you, the pane's header), the text shown is the question's own words, or a fixed sentence of the app. A window title never stands there while the session waits: any text a program prints can set one.
- **When:** anything drawn beside Allow, Deny or a waiting agent.
- **How:** `noteOf` in `clients/desktop/ui/needs.tsx` for the words; `lineOf` in `clients/desktop/ui/lines.ts` gives no title in `needs-you`.
- **Used by:** Needs you, the pane's header, the tab's tooltip, Go to.
- **Limit:** the line the person wrote may stand in the header, beside the question.

## A text from outside is one plain line

- **What:** a text the app did not write is drawn after one cleaner: breaks become spaces, control characters and those that hide or turn text are dropped, and it is cut to a length.
- **When:** a title, a description, a program's name, a question: anything from a program, a repository's file or the wire.
- **How:** `plain_line(text, max)` in `orrery-proto/src/terminal.rs`; `plainLine` in `clients/desktop/ui/lines.ts` for what only the window sees. The two hold the same list of characters: change both.
- **Used by:** a terminal's question, folders' descriptions, sessions' lines, titles, the programs a Stop names.
- **Limit:** it takes the joining characters of emoji and of Persian out, so it is not for text sent to a program.

## Living parents end, the marker only names

- **What:** a Stop ends the session's program and what is under it by parents that still run. What detached itself carries a marker in its environment: it is named, and ended only when the person asks. Never by a name or a port.
- **When:** anything that ends, lists or counts what a session started.
- **How:** `Trees` in `orrery-node/src/terminal/tree.rs`; the marker is `ORRERY_TERMINAL_RUN`. A pid and its start are checked together before anything is ended, no pid comes from the wire, and an `orrery node` is neither ended nor named.
- **Used by:** `terminal.close` with `tree`, `terminal.left`.
- **Limit:** a program that drops the marker is not named; WSL and Docker are not seen.

## A file opens through Files, and the app picks who draws it

- **What:** a file is opened as an item of the Files pane, and one function says whether Files or a viewer draws it. Nobody who opens a file picks the viewer.
- **When:** anything a person, an agent or a view opens as a file.
- **How:** `run("open-file", [path, root, line])` from another extension, `desk.openItem("files:editor")` inside Files. `drawnBy` in `clients/desktop/ui/viewers.ts` answers; the layout, the focus, the switch and the posts all ask it through `viewing.ts`. Nothing is stored on the item.
- **Used by:** the Files tree, Search, Changes, Review, Go to, a language server's "go to", an agent's `files.open`.
- **Limit:** Files must be on. A path in a terminal does not open yet.

## What a repository brings does not act by itself

- **What:** what comes with a folder is offered and named as the folder's, never the default, and its use is not remembered. It does not inherit a choice made for an installed thing of the same id.
- **When:** a repository's extension or file could take over something the person did not press.
- **How:** Rust says whose it is (`Installed.workspace`, sent as `workspace` on the kind); the window reads that, never a path. A choice of the person is read with `in_force(None)`, their file alone.
- **Used by:** viewers and `[layout.open]`; agents a repository's extension declares; `[layout.lines]`.
- **Limit:** it does not replace trust: a repository's extension runs only once its folder is trusted.

## One door to the person's agent

- **What:** whatever asks an agent a question by itself goes through one function: text in, text out. It checks the yes, the size, the queue, the pause and the sign-in, starts the program with no tools, and writes the record. The caller passes the words and who it is.
- **When:** the app, and later an extension, wants a model's answer without a session.
- **How:** `Core::ask_agent` in `clients/app/src/agent_ask.rs`. How a CLI is asked is data of its launcher (`[provides.launchers.ask]`), never a case in our code. The text goes on standard input, never on the command line.
- **Used by:** the lines of folders and sessions (`agent_lines.rs`).
- **Limit:** views and agents have no way to it. One question at a time.

## A mistake is never a yes

- **What:** a setting that lets something leave the machine is read as off when its table has a wrong value or an unknown key, or when the file does not read. A notice says which line.
- **When:** any key that sends, spends or grants.
- **How:** `ade::asking()` in `orrery-config/src/ade.rs`, which asks for the file's trouble and `slip` before it answers. A repository's value is not read (`in_force(None)`).
- **Used by:** `[new-session.ask]`; error reports and updates follow the same rule.
- **Limit:** a typo turns a feature off that the person had on: the notice must say so.

## A program held with all it starts

- **What:** a program the app starts and must be able to end is held as a tree: ending it ends what it started, and on Windows the app's own crash ends it too.
- **When:** a program that runs unseen, with a time limit.
- **How:** `spawn_held` in `orrery-ext-api/src/proc.rs` gives a `Held`; `end()` ends the tree. Not for a session's terminal: that is `Trees` (living parents).
- **Used by:** questions to the person's agent.
- **Limit:** on macOS and Linux, after a crash of the app, the program runs to its end.

## A record that only grows is folded by day

- **What:** a file of one line for each event is appended to, never rewritten for one event. Past a size its oldest whole days become one line of totals each, and the totals have a last day too.
- **When:** a count over time that the person can look at and delete.
- **How:** `append` and `fold` in `clients/app/src/ask_usage.rs`: one lock is held for each line and each fold, today and yesterday stay whole, and a line that does not read is counted and left out.
- **Used by:** `usage/ask.jsonl` and `usage/ask-days.jsonl` (Settings, Cost).
- **Limit:** a folded day has no list of its events.

## A folder is of sessions or of one page

- **What:** a folder an extension fills holds its page alone. One function puts any layout right, and two lists say which folders to use.
- **When:** anything that lists, picks or fills folders, or moves a tab.
- **How:** `keepPlaces` in `clients/desktop/ui/arrange.ts` runs on every change of the tabs; a list a session can go to is `sessionFolders()`, what is drawn is `drawnFolders()`, and `folders()` is the file's. In the host, `place_of` in `clients/app/src/sessions.rs`.
- **Used by:** the sidebar, the top bar, New session, Move to folder, `orrery.session.create`, `desk.folders()`.
- **Limit:** while a repository's list of folders is shown there are no such folders.

## The person's words are typed in the app

- **What:** words that count as the person's are taken by the app's own box. A view asks for it and learns only that it closed.
- **When:** a view wants the person to write something that is kept, or sent to an agent, in their name.
- **How:** `app.threads.write` in `@getorrery/app`; `view` in `clients/app/src/threads.rs` checks that the view has the keys (`view_focus`, from the window's own events), then asks the shell (`view.ask`). The writer is set by the host from the caller.
- **Used by:** threads. An agent's words come by its own actions (`clients/app/src/threads/agents.rs`), under its session's name, and never count as the person's.
- **Limit:** a view cannot fill in the words. On Linux the window does not say which view was pressed.

## A name is shown only under a proof

- **What:** what is kept or shown under a session's name comes from a caller that was shown to be that session. The node signs the id it gave a terminal; the window's own seal, which comes back with the call, says that the node checked it.
- **When:** an action writes in a session's name, or gives one session what no other may read. Opening or showing something needs none: there the id is a choice of target.
- **How:** `Proofs` in `orrery-transport/src/actions.rs`, `ORRERY_SESSION_PROOF` in the terminal; `caller_of` in `clients/app/src/host.rs` sets `proved`; `proved` in `clients/app/src/threads/agents.rs` refuses with what to do. No field of the input names a writer.
- **Used by:** `orrery.thread.list`, `add` and `reply`.
- **Limit:** not for another computer. A program with the person's rights can still read a terminal's environment.

## A place is found by its text, and never guessed

- **What:** a place in a file keeps its lines and a few around them. It is looked for by them, and is either found once or said not found.
- **When:** something points at a line and outlives the next edit.
- **How:** `placeIn` and `findPlace` in `clients/app/ui/sdk/places.ts`. The host only asks whether the lines still stand (`Files::stands`), and writes "Was line 40" when not.
- **Used by:** marks, the list of comments, the message to an agent.
- **Limit:** the same lines twice in a file are not found.

## A kept file that does not read is never written over

- **What:** a file of the app's that cannot be read is no empty one. A read that fails for now is tried again, a damaged file is kept beside or left in place, and the person is told its path.
- **When:** any file the app reads, changes and writes back.
- **How:** `read` and `change` in `clients/app/src/stored.rs` (damaged: set aside as `.damaged`), `Store::change` in `clients/app/src/threads.rs` (damaged or newer: writes refused). Both read again under a lock, then write whole.
- **Used by:** what an extension stores, the threads of a session.
- **Limit:** until it reads, nothing new is kept there.

## A name that dies with its process never comes back

- **What:** the id of something held in memory has a part made at each start, so one kept from before names nothing. Across versions, a second fact is compared with it: when it started. Not known is no.
- **When:** a client keeps an id over a cut link, or a process counts its things from 1.
- **How:** the `tag` of `Registry` in `orrery-node/src/terminal/registry.rs`; `sameTerminal` in `clients/app/ui/machine.ts`; `forget_streams` in `clients/app/src/host.rs` drops what a new link does not know.
- **Used by:** the terminals of a node, their streams, the tabs of another machine.
- **Limit:** ids of an older node repeat; there `started` decides, to the millisecond.

## A write knows what it replaces, and keeps it

- **What:** before the app writes over, discards or deletes something of the person's or an agent's, it reads what is there now. The same as
  when it was last read: go on. Something else: ask. What is then replaced goes somewhere it can come back from first (Files' local history,
  the system's trash); if that fails, nothing is written or the question says it is for good.
- **When:** any write, discard or delete in a view. A watch is a hint, never the check: it can be late, and hidden tabs have none.
- **Where:** `write` and `checkDisk` in the Files view (Save, Save all, autosave, Keep mine, Restore, `files.save`); Delete in Files; Delete and
  Discard in Changes. Every way out of the app asks from one list, `unsavedNow()` in the desktop's `tabs.ts`.
  Delete session's worktree: `lookAt` in the desktop's `lifecycle.ts`, before the question and again after the stop; a difference asks again. The host
  checks once more what git would lose without a word (`inside` in `fsops.rs`).

## What holds a place is made once

- **What:** a diff, an editor or a list that keeps a scroll, a selection or a fold is made once for what it shows, and new content goes into it. The
  change being read keeps its height.
- **When:** any view that reads again while an agent writes. Another file is another place: it opens at its top.
- **Where:** `DiffStay` in the kit (`app/ui/sdk/ui.tsx`), used by Changes, Review and Files. It is also what makes a short diff fill its box.

## Too heavy is measured by the work, not the size

- **What:** a limit is on what costs time (changed lines x lines of the file, the longest line), measured, and past it the view draws less, says so
  and still shows the content. It never refuses a file for its size alone.
- **When:** a view draws, compares or colours text it did not write.
- **Where:** Changes (whole, git's patch, or the size with Open in Files); `hasLongLine` in Files; a file too large for one message is read in parts
  (`readTextPart`).

## A call that waits for a person has no time limit

- **What:** a call is given up after 30 s, except one whose answer the person writes or presses.
- **When:** any host call that opens a box or a question.
- **How:** `app(op, args, true)` in `app/ui/sdk/app.ts`.
- **Used by:** the comment box, closing a pane or an item that asks first.
- **Limit:** nothing ends the wait but the person, or the view going away.

## A debug program reads its screens from the checkout

- **What:** `bundles::screens` and `bundles::checkout`. A debug build embeds no screen and compiles the checkout's once per program, so a saved screen
  builds no Rust. A release embeds them; `ORRERY_EMBED_SCREENS=1` does that in a debug build.
- **When:** the app or a test needs a file of the checkout: `checkout(env!("CARGO_MANIFEST_DIR"))`, in the desktop's tests `common::here()`. Never the path
  baked in at build time: worktrees share one target folder, and it can name another one.
- **Limit:** a debug program outside its checkout does not open, and says so before it writes anything.

## A desktop test file is a module of one program

- **What:** `clients/desktop/tests/it.rs` lists the files; one program links once. A test fails when a file is in no program.
- **When:** any new test file there. Its own `[[test]]` only when it needs a process to itself, with the reason in `Cargo.toml`.
- **Limit:** a changed test file builds all of them again (about 20 s).
