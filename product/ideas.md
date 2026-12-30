# Validated ideas

Written by the loops. Do not edit.

| Added | Priority | Product | Kind | Idea | Why it is worth it | Status | Run |
|---|---|---|---|---|---|---|---|
| 2026-12-26 | 2 | desktop | enhancement | New session: keyboard picking, and a way out without an agent | With no agent found, New session is a dead end, and you cannot pick a card without a mouse. It gets install links, a new check, and keys. | new |  |
| 2026-12-26 | 2 | desktop | bug | Welcome: Start an agent opens New session | On Welcome, Start an agent only closes the screen, just as Skip does. With this, it opens New session. | new |  |
| 2026-12-26 | 3 | desktop | bug | New session: Create waits for the default agent | Helps people who set a default agent for new sessions. The default is applied only once the check for installed agents ends, but Create and Enter work before that, so a quick Enter saves and starts a shell in place of the agent. A failed check does the same. Change: while the default is still being checked and no card was picked, Create is off and the footer says which agent is being checked; if the check fails, ask for a card. Places: create, the default Run effect and the footer in harness/clients/desktop/ui/screens/new-agent.tsx, tests/new_agent.rs. The older start in harness/clients/app/ui/panels.tsx already waits. | merged |  |
| 2026-12-26 | 3 | desktop | bug | New session: a refused Create keeps your text | In New session, a wrong folder, a hidden prompt or a refused save can cost your text or block Create. With this, you can fix it and try again. | new |  |
| 2026-12-26 | 3 | desktop | improvement | New session: choose what to run with the keyboard | Helps keyboard and screen reader users. The Run cards, the main choice of the dialog, cannot take focus, have no focus ring, show the pick only by a border colour and do not say it in their label. Enter always creates. So without a mouse the only route to an agent is a default set in Settings. The other controls of the kit (Chip, Toggle, Pick, OnOff) can all be reached. Change: cards that can be picked take focus with the shared focus ring, Enter or Space on one picks it, the picked card has a check mark and says selected; the cards stay three a row and 32 high, as decided. Places: Tile and its Enter binding in harness/clients/desktop/ui/screens/new-agent.tsx, tests/new_agent.rs, the design board, the keys in docs-site/use/desktop.md. The session switcher and the terminal rows also refuse focus but the switcher has its own arrow keys, so it is fine as it is. | merged |  |
| 2026-12-26 | 3 | desktop | improvement | The dialog is called New session everywhere | Some messages and docs tell you to open New agent, but no dialog has that name. Every text you read will say New session. | new |  |
| 2026-12-26 | 2 | desktop | bug | New session: your first prompt reaches Orrery's agent | New session takes a First prompt for Orrery's own agent, then would drop it without a message. With this, the agent gets it. | new |  |
| 2026-12-26 | 1 | desktop, harness | bug | Orrery's own agent uses the directory picked in New session | Helps everyone who starts Orrery's own agent from New session on this computer. The dialog says it runs in the directory or the new worktree picked, but that choice does not reach the agent, and the file picker of its input lists the picked directory all the same. Other agents run in a terminal and do get it. Seen in the code, not yet tried in a window. Change: the new session opens in the directory picked, and a directory that is refused is said in the tab with the fix. Places: harness/clients/app/ui/panels.tsx, harness/clients/desktop/ui/main.tsx, harness/clients/app/ui/catalog/index.tsx, harness/clients/app/src/session.rs, NewSession in harness/core/crates/orrery-transport/src/node.rs, harness/core/crates/orrery-node/src/cmd/repo.rs, tests on both sides, docs-site/use/desktop.md. | built | run3: Orrery's own agent works in the folder you pick |
| 2026-12-26 | 2 | harness | enhancement | Setup: change the address when the server does not answer | When your own model server does not answer, setup asks for the key again. It will name the address and let you try again or change it. | new |  |
| 2026-12-26 | 2 | harness | bug | Your first prompt waits until a model is chosen | With no model set, a prompt you send is dropped or refused, and you type it again. With this, it waits and is sent after the setup. | new |  |
| 2026-12-26 | 3 | harness | improvement | Missing provider errors name the command that fixes them | When a provider is missing, the error points to the wrong file or does not help. It will name the command that installs and sets it up. | new |  |
| 2026-12-26 | 3 | harness, site | improvement | The trust question is asked once, on the real screen | On first run, the trust question comes as a plain numbered menu, and can come back. It will be asked once, on the trust screen, after the install. | new |  |
| 2026-12-26 | 3 | harness | improvement | First setup lists providers by name, with a description | Your first choice in the terminal is a list of bare ids, hardest first. It will show names and descriptions, with providers that need a typed address last. | new |  |
| 2026-12-26 | 3 | harness | bug | The welcome stops saying No provider yet | After you choose a model, the terminal welcome still says No provider yet. With this, it updates at once. | new |  |
| 2026-12-26 | 3 | harness | bug | Reload picks up your extension code changes | You edit the code of an extension, reload, and are told there is nothing to reload. With this, reload restarts what changed. | new |  |
| 2026-12-26 | 3 | harness | enhancement | ext test can call one of your tools | ext test only starts your extension, so ok does not mean a tool works. It will say so, and can call one tool without a provider or paid model. | new |  |
| 2026-12-26 | 3 | harness | bug | An extension that did not start says why | When an extension fails to start, you are not told the reason. With this, you see it and how to test the extension. | new |  |
| 2026-12-26 | 3 | harness | enhancement | ext pack prints the list entry and a working link | Publishing ends with a page you do not have, and you write the list entry by hand. ext pack will print it, with a link to the published page. | new |  |
| 2026-12-26 | 3 | harness, site | bug | Packing, checking and installing extensions agree | Pack, check, install and the release template expect different things, so sharing an extension can fail. With this, they agree. | new |  |
| 2026-12-26 | 3 | harness, site | bug | A new extension packs and releases as it is | The extension that ext new writes is not ready to share. With this, it packs and releases as written, and ext dev is what you are taught. | new |  |
| 2026-12-26 | 4 | harness | improvement | Help says what Orrery is and how to make extensions | The help of orrery opens with words for maintainers and never says how to create an extension. It will say what Orrery is, and what you can do. | new |  |
| 2026-12-26 | 4 | harness, site | improvement | Teach ext dev as the way to work on an extension folder | Helps new authors, who meet two commands for the same thing: install --link in the tool scaffold and the docs, ext dev in the view scaffold. The scaffolds also write an older spelling of the manifest, while the tutorial starts from a hand-written one. Change: teach ext dev everywhere, keep install --link for the workspace and for scripts, write the current manifest spelling in the scaffolds, and build the tutorial on the scaffold. Places: orrery-cli-core/src/cmd/ext/new.rs and new/view.rs, docs-site first-extension.md, install.md, manifest.md and cli.md, and the first extension clip. | merged |  |
| 2026-12-26 | 2 | harness | enhancement | Allow this exact command for the session, and say when every command is allowed | Anyone in a long session. Today it is yes each time, or a, which allows every command for the session. A rule does not help: naming a command in allow denies the unnamed ones, and ask is walked before allow, so git freely and ask for the rest cannot be written, though permissions.md advises it. With it: the consent bar also offers always allow git status here; it writes one visible rule and other commands still ask. Evidence: Claude Code saves the shown prefix per repository. Why us: Orrery already splits chained commands and explains rules. Smallest: one key for this session, then saving. Check: git status runs, npm test asks, git status followed by rm asks. Left open in decisions 0132 and 0041; needs a decision. Places: orrery-policy engine.rs near 274 and 399, orrery-config merge.rs, the consent element in every client, boards, permissions.md. Against: it touches the boundary, so an ask written by a person or a managed layer must still win. | built | run13: Trusting one command leaves the others as they were |
| 2026-12-26 | 1 | harness | bug | A permission prompt or a question rings, and Desktop shows it as needing you | Someone who switches window while the agent works. Today the bell and the notification come only when a turn ends, so a prompt is silent; after 60 seconds it is denied and the model is told the person is away. They come back to unfinished work. With it: the terminal rings and says needs approval with the command, and the prompt waits while someone who can answer is attached. Smallest: notify on a prompt or a question, which can ship alone, then a longer or configurable wait; run -p still refuses at once. Places: ratatui app.rs near 1730, orrery-policy engine.rs near 186 and 778, cmd/acp.rs near 1338, permissions.md, a config key. Against: the 60 seconds is deliberate in plan 37, so keep a long limit. | built | run18: It calls you when it needs you, and only then |
| 2026-12-26 | 2 | desktop | bug | Continue reopens each session's own conversation | Two sessions of one CLI in one folder can continue the same conversation, and messages can go missing. With this, each returns to its own. | new |  |
| 2026-12-26 | 2 | desktop | bug | Review comments stay with their session after restart | After a restart, your queued review comments can land on another session. With this, they follow their own session. | new |  |
| 2026-12-26 | 3 | desktop | enhancement | New worktrees get the files listed in .worktreeinclude | A new worktree lacks your local settings files, so the app or its tests fail until you copy them. Orrery will copy the ignored files you list. | new |  |
| 2026-12-26 | 2 | harness | bug | Large MCP servers show all their tools | From a large MCP server only the first page of tools is read, with no message. With this, every page is read. | new |  |
| 2026-12-26 | 2 | harness | bug | The model sees images that MCP tools return | A screenshot from an MCP tool would reach the model as text: it cannot see it and you pay the tokens. With this, it sees the image. | new |  |
| 2026-12-26 | 3 | harness | bug | A newer MCP server connects, or says why not | A server that speaks only the newest MCP version does not work with Orrery, and the error can hide why. You get the reason, then the connection. | later |  |
| 2026-12-26 | 3 | sdk, harness | bug | An extension that declares an MCP server brings it | An extension can declare an MCP server, but installing it does not add the server. With this, the install brings it. | new |  |
| 2026-12-26 | 3 | site, harness | bug | Links from the site and errors work | Some links land in the wrong place or on a missing page. With this, they reach the section they name. | new |  |
| 2026-12-26 | 2 | site | bug | The harness page only calls built in what is | The harness page says some extensions ship with orrery when a fresh install does not have them. With this, it shows what is true. | new |  |
| 2026-12-26 | 3 | site | improvement | Docs search shows the section and line that answer | Docs search only hides sidebar links, so an error you paste may lead nowhere useful. It will show the page, section and matching line, best first. | new |  |
| 2026-12-26 | 3 | site | enhancement | Your agent can read the docs, page by page | You tell your agent to read the docs, but it finds one link and web pages only. It will get a list of every page, each also as plain Markdown. | new |  |
| 2026-12-26 | 2 | desktop, relay | bug | A network blip keeps your relayed machines | If reading the list of your relayed machines fails once, they are all removed. With this, the last list is kept. | new |  |
| 2026-12-26 | 2 | desktop, relay | bug | A lost machine is noticed and comes back | After sleep or a network change, a dead machine can still read connected, or never come back. With this, it reconnects by itself. | new |  |
| 2026-12-26 | 1 | harness | bug | A forked agent reads its history in the right order | Someone whose agent starts another one with the whole conversation (context fork). Today the new branch numbers its turns from 1 again, and the view sorts the turns of parent and child together by that number, so they interleave and the model reads a scrambled conversation, with no error. With it: the turns of the parent come first, then those of the child. Evidence, by reading: orrery-ext-session-sqlite lib.rs near 280 registers the child at 1; read.rs near 532 returns the rows in the right order; orrery-session algebra.rs near 180 sorts them by number; the fork is started in orrery-agents lib.rs near 1365. The tests compare two uses of the same sort, so they miss it. Smallest: a test with three parent turns and two child turns, seen failing first, then keep the order of the ancestry. Check also compaction: the watermark is compared with the same numbers and is looked up on the child only, so a fork of a compacted conversation gets the whole history back. | built | run16: A helper keeps its history, its report arrives and it can go on |
| 2026-12-26 | 2 | desktop, harness | bug | A session stops saying working after Esc or an error, and Orrery's own agent shows its state | Someone with several sessions who looks at the dots to know which agent works, is done or needs them. Today only the Claude Code launcher reports through hooks; the launchers of Codex, Copilot, Cursor, pi, Gemini and Orrery set no state and depend on a terminal signal, and our own agent never sends the one for working. The state can also stay stuck on working: it has no time limit, and the Claude launcher listens to Stop but not to an interrupt or a failure. With it: each agent shows working, needs you and done, also after Esc or an error. Evidence, by reading: orrery-node terminal/signals.rs near 57 and 92, ratatui host.rs near 516, the orrery.toml of each launcher, launchers.md near 95. First find out what each CLI really sends. Smallest: our own agent and the stuck state of Claude Code. Staying awake and phone alerts depend on it. Against: some CLIs may offer no signal. | built | run18: It calls you when it needs you, and only then |
| 2026-12-26 | 2 | site, harness | bug | permissions.md says what happens to a chained command | Someone who writes a narrow allow rule. The page says in three places that a chained line it does not cover is asked, but naming one command drops the built-in ask, so the line is denied, as the same page says further down. With it: the three places say denied, and the last limit warns that allow rules deny what they do not name. Places: docs-site/use/permissions.md near 39, 161, 162 and 165; check each with orrery permissions explain. | built | run13: Trusting one command leaves the others as they were |
| 2026-12-26 | 3 | harness | bug | A cancelled MCP call stops on the server | You press Esc on a slow MCP call, and the server is not told in a way it understands. With this, it is told to stop. | new |  |
| 2026-12-26 | 2 | desktop | bug | Pull requests view: review in a new worktree works | Opening a pull request in a new worktree may fail after the worktree is made. With this, the branch would be checked out there. | new |  |
| 2026-12-26 | 2 | harness, site | bug | Profile and agent limits are applied, or refused | A profile that names its extensions, as the docs show, still loads them all. With this, the limit works or the docs stop promising it. | new |  |
| 2026-12-26 | 3 | site, harness | improvement | Docs: a recipe to run until the tests pass | Someone who wants the agent to go on until a command passes, alone or in CI. It can probably be done today with a small loop around orrery --continue run -p, and no page shows it. With it: a recipe in docs-site/automate/run.md, for a Unix shell and PowerShell, with a cap on tries, a budget per try, the allow rules a run with nobody needs, and a look at the changed tests at the end. Run it once for real with the fixture provider. The same page promises an exit code for a grader or gate that said no, which nothing sends: correct that line, near 55. | built | run12: Leave an agent until a command passes |
| 2026-12-26 | 3 | desktop, sdk, harness | feature | Together: one running app of what all your agents are building, where pointing at a part reaches the agent that made it | Problem: Someone has Claude Code, Codex and Orrery's agent on one shop, each in its own folder. To see the work they run three servers and look at three shops, none of which will ship. When something looks wrong, they hunt for the right terminal. Whether the pieces fit shows only at the merge. With it: They open Together, tick the sessions, and type pnpm dev and the page once. One shop runs with all three pieces, uncommitted work included. Each session has a switch: Discounts off, and the page changes while the server stays up. When an agent ends a turn, its work joins. If two changed the same lines, both rows say so, and the later one waits outside. They press Point and pick a part. The outline says Discounts, Codex. They type "too wide on a phone" and press Send. Codex fixes it in its own folder, and the page reloads. A part no session touched says so and asks who should take it. Smallest version: the running copy, switches, joining and clashes, for one git repository on this computer. Only Together's copy is written: no agent's folder, no branch, not main; the shared .git gains objects and a worktree entry, which the Worktrees list must know. In the first version the person opens New session in the copy and types the command there, so the copy is a workspace (0177) and no new kind of question is needed. Pointing comes next. The way there: 1. A job on the node builds the copy, answers at once and reports progress: a snapshot of each folder, combined with git merge-tree, one commit per session. Reuse snapshot of the handoff (harness/core/crates/orrery-node/src/cmd/handoff.rs 355 to 457): it has an index of its own and leaves out untracked secrets; it sits behind the cloud feature, so move it out. Promises needs the same copy, write it once. 2. An extension: switches and clashes, and a call that can name this computer. 3. Views hear that an agent finished, so work joins by itself; Join now stays, since not every agent reports its end. 4. Point and its note come from Punch list. Together adds the name: the page gives file and line, git blame in the copy gives the session. 5. Check: when tests fail, run them without each session in turn. When leaving out either of two sessions passes, say that these two do not work together. Evidence: Test "on the merged code, not on each branch": https://stackness.dev/blog/running-coding-agents-in-parallel-git-worktrees-and-the-merge-check (2026-10-24). Closest for one app: GitButler, all agents in one folder: https://docs.gitbutler.com/ai-agents/parallel-agents (undated), and it can take one branch out of the folder and back: https://docs.gitbutler.com/commands/but-unapply (undated); ours keeps each agent of any maker in its own folder. Closest for pointing: a plugin where one choice of session holds for a whole address: https://github.com/rahulshah5/claude-ui-feedback-plugin (undated). A page can tell its file and line, also with React 19: https://github.com/KernelMcgregor/openfleet/pull/261 (2026-12-19). Against: pieces that pass alone and fail together were rare in merged Django pull requests, 1 of 834 runs, while made-up tasks failed in 97 percent: https://arxiv.org/abs/2609.25396 (2026-09-21). Why us: agents of any maker, their folders and the page share one window, and the app knows when each one stops. Needs first: Fmy4x8qwsbj and Fmy5pmzeqax, the copy needs the local settings files and an install. Fmy5ouj4pix for step 3, a view hears that an agent finished. Point of Punch list, Fmy5mr7wvdb, for step 4; if Together gets there first, build that step once, as Punch list describes it. Fmy5nj9l4n8 only for Check, it lengthens exec and no other call. No item: a view that hears how a command ended (harness/clients/app/ui/sdk/app.ts near 87), and a view call that names a machine (harness/clients/app/src/host.rs near 1161). A yes to the exact text of a command, for later, is the one approval described in Promises and Fmy5pmzeqax: build it once. Its board in design/. Shares the reading of merge-tree with Fmy5pry3jl1 and Fmy5pmzgqrr. How a part is traced: the app asks the page for file and line, from a mark on the element or the data of React and the source map; git blame --first-parent in the copy gives the commit, so the session. The name comes from git, never from the page. Line unchanged since the base: No session changed this. Several sessions: all are named, one press changes it. No file and line (pages made by a server, a canvas, a frame, a finished build): Cannot tell from the page, and the person picks, or presses Find out, which loads the page without each session in turn. A style in another file can point at the wrong session, so the box shows the file and the name before Send. Decisions: a proposed one extends 0145 part 3, 0151, 0184 and 0192. It builds on 0153, 0197, 0168, 0177 and 0186. Invariants: none breaks. Notes are typed in the pane, not in the page (12). An agent gets another's change, or a note, only when the person presses Send (13). Traps: work joins at the end of each turn and the server runs it as the person, outside the agent's own sandbox, while the text pnpm dev stays the same: ask again when scripts, the lockfile or the server's config change. The page is code the agents wrote, so what it says is data: resolve its path inside the copy, pass it after two dashes, send only the checked file, line and the person's words. A session that merged a newer main gets the lines of main blamed on it, so merge the newest base first as its own commit. The server may change tracked files in the copy; an update overwrites them there only. A view can run git in the folder of a session, but cannot set an index of its own, and the copy is no workspace yet (harness/core/crates/orrery-policy/src/view.rs near 795). New node calls join the list at host.rs near 1132, and older nodes lack them (0180). Pointing crosses two extensions, so Browser needs a declared run grant (0168) to ask Together for the name. One database serves all pieces, so two migrations can still collide. Check runs a failing set twice first. Two sessions in one folder are one row. Not run: the blame step on a combined copy, prove it first with a small repository; the speed on a large one; submodules and large files. Left out: one shared copy for a whole team, it needs a computer that is always on and a sign-in, and Cloud comes later. | skipped |  |
| 2026-12-26 | 3 | harness, desktop, relay | feature | Your agent runs a command on your other computer | Your agent says "done", but it only tried on this computer. It can now run the same command on your other one, and look at the app's window there. | new, big |  |
| 2026-12-26 | 4 | site | improvement | The home page starts from how you work today | You already run agents, and the home page reads like every other feature list. You pick how you work and see what would change. | later |  |
| 2026-12-26 | 1 | harness | bug | A command with long output keeps its exit code and the end of its output | Someone whose agent runs a test suite with a lot of output. When the output passes the limit, builtin.bash returns that it was cut before it looks at the exit code (orrery-ext-tools-builtin/src/bash.rs near 97), so a failed run looks only cut and the agent can take it for a success. Seen in the code, not run. With it: the result carries the exit code and the cut output, and the model reads both. Test: a command that prints past the limit and exits 1. Check the other places that return early, and tools of other extensions that start a process. | built | run20: Long output keeps its exit code and its end, and the agent can read what was kept |
| 2026-12-26 | 3 | harness | bug | orrery eval does not really compare your profiles | orrery eval run with two profiles runs the same test double for both, so their agreement means nothing. With this, you are told. | new |  |
| 2026-12-26 | 2 | site | bug | The home page only promises what the app does | The home page promises things Orrery Desktop does not do. With this, it says what is true. | new |  |
| 2026-12-26 | 3 | harness | bug | Errors name a command that exists | Some config errors tell you to run orrery config doctor, and no such command was found. With this, they name one that works. | new |  |
| 2026-12-26 | 3 | harness | bug | The audit shows every change a rule makes | A default rule of an extension can change the input of a call without any record. With this, the audit shows it. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Send a failed pull request check to its agent | When a check fails on a pull request, you carry the log to the agent by hand. The session will show failing checks and send the log for you. | new |  |
| 2026-12-27 | 2 | harness | improvement | Allowed commands stay allowed when you chain them | You allowed cargo test and git, yet a chained line with them can be refused. Each part will be checked on its own, and the strictest answer wins. | new |  |
| 2026-12-27 | 3 | harness | enhancement | Copy one code block of an answer, clean | Selecting a command from an answer takes the code border with it. You will type /copy and take just the block you want. | new |  |
| 2026-12-27 | 3 | sdk, desktop | enhancement | The agent sees the view it is building | An agent writing a view cannot learn what it drew or why it failed. It will be able to ask, then fix and look again. | new |  |
| 2026-12-27 | 3 | sdk | enhancement | A new view opens in your editor without errors | A new view shows red lines in your editor and has no test. It will install cleanly, know the tags, and pass a sample test. | new |  |
| 2026-12-27 | 3 | desktop, relay | enhancement | Paste or drop a file to a remote agent | With an agent on another machine, pasting or dropping a file is refused. The file will be sent over, saved there, and its path typed. | new |  |
| 2026-12-27 | 3 | site | bug | The extensions page says which work with your agent | The extensions page does not say that many entries act only on Orrery's own agent. With this, it groups them. | new |  |
| 2026-12-27 | 2 | harness | bug | A plan limit does not invent a retry time | At the limit of a Claude plan you can read try again in 2s, which is not when the limit ends. With this, no time is invented. | new |  |
| 2026-12-27 | 4 | site | bug | The docs of the desktop app and views say what is true | Someone who follows the pages. desktop.md near 1563 says there is no folder picker, lines 430 describe it; desktop-extensions.md near 519 says no key opens the outline, one does; near 95 a sentence lost its start; near 461 a line is twice; views.md near 1236 says a hidden Rust view gets ticks, 1034 and 1201 say no; views.md near 1276 says calling another extension is not built, 445 shows it. | merged |  |
| 2026-12-27 | 1 | harness | bug | A rule for a command also allows it with nothing after it | Someone who writes allow = ["spawn(cargo test *)"], as the docs advise, and whose agent runs cargo test. It is refused and not asked, because the star needs a space and something before it (orrery-policy/src/match.rs near 253), and the refusal of a bare command suggests a rule that does not match it either (engine.rs near 1084). Claude Code lets a star at the end match the bare command: https://code.claude.com/docs/en/permissions . Works when cargo test, cargo test -p x are allowed, cargo tester is not, and every suggested rule allows the line it was suggested for. | built | run13: Trusting one command leaves the others as they were |
| 2026-12-27 | 3 | desktop | enhancement | Changes shows the repositories inside a folder | Start an agent in a folder that holds several repositories, and you lose Files, Changes and Review. Changes will list each repository, read only. | new |  |
| 2026-12-27 | 4 | desktop | enhancement | A stopped session says what it was about | After a restart, eight stopped sessions show only a path and two buttons. Each now shows its last title and when it last spoke. | later |  |
| 2026-12-27 | 3 | site, desktop | bug | The docs say which folders the views of a repository load from | Someone who commits a view with a repository, as docs-site/extend/overview.md near 72 describes, and whose colleague trusts the folder. In the desktop app it loads only for the folder the app started in, whatever session is open. desktop.md near 1482 and the line after Trust (clients/desktop/ui/notices.ts near 59) also say it will load. Say it on both pages and in that line, with the way round: orrery ext dev on the committed folder. | merged |  |
| 2026-12-27 | 1 | harness | improvement | The agent can read any part of a file | Someone on a local model with a 32k window asks about a 20 KB source file, or a long test log. Today read takes a path and a number of bytes from the start (orrery-ext-tools-builtin/src/lib.rs near 122). A long result is cut to 10 percent of the window, 70 percent of it from the start and 20 from the end, and the message says read parts of it with your tools (orrery-kernel/src/output.rs near 77), which read cannot do; reading the kept copy is cut the same way. The way round is a shell command, asked about each time and refused under run -p. With it: a start line and a number of lines, the lines numbered, and the cut names the next call. Compare: https://opencode.ai/docs/tools/ pages with offset and limit; Pi does too. Weighed: a larger cap, which fills small windows; an outline first, a parser per language; a helper agent, costly and inexact. Works when a model with a 32k window quotes a line from the middle of a 60 KB file under run -p with no shell. Also: the broker ignores the offset of a read (orrery-harness/src/broker.rs near 803), so an extension silently gets the start. Decision 0119. Against: a small model may page through whole files, and limit means bytes today. | built | run17: The agent reads and searches exactly what it asked for |
| 2026-12-27 | 1 | harness | bug | Edits work on files with Windows line endings | An edit of several lines can fail on a file with Windows line endings. With this, it lands and keeps those endings. | new |  |
| 2026-12-27 | 2 | harness | improvement | The conversation is on screen when you come back | Resume a session and earlier turns are not drawn, so you cannot see what was decided. The last turns will be there, above your input. | new |  |
| 2026-12-27 | 2 | sdk, harness | bug | Guards with a short tool name work or warn | A guard written for bash never matches, and every call passes silently. With this, it matches, or you are warned. | new |  |
| 2026-12-27 | 3 | site, relay | bug | The docs say what is not open yet | Someone with a laptop and a desktop opens Machines in the docs. ssh and the relay are offered as equal choices (docs-site/use/desktop.md near 1033) with no word on where a relay comes from; cloud.md near 9 and phone.md near 9 speak in the present, while the home page says Coming soon (landing/index.html near 562); running your own also needs a control plane that no page explains. With it: one line on those pages, not open yet, use ssh for your own second computer. The owner must first say who can use the hosted relay. | merged |  |
| 2026-12-27 | 2 | desktop | improvement | Stopping a session stops what it started | Stop ends only the session's own process, so a server it started could keep your port. Stop will end everything it started, and name what survives. | new |  |
| 2026-12-27 | 4 | harness | bug | Pasting too much text gives advice that works | After a paste over 1 MB, the terminal tells you to @mention a file, but it has no @. With this, the advice works. | new |  |
| 2026-12-27 | 3 | site | bug | The docs match what the code does | Several pages about permissions, launchers, views and settings are wrong or incomplete. With this, they match. | new |  |
| 2026-12-27 | 1 | harness | bug | Searching one file finds what is in it, and reading from an offset gets that part | An agent told that the whole output is in a file runs grep on that file and reads no match, though the text is there: the walk only lists folders and skips what it cannot list (orrery-harness/src/broker.rs near 617, orrery-ext-tools-builtin/src/search.rs near 149). It answers the same for a folder that does not exist. With it: a file is searched as one file, and a path that is not there is an error that says so. Works when grep on a kept output finds a line of its middle, and a wrong path never reads as no match. | built | run17: The agent reads and searches exactly what it asked for |
| 2026-12-27 | 2 | sdk, harness | bug | An extension that reads from an offset gets that part | An author who reads a large file in pages, as docs-site/extend/first-extension.md near 161 describes. The broker never uses the offset (orrery-harness/src/broker.rs near 803), so each page is the start again, with no error. Works when a file read in two pages equals the file. Needed by Fmy5ki9k7vj for files over 1 MiB. | merged |  |
| 2026-12-27 | 2 | desktop, harness | enhancement | The app understands the status agents already send | Problem: with agents of several makers open, a person cannot trust the dots, so they open each session to look. Today only the launcher of Claude Code reports through hooks; the others fall back to the bell and OSC 9, and osc_state drops everything else (orrery-node/src/terminal/signals.rs near 200). OSC 7501, a small protocol for the status of a program, says idle, working, blocked with its reason, done or error: https://www.superlogical.com/rex/docs/build/program-status . another product lists the agents it saw send it, Claude Code, Codex, Copilot, pi and OpenCode, not Gemini or Cursor: https://github.com/stablyai/orca/blob/main/src/main/agent-hooks/README.md ; Claude Code names it in https://code.claude.com/docs/en/terminal-config.md . Rivals that read it: another product, cmux, iTerm2, Rex. Weighed: hooks for each agent; titles or the screen; asking each agent again and again. Smallest: read the main record, answer the probe once, blocked is needs you, error is needs you with failed, idle never announces a success; once a terminal sent it, ignore its OSC 9 and bell; the permission hook of Claude stays. Traps: nothing found on it through the Windows console, test first; a dev server can keep Claude on working; we cut a message at 1024 bytes and a report may be 4096; any printed text can fake a state, so it never enables Allow. Completes Fmy4xf2sfaw; Fmy4x8sgfuj and Fmy4x8slrl6 wait on it. Amends decision 0151. | built | run18: It calls you when it needs you, and only then |
| 2026-12-27 | 3 | desktop | improvement | Done says what the agent answered | Every done message looks the same, so you must open each session. It will show what Claude Code answered or asked. | new |  |
| 2026-12-27 | 2 | harness | enhancement | A background command calls the agent back when done | A long command ends after the agent's turn, nobody tells the agent, and work stops. Its result will start a new turn. | new |  |
| 2026-12-27 | 1 | harness | bug | Writing no longer destroys unreadable characters | An agent can rewrite a Windows-1252 or UTF-16 file and lose every accented letter. With this, such a write is refused. | new |  |
| 2026-12-27 | 2 | harness | improvement | A tool says which arguments it ignored | Someone whose agent reports that a function does not exist when it does. Today the built-in tools accept arguments they do not know and say nothing (orrery-ext-tools-builtin/src/lib.rs near 127), so grep with glob searches everything and read with offset returns the start; and grep answers no match without naming ignored paths, files that are not text and folders it could not list (search.rs near 162, orrery-harness/src/broker.rs near 618 and 643). With it: no match for X, not searched: 212 ignored paths, 1 file that is not text; and glob is not an argument of grep, it takes pattern, path, max_matches. Evidence: https://github.com/anthropics/claude-code/issues/84161 , https://forum.cursor.com/t/agent-grep-tool-silently-returns-no-matches-inside-root-gitignored-nested-repos/179382 , https://github.com/anthropics/claude-code/issues/50184 , https://lucumr.pocoo.org/2026/7/4/better-models-worse-tools/ . Weighed: accept the names of other agents; strict decoding; better descriptions; refuse everything unknown. Chosen: a tool that only reads runs and says first what it ignored, a tool that writes or starts something refuses. Counts only, never names of refused paths. After Fmy5kmi4dke. Against: refusals cost turns, so measure on a local model. | built | run17: The agent reads and searches exactly what it asked for |
| 2026-12-27 | 1 | site | bug | Quickstart works with only the desktop app | Quickstart fails for a newcomer with only the desktop app, or using PowerShell. With this, copy and paste works. | new |  |
| 2026-12-27 | 4 | site | bug | The launchers page says what sets needs you | An author of a launcher. docs-site/extend/launchers.md near 234 says needs you shows when a program sets its title, and titles are ignored (orrery-node/src/terminal/signals.rs near 255); near 95 it does not say that any OSC 9 text counts as needs you, so a program that uses it for a finished turn looks as if it asks. | merged |  |
| 2026-12-27 | 3 | harness | improvement | An empty search says what it did not search | Your agent says a function does not exist, when it sits in an ignored folder. An empty search will say that ignored files were skipped. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | New session offers Grok Build, beside Cursor | Cursor's install page now leads to Grok Build, which New session has no launcher for. You will get one, and Cursor stays if you have it. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | A launcher for Antigravity CLI | Someone who used Gemini CLI with a personal account or a Google AI plan: that access moved to Antigravity CLI, command agy, on June 18, 2026, https://github.com/google-gemini/gemini-cli . Licences and paid keys stay with Gemini CLI, whose launcher comes with the Gemini provider and stays. Today agy runs only as Other command, with no icon, no Continue and no install link. A launcher is one file of data. Flags: --conversation ID, -c or --continue, --model, --effort, https://antigravity.google/docs/cli/reference . | merged |  |
| 2026-12-27 | 1 | desktop, harness | bug | Continue reopens your conversation with Orrery's agent | In the desktop app, Continue for Orrery's own agent always starts a new conversation. With this, you get yours back. | new |  |
| 2026-12-27 | 2 | harness | improvement | Trusting one command does not refuse all the others | Someone who adds allow = spawn(cargo test *), as the docs and our own refusal advise. Before, each command was asked about; after, every other command is refused and not asked, so trusting one command makes the agent less able. Cause: a layer that names an aspect replaces its default (orrery-config/src/merge.rs near 195, decision 0132), and ask is read before allow (orrery-policy/src/engine.rs near 399), so git freely, ask for the rest cannot be written. With it: a command no rule covers is asked, as for a person with no rules. Weighed: better splitting only (Fmy5jlt341a); a new key else = ask, which nobody finds; the default ask read last, after every allow. Smallest: spawn only, the layers of the person and of the project; a managed layer that names spawn stays closed; deny and a written ask still win; run -p still refuses. It makes the page true that Fmy4xmerwuh would rewrite, softens Fmy5jpt9nqw and Fmy5jlt341a, and opens Fmy4xmec54y. Amends 0132. Against: some rely on only what I name, which must stay possible. It moves a default of the boundary, so the user decides. | built | run13: Trusting one command leaves the others as they were |
| 2026-12-27 | 1 | harness | bug | Orrery knows the real window of a local model | With Ollama, LM Studio or vLLM, Orrery assumes far more room than the model may have. With this, it uses the real size. | new |  |
| 2026-12-27 | 3 | desktop, sdk | enhancement | Start your own version of an installed view | You dislike a small thing in a view, and an update would erase your edit. One command gives you your own copy to change. | later |  |
| 2026-12-27 | 3 | harness | bug | A tool call cut at the output limit says so | When a large write is cut off, the model is told its format is bad and may repeat it. With this, it learns why. | new |  |
| 2026-12-27 | 3 | desktop | improvement | Worktrees warns before deleting a folder in use | Delete in Worktrees does not say that an agent still works in that folder. The question will say so. | new |  |
| 2026-12-27 | 2 | harness | improvement | A run says what it was refused | A nightly job can look green though its main step was refused. The run will list every refused call, and can fail on any. | new |  |
| 2026-12-27 | 1 | harness | bug | orrery attach -p fails when the run fails | A script using attach -p would see success even when the run fails or the connection drops. With this, it sees failure. | new |  |
| 2026-12-27 | 2 | desktop | enhancement | Review shows the branch's work, committed or not | Once your agent commits, Review says there are no changes and you cannot comment. It will show everything since the branch left the default branch. | new |  |
| 2026-12-27 | 1 | desktop | bug | Delete session and worktree checks before stopping | Deleting a session with its worktree can stop the agent and then fail. With this, it checks first and stops nothing if it cannot work. | new |  |
| 2026-12-27 | 3 | harness | enhancement | Text piped into orrery run is read | Pipe a diff or log into orrery run -p and it is ignored without a word. It will join your message as an attachment. | new |  |
| 2026-12-27 | 2 | harness | bug | What you typed is never lost | Clearing or replacing a half written message can lose it for good. With this, the up arrow brings it back. | new |  |
| 2026-12-27 | 2 | sdk, site | bug | Extension doc examples work when copied | Some examples in the extension docs do not do what they say, sometimes silently. With this, they work when copied. | new |  |
| 2026-12-27 | 3 | site | bug | The extension page shows what is really asked | The site misstates what an extension asks for and how you accept it. With this, you can judge trust on true facts. | new |  |
| 2026-12-27 | 3 | harness | enhancement | Reply to the last answer in your editor, quoted | Answering several points of a long plan means scrolling and remembering. /reply will open the answer, quoted, in your editor. | new |  |
| 2026-12-27 | 2 | desktop, harness | bug | Add a machine finds Orrery after installing it | After a good install on your Linux box or Mac, the app can say Orrery is not there, again and again. With this, it finds it. | new |  |
| 2026-12-27 | 3 | harness | enhancement | Find in the conversation | In a long full-screen session you cannot search for an error or command seen earlier. You will press ctrl f and find it. | new |  |
| 2026-12-27 | 3 | harness | improvement | Orrery says when it skipped your CLAUDE.md | With AGENTS.md and CLAUDE.md in one folder, only AGENTS.md is read, and nothing says so. You and the model will be told. | new |  |
| 2026-12-27 | 4 | harness | bug | A node open to your network answers locally | A node opened to your network would refuse commands from its own machine. With this, they work. | new |  |
| 2026-12-27 | 2 | desktop, sdk | feature | Punch list: point at what is wrong, send it all at once, check it all at a glance | Problem: Someone tries the app an agent just built. A menu covers a button, a total is wrong, a terminal warns, one diff line is odd. Each must be put into words. Then the agent says all done, and they must remember and find every spot again. With it: They press Point above the page, press the wrong thing and type "covers Pay now". A pin stays and keeps a picture of its spot. Terminal lines, files and the diff take notes into the same list. One Send gives the agent one numbered message in plain text. When it stops, "9 to check" opens one screen with nine rows: the note, then, now. Files and diffs show old and new lines; a terminal note shows its lines and whether they came back. They tick seven at a glance, press Not yet on one (it goes back), and open the real page only for the last. Only the person ticks. Smallest version: all of that for one session; pictures stay on this computer. The way there: every step works alone. 1. Review's queue becomes the list: each note gets a place, number and state (review.ts near 27 and 411). 2. Point, in the Browser extension: Native Shell 0.6.1 already runs a script in a page and hears back. 3. To check: one row for each note, then and now for files and diffs; views learn when an agent finished (clients/app/ui/sdk/app.ts near 87). 4. Note on a terminal selection (terminal.tsx near 545). 5. Pictures of the page: the web view takes none, so the app pictures its own window (clients/app/src/window.rs), and a second pane visits each address for "now". A menu that was open does not open again by itself: the row then says it could not get back to this spot, never a wrong "now". A new decision extends 0151, 0153, 0168, 0178, 0184 and 0192. Evidence: https://hackernoon.com/i-counted-every-time-i-corrected-my-coding-agents-here-are-the-7-mistakes (2026-12-22): 87 of 294 corrections were "said done, still broken", many in the UI. https://github.com/openai/codex/issues/22719 (2026-05-14, closed a day later, one key now sends several): people object to sending notes one by one. Closest: https://orca.dev/docs/browser/design-mode removes notes once sent; https://crit.md (2026-09-29) keeps them open, also on running pages, but lists no terminal; https://developer.chrome.com/blog/devtools-agents-context-comments (2026-12-08) queues comments, and the agent closes them. No then-and-now screen for pages was found. Why us: any agent's page, terminals, files and diffs share one window, and the app knows when it stops. Needs first: Fmy4x8qrnli. Invariants: none breaks; notes are typed in the pane, never in the page (12). | split |  |
| 2026-12-27 | 2 | desktop | bug | On a Mac, pasting a screenshot reaches the agent | On a Mac, pasting a screenshot into Claude Code in the desktop app is refused. With this, the agent gets the image. | new |  |
| 2026-12-27 | 2 | desktop, harness | feature | Open any session of the app from any terminal | A session you started in the app can be reached only in the app. Type one command in any terminal, also over ssh, and go on there. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Choose the text size of the terminal | The terminal text in the app has one small size, with no setting or zoom. You will set it, and change it from commands. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | New session starts your agent with your flags | Picking Claude Code in New session skips the flags you always use. You will set extra arguments once for each agent. | merged |  |
| 2026-12-27 | 1 | desktop, harness | bug | Looking away from an agent does not clear needs you | Someone sees Claude ask for a permission, then switches to the browser. For a program that asked for focus reports, the loss of focus is sent as ordinary input (clients/app/ui/terminal.tsx near 221); the node takes all input as typing (orrery-node/src/terminal/mod.rs near 677) and clears needs you and the question (signals.rs near 114). The session goes back to working, the bell and the tray lose it, and Allow would be refused. That Claude Code asks for focus reports is what users read, https://github.com/anthropics/claude-code/issues/17010 , confirm with one real session. With it: it stays needs you until the person answers. Smallest: the window marks what it sends by itself (focus, answers on colours near 167, moves of the mouse) as not typed, and the node writes it without clearing; an older node still takes it. Test: ask, send the loss of focus, still asked. Mentioned only as a trap in Fmy5n5dh2q2. | built | run18: It calls you when it needs you, and only then |
| 2026-12-27 | 2 | desktop, harness | bug | One stuck session does not stop typing elsewhere | A long paste into an agent that stops reading could freeze your other sessions. With this, only that session waits. | new |  |
| 2026-12-27 | 2 | sdk, desktop | bug | Slow commands in a view end with their result | A slow push or a new worktree of a large repository would fail after 30 seconds while the work goes on. You get the real result. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Performance shows finished agents, with a Stop button | Finished agents keep their memory, and Performance neither says since when nor lets you stop them. It will do both. | new |  |
| 2026-12-27 | 3 | desktop | improvement | The Mac window rests when minimised | On a Mac, the minimised app keeps waking as often as when you use it, also on battery. It slows down, as it does on Windows. | later |  |
| 2026-12-27 | 4 | harness, sdk | bug | Private GitHub extensions install and show new versions | You cannot install your extension from a private repository, even with a token. New versions of repository installs are not marked. Both will work. | new |  |
| 2026-12-27 | 3 | harness, desktop, phone | feature | Answer your agents from your phone | You go out, and an agent waits for a yes until you are back. Open a page on your phone: read the command, press Allow, and see what another agent has built. | new, big |  |
| 2026-12-27 | 2 | desktop | improvement | Allow shows the command you are allowing | Answering from Needs you, you only see that Claude wants to use Bash. You will see the command itself before you press Allow. | new |  |
| 2026-12-27 | 2 | harness, sdk | bug | Naming a model of another provider is refused clearly | An extension or agent that names another provider's model gets it sent to yours, where it fails. You would be told why instead. | new |  |
| 2026-12-27 | 4 | harness | bug | orrery replay says it leaves out subagent work | You replay a session to see what a subagent did, and it is not there, though the docs promise every frame. You would be told it is left out. | new |  |
| 2026-12-27 | 2 | harness | bug | The agent can read back the output that Orrery kept for it | Someone runs the own agent of Orrery in the desktop app in a folder they picked. A build prints more than the cap, or runs in the background; the agent is told to read the kept file and the rules refuse it, so it runs the command again. The released app does not have this: its agent works in the home of Orrery, where the state is too. run2 and run3 of the builder bring it, since the home is closed to file tools (orrery-policy/src/home.rs) and the session works elsewhere. Today it already happens to sessions in a worktree made by the node and to nodes with their own state folder. No other tool gives the output; the shell can, after a question, and never under run -p. With it: a session reads its own kept output and logs wherever they are, and deny rules still win. Read in the code, not run. | built | run20: Long output keeps its exit code and its end, and the agent can read what was kept |
| 2026-12-27 | 3 | site | improvement | Docs: comment on Claude Code plans in Files | To change two points of a long plan, you type them from memory. A short recipe will show how to comment on the plan in Files. | new |  |
| 2026-12-27 | 1 | desktop | bug | Quit asks about files you have not saved | Only the close button asks about unsaved files. Other ways out would close the app and lose your change. All of them will ask. | new |  |
| 2026-12-27 | 2 | desktop | bug | On a Mac, the menu says Orrery | The menu bar of the Mac app reads nsh and Quit nsh. It will read Orrery. | new |  |
| 2026-12-27 | 2 | desktop | bug | The Mac app opens despite a stuck shell profile | A program started in the background by your .zshrc can keep the app from ever opening. It will open after a short wait. | new |  |
| 2026-12-27 | 3 | desktop | bug | Mac banners when an agent you watch finishes | On a Mac you would get a banner for the agent you are already watching, though the docs promise never. You get none. | new |  |
| 2026-12-27 | 1 | desktop | bug | On a Mac, Option types your keyboard's characters | In the Mac terminal, Option would not type characters such as the at sign on a German keyboard. Your keyboard's characters will work. | new |  |
| 2026-12-27 | 2 | desktop | improvement | Mac command keys work on the first day | On a Mac, cmd T does nothing and cmd W closes the whole window, or asks to. With no preset written, Mac keys will apply. | new |  |
| 2026-12-27 | 2 | harness | bug | Screen reader mode asks its questions as numbered lines | With screen reader mode on, the question to trust a folder and the model list are not shown. They become numbered lines you answer. | new |  |
| 2026-12-27 | 2 | desktop | improvement | Agent text stays readable on the light theme | Colors made for a dark screen can be nearly invisible on the light theme. Text too close to its background will be adjusted until it reads. | new |  |
| 2026-12-27 | 3 | harness | bug | The way back to a session reads on white terminals | On a light terminal, the line that says how to resume your session is nearly invisible when you quit. You will be able to read it. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | One key shows the next agent that needs you | From your editor, you hear an agent waits, then hunt for the window and session. One key will bring you there. | new |  |
| 2026-12-27 | 1 | harness | bug | Light terminals are readable from the first start | On a light terminal, orrery can start with near white text you cannot read. It will start with a light look there. | new |  |
| 2026-12-27 | 1 | desktop | crash | Orrery always opens, with your last good setup | Problem: one file holds each folder, session, tab and machine, and when it cannot be read the app does not open. The start loads config-ade.toml before any window and ends on an error (clients/app/src/lib.rs near 92): a wrong edit by hand or by an agent, a key written by a newer version (unknown keys are refused, orrery-config/src/ade.rs near 154, so going back a version or two versions on one synced home stops it), a file cut by a power loss (the shared writer renames without syncing, atomic.rs near 39). An empty file reads as an empty setup, all sessions gone without a word. On a Mac the reason goes only to stderr (clients/desktop/src/main.rs near 129). No copy of the file is kept. With it: the window opens and says your setup could not be read, line 41, opened with the one from 14:32, with Open the file and Use this one; the bad file stays aside; an unknown key gives a notice. Evidence, others: https://github.com/anthropics/claude-code/issues/28847 , 26 thumbs up, where Claude Code recovers from its own copy. Weighed: only a clearer error; sessions in a database, against decision 0003; a full history with undo; the last good copy, chosen. Traps: edit refuses unknown keys too (ade.rs near 1700); a file emptied on purpose; an older app must not write over the newer file; never defaults in silence. | built | run11: Orrery Desktop always opens, with your last good setup |
| 2026-12-27 | 1 | desktop | bug | Installing an update asks about files you have not saved | Someone with an unsaved edit in Files presses Update now, and the edit is lost without a question; with the updates mode auto it can happen at an hourly check with nobody pressing anything. installUpdate goes straight to the host (clients/desktop/ui/update.tsx near 77), which ends the app after starting the setup (clients/desktop/src/update.rs near 750), and auto installs when it finds a version (near 679); askBeforeQuit (clients/desktop/ui/tabs.ts near 196) is not on that path. The popup promises that sessions keep running, so people press it without care. With it: the same question as at the close; in auto the install waits until all is saved and the chip says why. Ask before the download and look again after it. Read in the code, not run. With Fmy5ohg3vrk. | merged |  |
| 2026-12-27 | 2 | desktop, sdk | bug | What a view stored survives a damaged file | If a view's stored file were damaged, your waiting review comments would be erased by the next save. The file is kept and you are told. | new |  |
| 2026-12-27 | 4 | harness, desktop | improvement | Old installers and logs no longer pile up | After a year of daily use your home folder can be large, because some things are never removed. Each now has a limit of age and size. | later |  |
| 2026-12-27 | 4 | harness | bug | Two settings changed at once are both kept | If two places change your config.toml at the same moment, one change could be lost without a word. Both will be kept. | new |  |
| 2026-12-27 | 3 | sdk, desktop | enhancement | A view knows when an agent is working or done | A view you write cannot tell if an agent is working or done, only that it runs. It will get that state. | new |  |
| 2026-12-27 | 2 | desktop, harness | enhancement | Orrery says when Claude Code waits for its limit and needs you to go on | Someone leaves Claude Code at work, the limit of the plan is reached, and Claude waits to go on alone; after the computer slept it waits for Enter, or it gives up, and nobody is told. Claude Code sends notifications for this since 2.1.234: quota_auto_resume_stale, quota_auto_resume_disabled and quota_auto_resume_fired, https://code.claude.com/docs/en/hooks.md . With it: the first two show needs you, the third shows working. Three more matchers in the hooks of our launcher (orrery-ext-provider-claude-code/orrery.toml near 22), no change in Rust. | merged |  |
| 2026-12-27 | 3 | harness, site | enhancement | Use orrery with the ChatGPT plan you already pay for | You pay for ChatGPT and have no API key, so you cannot send a first message in orrery. Sign in with ChatGPT and start typing. | new, big |  |
| 2026-12-27 | 3 | desktop | enhancement | Welcome offers the folders you used with Claude Code | You already have projects in Claude Code, but Orrery Desktop opens empty. Press one button, tick your folders, and continue your last conversation there. | new, big |  |
| 2026-12-27 | 2 | desktop | bug | An imported Codex conversation reopens itself | After an import, continuing a Codex conversation would open the folder's last one instead. You get the one you picked. | new |  |
| 2026-12-27 | 4 | site | bug | The harness page and Settings say what is really there | A newcomer reads Sign in or paste a key on the harness page (landing/harness.html near 1335), and OpenAI has no sign in while Anthropic and Gemini need an OAuth client of their own. desktop.md near 1024 lists the pages of Settings without Migrations and Skill (settings.tsx near 66). | merged |  |
| 2026-12-27 | 2 | harness | bug | A setting you write counts, or Orrery says it does not | Problem: a person cannot tell a setting that works from one Orrery never reads. Someone writes modle, or contextLength = 32768 as a number, and nothing is said, though config.md near 66 promises that a misspelt key or a wrong type fails at load. Only a few tables check their names (orrery-config/src/validate.rs near 146), config set only parses the TOML (edit.rs near 413) and config explain calls the wrong key in force (explain.rs near 108). With it: at the start, config.toml:12 nothing reads this key, did you mean model; config set refuses it, explain says so, a wrong type fails with its line. Evidence, the same fault elsewhere: https://github.com/anthropics/claude-code/issues/94232 , closed as stale without reactions; https://claudelab.net/en/articles/claude-code/claude-code-settings-typo-key-silently-ignored-doctor-gate . Weighed: strict types, loses the lines and an older version would refuse a newer file; record which keys the code reads, false alarms; only a test of page against code; one table of keys, chosen, it serves the loader, set, explain, the page and the test. Smallest: name and type of each core key, checked after the merge, warn on unknown names, refuse wrong types; free parts stay free. Traps: the old provider table, the list of extensions, and live keys no page names (retry.baseMs, node.image) go in first; one false warning teaches people to ignore them. The test that each documented key has a reader is in Fmy4xx7z533. | built | run14: A setting you write counts, or Orrery says it does not |
| 2026-12-27 | 4 | desktop | bug | Settings of the desktop app do what their page says | Someone edits config-ade.toml by hand while the app runs. A wrong layout.height is taken without a message and the next start fails: the watch uses the unchecked load (clients/app/src/config_watch.rs near 18), the start the checked one (lib.rs near 92). After any bad edit notifications.when never notifies again (notify.rs near 311) and updates.mode off offers updates (clients/desktop/src/update.rs near 558), though the page says near 498 that the setup before stays. Settings offers layout.size.right, which sizes nothing (settings.tsx near 586). The page: layout.left makes header buttons, shown is one for each folder, and the table leaves out notifications.cue and volume, log.trace, feedback.errors and terminal.copy-on-select. | merged |  |
| 2026-12-27 | 2 | harness | bug | A context size written as a number is used, and a wrong price is refused | Someone runs orrery config set providers.ollama.contextLength 32768, or writes it by hand as TOML writes numbers. Our own command writes a number (orrery-config/src/edit.rs near 324) that is dropped without a word, and the default size runs; only the text form works (orrery-harness/src/config.rs near 615). Under prices, an entry with a text, a decimal or without outputPerMillion is skipped (near 680), the cost shows a dash and maxUsd stops nothing for that model (orrery-kernel/src/budget.rs near 116). With it: a whole number counts, and what cannot be used is refused with its line. | built | run14: A setting you write counts, or Orrery says it does not |
| 2026-12-27 | 1 | harness | bug | One long task goes on when memory fills | A large task you leave running would stop once it alone fills the model's memory. Its older steps are summarized and work goes on. | new |  |
| 2026-12-27 | 2 | harness, desktop | improvement | Your own words survive a shortened conversation | When a long conversation is shortened, a rule you gave can be lost in the summary. Your messages will be kept word for word beside it. | new |  |
| 2026-12-27 | 2 | harness | bug | Summaries use your current model and are never cut | In a long session, the summary still goes to the model you started with, and a cut summary would be saved as whole. Both are fixed. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | A new worktree is set up before the agent starts | Every new worktree starts without your packages, so you install in each one, or the agent finds out by failing. Say once what to run, and Orrery runs it first. | new, big |  |
| 2026-12-27 | 2 | desktop | improvement | A new branch says where it starts, or main | New session starts new branches from whatever is checked out, without saying. You will see the start point and can choose the main one. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Worktrees shows each branch against main | After you merge one branch, you cannot see which others still fit. Worktrees will say how far behind main each is, and if it conflicts. | new |  |
| 2026-12-27 | 1 | desktop, harness | bug | A question stays until it is answered | Someone whose Claude asks for a permission while its subagents or other tools still work. Each tool that ends reports working through the hook PostToolUse (orrery-ext-provider-claude-code/orrery.toml near 22), and any working wipes the question and needs you (orrery-node/src/terminal/signals.rs near 86, a test near 299 asserts it), so the session leaves Needs you and the bell while the prompt still waits. Subagents fire the same hooks and tools in parallel end one by one, https://code.claude.com/docs/en/hooks . With it: the row stays until an answer, done or exit. Smallest: a working that comes from a hook does not clear a standing permission. Trap: a question answered in another place stays until done. The cause is one flag and one question for each terminal (near 52), which also stands behind Fmy5nuzaxpp, Fmy4xf2sfaw and Fmy5kymb14a. Read in the code, not run. | built | run18: It calls you when it needs you, and only then |
| 2026-12-27 | 2 | harness | enhancement | An agent that goes in circles is stopped, and told why | Problem: a model repeats the same failing step until the person notices. Someone gives a model a task and goes for coffee; nothing in the kernel looks for repeats, turns have no limit in a session and 200 in run (orrery-kernel/src/turn.rs near 629, orrery-harness/src/config.rs near 135). With it: at the third call with the same name, arguments and result, the model is told that it changed nothing and to try another way; if it goes on, the turn stops: read src/a.ts ran 5 times with the same result, with go on or change model. Evidence: https://news.ycombinator.com/item?id=48545304 , gets into loops quite often; https://news.ycombinator.com/item?id=50785159 . Others: Gemini CLI has it on by default, https://raw.githubusercontent.com/google-gemini/gemini-cli/main/docs/reference/configuration.md ; OpenCode had doom_loop, https://opencode.ai/docs/permissions/ . Weighed: a lower limit of turns, cuts good work; a second model as judge; a restart with a clean conversation; exact repeats, chosen, cheap and easy to explain. Traps: waiting for a build repeats on purpose, warn first and let the person turn it off; near repeats and loops inside the thinking are missed. | built | run12: Leave an agent until a command passes |
| 2026-12-27 | 2 | harness | bug | A slow local model is not cut off | A local model that needs over five minutes before answering fails, and your request is sent again. It gets more time and says what it does. | new |  |
| 2026-12-27 | 2 | harness | bug | A model that answers nothing is reported | If a model returns nothing, orrery run would print an empty line and report success. You and your script are told it failed. | new |  |
| 2026-12-27 | 2 | harness | bug | Ollama thinking models keep their thinking between tools | A thinking model in Ollama loses its reasoning after each tool and starts again. It gets the reasoning back with the results. | new |  |
| 2026-12-27 | 2 | harness | improvement | Orrery uses the MCP servers your project has | A project set up for Claude Code has MCP servers that Orrery ignores without a word. It will use them, after you trust the project. | new |  |
| 2026-12-27 | 3 | harness, site | bug | A project's unavailable model is refused with the fix | A project can set a model your provider does not have, and it is sent there anyway. It will be refused by name, with the way out. | new |  |
| 2026-12-27 | 2 | desktop, sdk | bug | New session offers Codex models that exist | When you pick Codex, most models in the list are retired or going. You will get today's models. | new |  |
| 2026-12-27 | 2 | harness | improvement | Orrery says which MCP server fails, and the fix | An MCP server that misses a program or variable is skipped silently. You will be told at start which one, why, and how to fix it. | new |  |
| 2026-12-27 | 3 | desktop, sdk | enhancement | Type a model that is not in the list | New session offers a fixed list of models, so today's new one or a gateway model is missing. You will type its id. | new |  |
| 2026-12-27 | 3 | desktop | bug | Edit session applies the model and effort you pick | Edit session lets you change model and effort, then ignores them. Your pick will apply at restart. | new |  |
| 2026-12-27 | 1 | desktop, sdk | bug | Files asks before writing over the agent's changes | You edit a file, the agent changes it, and Save all erases the agent's work without asking. You will be asked first. | new |  |
| 2026-12-27 | 2 | desktop, sdk | bug | Replace changes only what search showed | On very long lines, replace changes more than the count showed. Search also misses files starting with a dot. Both will be fixed. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Jump through the places the agent names | The agent names files and lines, and you find each one by hand. One key will list them, and Enter opens the file at its line. | new |  |
| 2026-12-27 | 2 | harness, sdk | enhancement | Your own agents work in the background, together | Ask your own agents for three reviews and they run one after another while you wait. All will start, and report as each ends. | new |  |
| 2026-12-27 | 2 | harness | bug | The cost shown includes the helpers | The cost on screen counts only the main agent, so helpers can spend far more than you see. You see them included. | new |  |
| 2026-12-27 | 1 | harness, site | bug | Esc stops helpers, and the screen tells the truth | With helpers running, Esc does nothing and some of what you see is wrong. Both will behave as said. | new |  |
| 2026-12-27 | 2 | harness | enhancement | A helper that stopped says how to go on, and a message to it is never lost | Someone runs three reviewers; one reaches its 16 turns. A message to it would go on with its thread (orrery-agents/src/lib.rs near 1699 and 2274), but nothing says so, and the main agent starts a new one from zero. A message to one the person stopped answers delivered and is lost, its cancel is never renewed (near 1818). With it: the report of a helper out of turns or failed says that a message continues it; a message of the person to a stopped one starts it again; one of the model is refused with the reason, as in Claude Code, https://code.claude.com/docs/en/sub-agents . Codex users ask for it, https://github.com/openai/codex/issues/19140 . | built | run16: A helper keeps its history, its report arrives and it can go on |
| 2026-12-27 | 1 | harness, sdk | bug | An agent that works longer than five minutes still delivers its report | Someone types /reviewer or the main agent calls one of the agents in .orrery/agents, and the review takes six minutes. The call fails with did not answer in time (orrery-host-rpc/src/runtime.rs near 544), the agent goes on and spends, and its report goes to the wait that ended, never to the main agent (orrery-agents/src/lib.rs near 1961 and 1986). wait_for could still fetch it, but the error names no id. With it: at the cut the agent goes to the background, the answer names its id, and its report arrives as that of any helper. Test: an agent that runs longer than the limit still reports. | built | run16: A helper keeps its history, its report arrives and it can go on |
| 2026-12-27 | 1 | desktop, sdk | bug | Delete and Discard in Changes leave a way back | In Changes, a delete or discard is final and can take more than the file you chose. The file goes to the trash first. | new |  |
| 2026-12-27 | 2 | desktop, sdk | bug | Changes and Review work from any folder | Open a session in a subfolder and Review says files have no changes. A comment you are writing can also vanish. Both are fixed. | new |  |
| 2026-12-27 | 2 | desktop, sdk | bug | A pull request holds all the commits counted | The dialog counts commits you have not pushed, then creates the pull request without them. It will offer to push first. | new |  |
| 2026-12-27 | 2 | desktop | enhancement | SSH asks its questions in the app | Adding a server fails when SSH needs you to confirm its identity or type a passphrase. The app will ask you. | new |  |
| 2026-12-27 | 3 | desktop, relay | improvement | An outdated machine says so and updates from its row | After your desktop updates, a server can stay on an older Orrery, and things fail later. You will see it and update it. | new |  |
| 2026-12-27 | 2 | desktop | bug | A shell opens on a machine with another system | From Windows, a shell on a Linux server looks for PowerShell there and fails. It will use that machine's own shell. | new |  |
| 2026-12-27 | 3 | harness, sdk | bug | Workflow steps use their agents and can retry | A workflow cannot loop until tests pass, because a failing command ends it all. It will, and each step runs as its named agent. | new |  |
| 2026-12-27 | 2 | harness, sdk, site | bug | New extension and client starters build for outsiders | Following the docs to start your own client or Rust view stops at the first build. It will build, or say first that it cannot. | new |  |
| 2026-12-27 | 2 | harness, site | bug | Piping a conversation works after first use | After your first run at a terminal, piping a conversation into orrery fails. It will work. | new |  |
| 2026-12-27 | 3 | desktop, sdk, harness | feature | Choices: what your agents decided without asking, clashes first | Problem: Agents left alone settle questions nobody asked them, and settle the same one in different ways. Shop stores dates in UTC, Reports in local time. Each diff looks right alone, so the person finds out when the numbers are wrong. With it: The sidebar shows Choices, for all sessions. It opens with the clashes: "How are dates stored? Shop: UTC. Reports: local time. Which one?" Press UTC, and Reports gets the message, which you see first. Below come the single choices: question, pick, other option, file. Keep, or Change. The next agent CLI, of any maker, reads your answers before it chooses. Smallest version: that list, for agent CLIs in terminals on this computer. An agent notes its pick, and the app saves it. Only then does the agent get the subjects still open in that project, four plain words at most, never a pick. It links its own to the same one. You can split a wrong link or join rows by hand. At most 7 open per session. The way there: 1. By hand: ten finished sessions, and three pairs on one project. Go on if most hold a choice worth changing that the last answer left out, and the pairs link rightly. 2. Mockup, then an extension: sidebar view (0191), actions to note, link and list (0186), sending that asks first (0153). 3. A line in Orrery's skill (0189), and a rule so the CLI does not ask before a note or link. A proposed decision adds to 0188. 4. An agent of another maker reads the diff and adds what was left out. Evidence: https://openai.com/index/human-oversight-of-ai-research/ (2026-12-18, research work): Codex told just under half of its decisions in its last answer. https://hackernoon.com/four-ai-coding-agents-one-codebase-and-a-coordination-problem (2026-10-08, a vendor): the same coder run three times named one column user_id, id, user_id, a choice nobody had asked about. Closest: https://github.com/pirate/codex-structured-steering and https://github.com/isaacpovey/agent-drs . No clashes between agents were found on either page. Why us: agents of any maker write to one list, and the app can type the answer back. Needs first: Fmy4x8qrnli, Fmy5otal4gl. Invariants: none breaks. Between sessions only your answers and those subjects cross, never a pick (7). A choice is never an approval. | skipped |  |
| 2026-12-27 | 5 | desktop | feature | Show a bug once, and agents replay it to prove the fix | You describe a bug, the agent says fixed, and you click through it again. Press That's wrong: Orrery replays your clicks for the agent, and again after later changes. | new, big |  |
| 2026-12-27 | 3 | harness, sdk | enhancement | A limit you state holds until the job ends | When you tell an agent no push, it is only advice. It will become a rule that blocks the call. | new |  |
| 2026-12-28 | 3 | desktop, sdk, harness | feature | Promises: Orrery finds what your software must always do, and shows which promises hold, since when, and which change broke one | Problem: A team knows what its product must always do. It stands only in their heads. Several agents change the code, nobody reads every diff, and a customer finds what broke. With it: They open Promises and press Find. Any agent reads the code, the tests and the past bug fixes, and offers up to eight promises in plain words, each with its source: "A paid order is never lost, from a fix in October". They press Yes, No, or reword. For each yes it writes a proof, and a small change that breaks the promise on purpose. Orrery runs both: the proof must pass on the code and fail on the broken copy, or it does not count. Then it runs them through the history, and the page fills in: seven hold, one broken since 3 December, by "faster checkout". They typed nothing. Repair puts an agent on it. When an agent finishes, the promises run in its folder; a broken one goes back to it, three tries. People read the promises first, and the diff only where one moved. Smallest version: one git repository, this computer: offers, proofs seen to fail, history, Check, Repair; no speed promises. The way there: 1. An extension, promises: offers, proofs, Check. 2. History and Repair. 3. Checks when an agent finishes. 4. Speed, with numbers. 5. Another maker's agent attacks a promise. 6. CI. Orrery works after each. Evidence: Most models broke something that worked in over three of four long series of changes: https://arxiv.org/html/2603.03823v2 (2026-03-17). 80 percent of agents' test changes check weakly or not at all: https://arxiv.org/html/2606.18168v1 (2026-06-16). Closest: Kiro, tests from requirements, https://kiro.dev/docs/specs/correctness/ (2026-08-04); Agents Remember, invariants with tests in git, https://github.com/Foxfire1st/agents-remember/issues/111 (2026-11-12). Neither page shows since when a promise holds. Why us: any agent, a folder for each session, and proofs that also run without Orrery. Needs first: Fmy5nj9l4n8 and Fmy5pmzeqax for step 1. Step 3: Fmy4xf2sfaw, Fmy5kymb14a, Fmy5ouj4pix, and the node telling an extension that an agent finished (no item). Invariants: none breaks: no command runs before a yes to its exact text; an edit asks again. | skipped |  |
| 2026-12-28 | 3 | desktop, sdk | enhancement | The agent asks its questions before a long run | You leave at six, the agent asks something at seven, and the night is lost. It now tries the job for ten minutes and asks you first. | new, big |  |
| 2026-12-30 | 5 | desktop, harness | feature | Test your app from the screen you are on | You stand twenty clicks deep in a refund and can try one path by hand. Press From here: a hundred copies each try another path and show which ones break. | new, big |  |
| 2026-12-30 | 4 | desktop, sdk | feature | Journey: right-click a wrong value, read on one page how it got there | Problem: A developer sees a wrong total. To learn how it got there he must hold eleven files in his head, and loses the thread at the sixth. Agents now write those files, so he answers for a path he never read. With it: His shop runs in the web pane beside his agent. Follow keeps the last two minutes by itself. The total says 37.80; he expected 42.00. He right-clicks it and picks How did this get here? One page opens, from the button he pressed down to that number: only the six lines that made it, each with what went in and came out. The rest is one fold away. The fourth line applies an old discount. He changes it there, or marks it and asks any agent. The page plays again and marks what differs: 42.00. Outside calls get the answers of the first play, so nobody is charged twice. Where the trail ends, the page says so and never guesses. He names the page Pay; when an agent later changes how it happens, Orrery says so. Smallest version: JavaScript and TypeScript apps with one named framework on Vite and Node, on this computer, started with one command; no file of the project changes. A right-click opens the whole journey at the line that drew the value. Change a line, Ask, play again. The way there: 1. A trial on a small shop: speed, and finding the six lines. Stop here if the app becomes slow. 2. Follow, the right-click and the whole page, to read. The script in the page fetches the part of the server through the page's own address and hands both parts to Browser, since a view has no network. 3. Change a line; Ask. 4. Play again: the smallest version. 5. Only the lines that made the value, in the page, then across the server. 6. Named pages; agents read them, and those he allows play when an agent finishes. 7. The format goes in the SDK, for Python or Go. Evidence: Developers who could ask a program why it showed something found bugs twice as fast (https://www.microsoft.com/en-us/research/?p=182651, 2008-03-18, the abstract of a talk). A vendor's survey of 300 engineering leaders, most with C or C++: 35% of generated code reaches production before the team fully understands it (https://www.infoq.com/news/2026/10/survey-complex-codebases-agents/, 2026-10-07). Closest: Replay gives an agent the chain of causes in a browser recording; its page names no server code, no editing (https://docs.replay.io/basics/replay-mcp/tools, undated). click-to-handler ties a click to its server handler, not the services under it (https://github.com/lotus0000/click-to-handler, read 2026-12-30). None found that does both and can be edited. Against, only seen in a search result: a study of 2025 says developers with a recording were neither faster nor more successful; read it before step 1. Why us: Orrery holds both ends, the terminal of the server and the pane of the page, beside an agent of any maker. A recorder for another language is an extension. Needs first: for steps 1 to 3 the trial and the decision of Fmy6axd7ax7, the script in the web pane; for step 4 its Play again. For step 3 Fmy5r1dr7v0, a save never writes over what an agent just changed: put that checked save in @getorrery/app, since a view cannot use a file of another extension. For step 6 Fmy5ouj4pix, a view hears that an agent finished. Later Fmy5n9t9ole, the start command as an entry of New session, and Fmy5jltpo3x, other machines. Finding file and line from a part of the page is also step 4 of Together (Fmy4zg25at7): build it once. Tracing a value back: in the project's own code yes, if the recorder also notes what each line read; that is step 5. Across the server, an answer in JSON is joined by its request and the place of the field in it, never because two values are equal. The trail ends in a library, a database, another program, or before the kept minutes; the page then shows the last line reached and the reason, such as "read from the database here; who wrote it was not seen". A value no line can be tied to, as in a drawn chart, opens the list of kept journeys. Limits of Follow: two minutes or 64 MB for each program; a busy program fills 64 MB in less than a second when every line is kept, so whole journeys are dropped, oldest first, never single lines, and the trial sets the numbers. Only the project's own files, a loop keeps its first and last rounds and a count, in memory until a page is opened, nothing while the pane is hidden. Off with one press in the bar, or a key in config.toml. An app never started with it pays nothing. Decisions: a new one, proposed, amends 0178 (the web pane only opens pages today) and 0184 part 4 (never the content of another pane), and allows values in this recording only, masked, where Fmy6axd7ax7 keeps no bodies, headers or queries. It builds on 0190 and 0192. The Browser extension records, a separate Journey extension draws and writes (0142, 0186, 0188), so the view that shows web pages never gets the right to write files. Invariants: none breaks. The recorder is a program the person starts in their own terminal, not an extension's process (2), and it runs with the rights of the server, so the yes says that. Traps: the part on the server holds cards and passwords, so any way to it needs a token used once and checks of who asks; mask values, keep them out of git, show them before Ask. What a page sends is data, never an order, and Change takes only a file that exists in the workspace. An action that returns values is never open to every program, and the app asks before a named page plays by itself, since an open action asks nothing (0188 part 5). A message of the page carries no address and scripts run in the top frame only (Native Shell 0.6.1, web.rs near 957 and 2588). No event for a right-click was found there, and taking it over loses the page's own Copy and Paste: Browser should publish a menu, and Journey add its entry (0190). A change of the page probably points at the framework, not at the component. A play starts again from the address where the journey began, and stops at the first step it cannot repeat. A database is written again on each play; the page says so. An outside call with no kept answer stops the play and asks. View calls go to the machine of the session in front (harness/clients/app/src/host.rs near 1161), and actions stop at 30 seconds (near 194). Start the app through a small node script in front of the command, since variables before a command differ in each shell. A Node server that does not restart by itself runs the old code. The hook needs Node 22.15 or later. Not tried: Vite without its config, the cost in speed, a Mac; Linux has no web view. | skipped |  |
| 2026-12-30 | 3 | desktop, sdk, harness | feature | Say it first: say what should happen while the agent works, then see what the change really does | Problem: A developer has nine finished changes before lunch. She skims each, nods, and cannot tell whether she agreed or only read. With it: She types the task in Say it first. The agent reads the project, and the first situations appear: "The card expires while the order is open. What should happen?" She picks "keep the order, ask for a new card", or types her own, and all her picks go to the agent in one message as part of the task. When the work is done she presses Check, and Orrery runs her answers: "Three happen as you said. One does not." She opens only that one: her answer beside what happened, order cancelled, customer mailed. "Mine is right" sends the case back, "The change is right" keeps it. One more asks what the code decided by itself, again before she sees it. For the nine finished already, Ask me does the same: answer first, result after. The change is examined, never her. Smallest version: That, for agents in terminals on this computer and changes a script can run, five situations at most. The agent gets her answers, never the scripts. A second agent, best of another maker, in one session that is used for all the changes, writes the scripts once the work is done, with names and dates nobody was shown, and is not told her answers. Orrery runs them. What cannot run is never called settled. The way there: 1. No code: ten real tasks; go on if her answers find what reading the diff missed. 2. Mockup, then an extension for finished changes: actions take situations and scripts (0186, 0188), and results stay hidden until she answers. Core asks, keeps the approval and runs the scripts; the extension only keeps scripts and answers in its data folder. A run is a job: it starts, answers at once, and the page asks for progress. 3. Before the work: New session filled with the task; the agent posts its situations and ends its turn, so nothing is typed while it works, then one message carries all picks (0153, 0197). 4. Answers run on later changes, by any agent, and a situation returns only when its outcome moves. 5. Web pages, the phone. Evidence: 81 percent of 228 people said their team merged AI code or tests without fully understanding them, 28 of these rarely: https://www.testmuai.com/research/state-of-ai-in-quality-engineering/ (2026-11-12, a vendor). Agents pass every test they can see and still fail hidden ones: https://arxiv.org/abs/2605.21384 (2026-09-09). For small Python tasks a person says what a test should give, and code that disagrees is removed; people who typed a hidden result erred on edge cases: https://arxiv.org/html/2404.10100v2 (2024-10-02). That choices work better is our guess, for step 1 to test. Closest: https://github.com/QuintinBotes/swarm-code-factory/issues/258 (2026-11-17), a checker from another family of models hides scenarios from the builder; the interview of Claude Code asks first and writes a spec, https://code.claude.com/docs/en/best-practices (undated). New here: any agent, whole changes, also finished ones. Why us: Two makers' agents work side by side; one knows her answers, the other the scripts, and only Orrery knows both. Needs first: nothing for step 1. For step 2: one approval in core for the repository, the command and the hash of the files, described in Promises (Fmy7aszjlf3qv) and Fmy5pmzeqax, with the runner: the first one built makes it for all. Fmy4x8qrnli, for the key that finds a session after a restart. For step 3: Fmy5ouj4pix, a view hears that an agent finished; until then she presses Check. For step 4: Fmy5pmzeqax. Shared and different: Night drive (Fmy7ass20otdm) shares the list of questions, the kept answers and the way they reach an agent; build that once. Its forks ask how to go on, and the work stops when nobody answers. A situation asks what the software should do, stops nothing, and is checked by a run. Fmy5o6zenxz, which is put off, sets the agent's own plan beside the result and runs nothing. Invariants: none breaks when core asks and core runs. A script from an agent run without a yes would go around 1 and 2, and an extension drawing that question would break 12. An answer is never a permission. Traps: the yes shows the text of the script and holds for its hash, since the line node check.mjs hides what runs. Scripts are frozen once shown; scripts, answers, Run and Yes are never actions an agent can call. The scripts are hidden, not locked: an agent with her rights can search the disk. A script in the folder of a change can be committed, meet a working agent, or touch her real database: run only when no agent works there, then clean up; a throwaway copy comes with Fmy5pmzeqax. Limit the time and stop the whole tree of processes. An action takes its input only as an argument, so a long script goes by its path (orrery-cli-core/src/cmd/command.rs near 160). Every call of a view or an extension stops at 30 seconds (harness/clients/app/src/node.rs near 432, host.rs near 194 and 1140). View calls go to the machine of the session in front (host.rs near 1161), so name this computer. What a view stores holds 64 KB for each extension, so answers go in the data folder. Each script prints which outcome happened and what it faked; no model judges, and she compares a typed answer herself. A script that crashes means cannot tell, never differs. Not tried: whether an agent writes fair choices before any code exists; step 1 decides that. | skipped |  |
| 2026-12-28 | 5 | harness, desktop | feature | Jobs you repeat become steps that need no model | Every week your agent works out the same release from the start, and you pay and wait. Orrery finds such jobs and replays them as fixed steps, without a model. | new, big |  |
| 2026-12-30 | 3 | harness, desktop, sdk | enhancement | One question before a view runs a command for you | Several coming views want to run a command of your project, and each would ask in its own way. You get one question, the same everywhere, and one list of what you allowed. | new, big |  |
| 2026-12-30 | 1 | desktop | feature | Every folder and session says in one line what goes on | With nine sessions open you click each one to remember what it is for. The sidebar gets a second line: what the project is, or which agent waits for you. | new |  |
| 2026-12-30 | 1 | desktop, harness | feature | The app asks your own agent for a sentence | Orrery cannot sum up what a session does, though you already pay for an agent that could. You pick one, say yes once, and it writes the line of each session. | new, big |  |
| 2026-12-30 | 1 | desktop | feature | Cost panel in Settings | When the app asks your agent something, it uses up your plan, and you cannot see how much. Settings shows the tokens and the estimated price over time. | new |  |
| 2026-12-30 | 1 | sdk, desktop | feature | An extension asks your agent, and gets data back | An extension that wants a summary has to bring its own key today. It can ask the agent you picked, with your yes, and get text or ready data back. | new, big |  |
| 2026-12-30 | 1 | desktop | feature | Agents and extensions can open and name sessions | An agent can open a file for you, but not a session: you create, find and rename each one yourself. Now it can do that too, and asks where it matters. | new |  |
| 2026-12-28 | 4 | desktop, harness, sdk | feature | Slow change: a change too big to schedule, made in small steps every day until it is done | Problem: Leaving an old framework would take a team months, so it waits for a quiet quarter that never comes, or stops halfway while new code in the old way arrives. With it: They write where they want to end: "No screen uses the old component library." Orrery counts 206 places and does three for real: easy, ordinary, and the hardest. They correct one and read what the rest takes, measured on their own code: "Two a day, done in May, about 300 dollars." First comes the rule: a line every agent reads, and a test that fails when the count grows. Then two finished steps wait each morning: Approve, Correct or Skip. After eight dropdowns approved untouched, the morning says: "90 more look like these. Land them as they pass, five a day?" One yes, and the date moves from 14 May to 12 March. Now they read only places that differ. One correction stops that kind and lists the landed places with the same mistake, to fix or put back. Steps stay out of files in a colleague's open branch. They can pause, move the goal or stop any day: main only got steps that passed. Smallest version: All of that for one git repository on this computer, with Orrery's own agent, on any model, which only reads and edits in its own folder. Nothing leaves the computer without a yes to that step or its kind; a required reviewer still decides. Nothing runs while it sleeps or is off; once back, it makes one day's steps. A day costs at most its steps times their limit, set in turns, tokens and minutes, and in money only when the model has a price: a plan has none, so the trial then says tokens and time. The way there: 1. No new code: the three trials on two real projects with orrery run --until, one where each place needs a decision, and two finished migrations read for how many edits are alike, with and without their import lines. Stop if few are, or if one big change would be done in two weeks. It needs a real model, so the user runs it or allows its cost. 2. An extension: goal, count, trials, Approve, Correct, put back. 3. Colleagues' files, Pause, a moved goal. 4. Kinds: approved as a group, then landing alone. 5. The clock: steps start by themselves. 6. Any agent (orrery run --provider ID:default runs an installed one once already, but it is not held to its folder, and its yes says so), other computers, CI. Evidence: Asana began leaving a test library in 2022 and was still roughly five years from finishing: https://asana.com/inside-asana/migrating-off-enzyme-2-weeks (2026-08-07). At Google one person often approves a large mechanical change; tools compare each piece with a pattern, and people read the odd ones: https://abseil.io/resources/swe-book/html/ch22.html (undated). Closest: SHIP, where a person files each step and merges it before the next; its page shows what a step cost, but no pace, count or date: https://letsship.ai/platform/code-migrations (reviewed 2026-10-01). Against: with agents, Asana then finished in about a week and a half of work over two weeks, for about 12,000 dollars. Why us: Orrery works with its window closed, knows the folders of its agents, runs agents of any maker, and can use a computer that stays on. Needs first: Fmy4x8qwsbj, Fmy5pmzimm5 and Fmy5pmzeqax, made so that the node can do it with no window. Fmya08odzl337 covers the check and the count, not the agent: starting it needs a yes of its own, with agent, model, repository, limits and pace. Better after Fmy4x8sgfuj. No item yet: a clock in the node, kept on disk, shared with Night drive (Fmy7ass20otdm); the yes to a kind with its comparison; the landing; trust for a worktree Orrery made from a trusted repository, or its agents miss AGENTS.md there. In core, never in the extension: the clock and the step (the process of an extension has no timers and is parked after 10 idle minutes), the comparison that decides what lands unread, the counts of steps a day, unread and landed, and the start of the agent. The host draws the yes to a kind. Approve, in full: commit, then main, or a branch and a pull request when a reviewer is required. Commit and push exist as the person's own act (0051); joining main and opening the pull request are new, and a landing nobody pressed gets a name of its own in the log. Core reads a rule that denies pushing before it lands. Decisions: a proposed one, work a person scheduled may run with nobody there, and a yes to a kind may land work nobody read. It extends 0145 part 3, 0078 part 5, 0201 part 2, 0051 and 0114. Start, Approve and the yes to a kind are never actions an agent can call (0188 parts 3 and 5). Alike, without a model: the approved edits are lined up word by word; what is the same in all is fixed, what differs is a gap. A new edit is alike only if the fixed part is identical, each gap is filled with text from that place's own old code, and it touches nothing else. The yes names the change, the pattern, the check and the branch, holds a number, five a day and 30 days, and ends with Stop, a correction, a revert, a failed check on main or a moved goal. It never covers an edit of tests, packages, the lockfile, CI, the count or the check. It is kept in the person's own file, never in the repository. A like step says in its commit that nobody read it, and goes on today's main and through the check again. Traps: the check runs what the agent wrote with the person's rights, and the yes says so; a command in the repository's file needs a yes on each computer; files a colleague did not push cannot be seen; with four steps unread nothing new is made; after days off it makes one day's steps, never all the missed ones; view calls stop at 30 seconds, so a step is a job on the node; an update waits for its own sessions only (clients/desktop/ui/heal.ts near 43), so the node has to report a running step; after a restart of the computer nothing runs until the app opens, unless orrery node up --install was done; New session makes its worktree in a dialog, so reuse prepare_as (orrery-node/src/cmd/repo.rs near 235) and pass the branch; a colleague who edits the script of the check stops the night, and the morning page says it. Goal, count, check and corrections live in one file in the repository, pace and money limit in the person's config. The start at an hour, the own worktree and the limits are the same part as in Night drive: build it once. Main risk: a yes to a kind puts code nobody read on main. It is only as safe as the check the person chose. | skipped |  |
| 2026-12-28 | 5 | harness, desktop | feature | Your users change their own screen, with an agent | A clerk asked months ago for a list sorted by shelf. She points at it, says so, and works in her own version minutes later. You decide what joins the app. | new, big |  |
| 2026-12-28 | 4 | desktop, harness, sdk | feature | Rehearse a database change on copies before the real one | You approve each step of a risky database change without seeing where it leads. Watch it on copies, with your apps running on them, then run exactly those steps. | new, big |  |
| 2026-12-30 | 1 | desktop, sdk | feature | One list of comment threads, from every view | You find six wrong things in four places, and a comment is gone once sent. Comment where you see each one, send all at once, and each stays as a thread until you resolve it. | new, big |  |
| 2026-12-30 | 1 | desktop, sdk | feature | Comment on a page in the Browser pane | "The second table, no, the one below": the agent changes the wrong one. Click the thing on the page, write your comment, and send it with your comments on code. | new |  |
| 2026-12-30 | 2 | desktop, sdk | feature | Comment threads where agents answer and you resolve | The agent says all nine are done, and you look for nine places again. Now it answers in each thread, opens its own where it was unsure, and only you resolve them. | new |  |
| 2026-12-30 | 3 | sdk, harness, desktop | feature | Agents share one running app, and queue for tests | Five agents in one folder start five servers, run all tests at once, and all repair the same failure. Now they share one app, take turns with tests, and one agent gets the repair. | new, big |  |
| 2026-12-30 | 3 | desktop, sdk | feature | An agent shows you its work, place by place | An agent hands you a page of text about forty files. Press Show me: you settle the choices it made for you, then the app opens each place, one by one. | new, big |  |
| 2026-12-30 | 1 | sdk, desktop, harness | feature | Sessions wait for reviews, then go on by themselves | You check all evening whether a review came, then type "go on". Now the session asks once, waits for it, and goes on by itself, also while you sleep. | new, big |  |
| 2026-12-30 | 3 | desktop, harness, sdk | feature | Rules Orrery checks before any agent commits or pushes | You write "Only the agent Release may push", and another one forgets and pushes. Orrery itself checks such rules when an agent commits or pushes, and stops it with the reason. | new, big |  |
| 2026-12-30 | 1 | desktop, sdk | feature | A card for each of your agents and accounts | New session has no place for a second account or your usual permissions. Now each agent and account on this computer has a card, and one press starts it the way you like. | new |  |
| 2026-12-30 | 2 | desktop, sdk, harness | feature | An agent starts other agents after your one yes | You start every helper by hand and look when it ends. Now one agent proposes its helpers, one yes starts them, and their results are saved under your session. | new, big |  |
| 2026-12-30 | 3 | desktop, sdk, harness | feature | Agents ask each other, and you correct wrong answers | A helper (an agent another agent started) with a question stops, or guesses. Now the agent that started it answers, you see both and can correct it, and your own typing stays untouched. | new |  |
| 2026-12-30 | 3 | desktop, sdk, harness | feature | Several agents in one folder, each one's work apart | Two agents in one folder overwrite each other, and a commit mixes their work. Now Claude Code and Codex take turns on a file, and you keep or take out each agent's work. | new, big |  |
| 2026-12-30 | 2 | desktop, sdk | feature | A helper's finished branch is checked, then merged | Each helper, an agent started by yours, leaves a branch you merge and test by hand. Now its row says "Fits, tests pass", tried on the merged code, and one press merges it. | skipped |  |
| 2026-12-30 | 4 | desktop, sdk | feature | One page shows all agents, then the finished result | Five helpers do not fit on your screen, and their results are in five places. One page shows what each does now, and becomes one result to keep or send back. | new |  |
| 2026-12-30 | 1 | desktop | feature | Pin a folder: it stays open and in place | A folder's tab closes with one slip, and its spot moves when others open. Pin a folder: it stays open, in its place, until you unpin it. | new |  |
| 2026-12-30 | 1 | desktop, sdk | feature | An extension's own folder, first one: your GitHub issues | Your issues live in a browser, your agents in Orrery. An extension can now have a folder of its own, and the first one is a board of the GitHub issues assigned to you. | new, big |  |
| 2026-12-30 | 2 | sdk, desktop | feature | An extension runs once, for its folder and every session | Each pane of an extension reads the same data again for itself. Now an extension can run once for the whole app, and its folder and panes all read from it. | new |  |

## New session: keyboard picking, and a way out without an agent

With no agent found, New session is a dead end, and you cannot pick a card without a mouse. It gets install links, a new check, and keys.

### The problem
- Pressing an agent that is not installed does nothing, and nothing checks again.
- If the check fails, the cards stay on checking.
- Cards cannot take focus and do not say which one is picked.

### With it
- Press a missing agent to open its install page. Look again checks again.
- Arrows and Space pick, Enter creates, and the picked card has a check mark.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New, with no agent installed | Stuck | Install, then Look again |
| Keyboard or screen reader users | Only the default set in Settings | Picks any card |

## Welcome: Start an agent opens New session

On Welcome, Start an agent only closes the screen, just as Skip does. With this, it opens New session.

### The problem
- You click the main button and get an empty window.
- For your first task you must find another button.

### With it
- Start an agent opens New session, with the first agent found already picked.
- With no agent found, it opens with nothing special picked.
- Skip still closes to the empty window.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New user | Lands on an empty window | Lands on New session |
| You, pressing Skip | Empty window | No change |

## New session: a refused Create keeps your text

In New session, a wrong folder, a hidden prompt or a refused save can cost your text or block Create. With this, you can fix it and try again.

### The problem
| Case | What happens |
|---|---|
| The path is not a folder | The dialog closes, the start fails, the prompt is lost |
| You type a prompt, then pick a shell | The hidden text makes Create refuse |
| The save is refused after the worktree was made | The next Create is refused: it already exists |

### With it
- A path that is not a folder is refused in the dialog, with the fix.
- The prompt field stays visible while it holds text.
- A refused save no longer blocks your next try.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, mistyping a path | Lose your first prompt | Fix it in the dialog |
| You, changing your mind | Can be stuck on Create | Can try again |

## The dialog is called New session everywhere

Some messages and docs tell you to open New agent, but no dialog has that name. Every text you read will say New session.

### The problem
- The dialog says New session; the command list, Welcome, some errors and docs say New agent.
- One docs page says press Start, but the button is Create.

### With it
- One name, New session, everywhere.

### Who it touches
| Who | Today | With it |
|---|---|---|
| A new user | Looks for a dialog that is not there | Finds it by its name |

## New session: your first prompt reaches Orrery's agent

New session takes a First prompt for Orrery's own agent, then would drop it without a message. With this, the agent gets it.

### The problem
- On this computer the prompt would be lost for Orrery's own agent. Read in the code, not tried.
- A prompt prepared by a view, such as Start in a new session in Backlog, takes the same path.

### With it
- The prompt reaches Orrery's own agent, or waits in its input ready to send.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, starting Orrery's agent | The prompt would be dropped | It arrives |
| You, using other agents | The prompt is handed over | No change |

## Setup: change the address when the server does not answer

When your own model server does not answer, setup asks for the key again. It will name the address and let you try again or change it.

### The problem
- Setup says to check the key, though the server is what did not answer.
- The only way out is Esc, which loses the name and the address.

### With it
- It says to start the server at that address.
- You try again, or change the address, already filled in. A refused key still asks for the key.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with LM Studio, vLLM or another server | Start over | Fix it and go on |

## Your first prompt waits until a model is chosen

With no model set, a prompt you send is dropped or refused, and you type it again. With this, it waits and is sent after the setup.

### The problem
- Sending it opens the model picker and drops your text.
- With the picker already open, the prompt is refused.

### With it
- Your prompt is shown as waiting and sent once you choose a model.
- Press Esc and it goes back into the input.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New user typing early | Types the prompt twice | Types it once |
| You, with orrery -i and a prompt | The prompt is lost before setup | It is sent after setup |

## Missing provider errors name the command that fixes them

When a provider is missing, the error points to the wrong file or does not help. It will name the command that installs and sets it up.

### The problem
- One error points to a table in the wrong settings file and never names the command.
- Ask for one not installed, such as ollama, and you are told it is no provider.

### With it
- Both errors give the command that installs and sets up that provider.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New, starting with orrery run | Guesses what to do | Types the command shown |

## The trust question is asked once, on the real screen

On first run, the trust question comes as a plain numbered menu, and can come back. It will be asked once, on the trust screen, after the install.

### The problem
- A mistyped answer is dropped, and the question returns after the install.
- You are warned "not trusted" even when there is nothing to trust.
- The command it gives breaks on a folder with spaces.

### With it
- Install first, the folder untrusted, then one question. The plain menu names a wrong answer.
- A warning only when there is something to trust, with a command that works.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New, in a folder with instructions or setup | Plain menu, maybe twice | Asked once |

## First setup lists providers by name, with a description

Your first choice in the terminal is a list of bare ids, hardest first. It will show names and descriptions, with providers that need a typed address last.

### The problem
- The first provider listed is the hardest, and first asks you to name the setup.
- While the list downloads, up to 20 seconds, the screen only says working.
- If the download fails, providers are missing with no reason.

### With it
- A name and a description for each, ordered by name, the id still visible.
- It asks for a name only when the id is taken.
- It says loading providers, and says when the list cannot be read.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Every new user | Guesses from ids | Picks from descriptions |

## The welcome stops saying No provider yet

After you choose a model, the terminal welcome still says No provider yet. With this, it updates at once.

### The problem
- The message stays until you type your first message.
- Its hint is a shell command, with no word on how to run it there.

### With it
- The welcome refreshes when you choose a model, if it is still shown.
- The hint names /providers instead.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New user who just finished setup | Thinks setup failed or is unfinished | Sees an up-to-date welcome |

## Reload picks up your extension code changes

You edit the code of an extension, reload, and are told there is nothing to reload. With this, reload restarts what changed.

### The problem
- /extensions reload only looks at orrery.toml, not at your code.
- Mods are read only when the session starts.
- /ext restart runs the new code but keeps the old tool list.

### With it
- For a linked extension, reload sees changed files and restarts what changed.
- The new tool list is taken and mods are read again.
- Large build folders such as target are skipped.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension author | Edits, reloads, sees nothing new | Reload shows the edit |
| You, with a linked Rust extension | The whole target folder is read | It is skipped |

## ext test can call one of your tools

ext test only starts your extension, so ok does not mean a tool works. It will say so, and can call one tool without a provider or paid model.

### The problem
- The help says it runs the tests of your extension, but it only lists what it offers.

### With it
- The help and docs say what it really does.
- An option calls one tool with your arguments and prints the answer.
- A new extension shows that command as a step.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension authors | Cannot tell from ok that a tool works | Calls it and reads the answer |

## An extension that did not start says why

When an extension fails to start, you are not told the reason. With this, you see it and how to test the extension.

### The problem
- The message sends you to orrery ext ps, which lists only running extensions and needs a node.
- A load that fails at session start goes only to the log.

### With it
- The reason is shown to you.
- The message names orrery ext test, which prints the reason and the error output.
- One notice appears at the start of the session.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension author | Searches for the reason | Reads it |
| You, with a failing extension | May not notice it failed | Get one notice |

## ext pack prints the list entry and a working link

Publishing ends with a page you do not have, and you write the list entry by hand. ext pack will print it, with a link to the published page.

### The problem
- The last message points inside Orrery's own code, which you do not have.
- The placeholder description of a new extension passes every check.

### With it
- A link to the published page, and the entry ready to paste.
- ext check refuses the placeholder.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension authors | Write the entry by hand | Paste it |

## Packing, checking and installing extensions agree

Pack, check, install and the release template expect different things, so sharing an extension can fail. With this, they agree.

### The problem
| Case | What goes wrong |
|---|---|
| Windows row of the release template | It fails without a hand-made fix |
| Node row | Expects files and tools it does not set up, and the packed result cannot start |
| Python | The template has no row |

### With it
- Pack, check and install find the program the same way.
- What check accepts is what really starts.
- The template rows work.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension author | Hits failures when sharing | Packs and releases |
| Python author | Has no template row, and main.py is not looked for | It is found |

## A new extension packs and releases as it is

The extension that ext new writes is not ready to share. With this, it packs and releases as written, and ext dev is what you are taught.

### The problem
- A Rust one needs --lang to pack, and no release workflow is written.
- Its build step breaks in Windows PowerShell 5.1 and with a shared target folder.
- Two commands do the same thing: install --link and ext dev.

### With it
- ext new writes a complete manifest and a release workflow.
- The build step works everywhere.
- ext dev is taught everywhere; install --link stays for the workspace and scripts.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension author | Fixes the scaffold by hand | Shares it as written |
| You, using install --link in scripts | Works | No change |

## Help says what Orrery is and how to make extensions

The help of orrery opens with words for maintainers and never says how to create an extension. It will say what Orrery is, and what you can do.

### The problem
- The help for ext says inspect and manage, with no word on creating one.
- Internal decision numbers show in several helps.

### With it
- The help opens with what Orrery is.
- ext says create, test, pack and inspect, and the numbers are gone.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reading the help to find your way | Maintainer words | Plain words and next steps |

## Continue reopens each session's own conversation

Two sessions of one CLI in one folder can continue the same conversation, and messages can go missing. With this, each returns to its own.

### The problem
- After an update or a reboot, both take the most recent conversation of the folder.
- An app update does this by itself.

### With it
- Each session returns to its own conversation.
- When that is not known and the folder is shared, the app says so.
- This starts with Claude Code only.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, two Claude Code sessions in one folder | Can lose messages | Each keeps its conversation |
| You, with other CLIs | Plain continue | No change at first |

## Review comments stay with their session after restart

After a restart, your queued review comments can land on another session. With this, they follow their own session.

### The problem
- Comments are tied to a terminal number, and numbering starts again after a restart.
- It is rare, and the question before Send names who receives them.

### With it
- Comments follow their session by name, machine and folder.
- When nothing matches, they stay unassigned.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with comments queued during an update | They can reach the wrong session | They stay with yours |

## New worktrees get the files listed in .worktreeinclude

A new worktree lacks your local settings files, so the app or its tests fail until you copy them. Orrery will copy the ignored files you list.

### The problem
- A new worktree is plain git: ignored files stay behind.

### With it
- Files named in .worktreeinclude are copied, and the footer says how many.
- Only ignored files, never overwriting, skipping links. One file works for every agent.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, starting an agent in a new worktree | Copy files by hand | They are there |
| Your secrets | In one folder | Copied into more folders |

## Large MCP servers show all their tools

From a large MCP server only the first page of tools is read, with no message. With this, every page is read.

### The problem
- The missing tools are never mentioned.
- Esc on a local server sends a message the server probably does not understand, so it keeps working.

### With it
- All tools of the server are listed.
- Esc sends the standard MCP cancel message.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a large MCP server | Some tools are missing | All are there |
| You, with small servers | All tools show | No change |

## The model sees images that MCP tools return

A screenshot from an MCP tool would reach the model as text: it cannot see it and you pay the tokens. With this, it sees the image.

### The problem
- You ask the agent to check a page with a browser server, and it cannot look at the screenshot.

### With it
- The model can describe the screenshot.
- A model that cannot see images is told the image was left out.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, checking pages with a browser server | Pay for an unreadable image | The model sees it |
| You, on a model without vision | Gets the image as text | Gets a short note instead |

## An extension that declares an MCP server brings it

An extension can declare an MCP server, but installing it does not add the server. With this, the install brings it.

### The problem
- The declaration is read and only used for a label.
- You add the server by hand.

### With it
- The install shows the server when you consent, then adds it.
- Removing the extension removes the server.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension author | Asks users to add it by hand | Ships it |
| You, installing it | Set the server up yourself | See it and accept it |

## Links from the site and errors work

Some links land in the wrong place or on a missing page. With this, they reach the section they name.

### The problem
| Link | Where it goes today |
|---|---|
| How to open it, on a Mac that refuses the app | The top of Install |
| Two error messages about extensions | A missing page |

### With it
- The four broken links are fixed.
- The docs build fails if a renamed heading breaks a link from the site.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Mac user at first launch | Hunts for the steps | Lands on them |
| You, following an error link | Get a missing page | Reach the docs |

## The harness page only calls built in what is

The harness page says some extensions ship with orrery when a fresh install does not have them. With this, it shows what is true.

### The problem
- git, anthropic, ollama and subagents are shown as built in, but you must install them.
- Two other cards are invented samples with a raw price.

### With it
- Cards show the real install command.
- Real extensions replace the samples.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, choosing it for Claude or Ollama | Expect them to be there | Know what to install |

## Docs search shows the section and line that answer

Docs search only hides sidebar links, so an error you paste may lead nowhere useful. It will show the page, section and matching line, best first.

### The problem
- Your words must appear as one exact phrase, with no order and no excerpt.
- A hit opens the top of the page, even a very long one.

### With it
- Page, section and matching line, best first. Enter opens the section.
- All words must match; synonyms are still not found.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, stuck and searching | Scan a whole page | Land on the answer |

## Your agent can read the docs, page by page

You tell your agent to read the docs, but it finds one link and web pages only. It will get a list of every page, each also as plain Markdown.

### The problem
- The list made for agents has one link for all the docs.

### With it
- Every page listed with one line, each also in Markdown.
- The gain is speed, not better answers.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, asking an agent what Orrery can do | It works through web pages | It reads the right page |

## A network blip keeps your relayed machines

If reading the list of your relayed machines fails once, they are all removed. With this, the last list is kept.

### The problem
- A timeout or network blip counts as an empty list.
- Live connections end, while the agents keep running on those machines.

### With it
- A failed read keeps the last list.
- Only a real sign-out clears it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, working on a relayed machine | Lose it on a blip | It stays |
| You, signing out | The list is cleared | No change |

## A lost machine is noticed and comes back

After sleep or a network change, a dead machine can still read connected, or never come back. With this, it reconnects by itself.

### The problem
- A machine that fails its first try is never tried again.
- A lost one stops after about eight tries.

### With it
- The row turns to reconnecting within about 45 seconds and recovers.
- It also retries when the window gets focus or the machine shows online.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after sleep or a Wi-Fi change | See a dead machine as connected | It reconnects |
| You, on a server that bans repeated tries | Few tries | Many ssh tries could get you banned |
| You, with your own ssh option on the command | It applies | It still wins |

## A cancelled MCP call stops on the server

You press Esc on a slow MCP call, and the server is not told in a way it understands. With this, it is told to stop.

### The problem
- Local servers get a message that standard servers ignore.
- Remote servers get none.

### With it
- The standard cancel message is sent, after Esc and after a timeout.
- A server may still ignore it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, pressing Esc on a slow call | The server keeps working | It is asked to stop |
| Extension author | Gets Orrery's own message | No change |

## Pull requests view: review in a new worktree works

Opening a pull request in a new worktree may fail after the worktree is made. With this, the branch would be checked out there.

### The problem
- Seen by reading the code only: the view could be refused permission to run gh in the new folder.
- This must first be tried once to confirm it.

### With it
- Check whether the new worktree counts as a workspace.
- The branch is checked out in the new worktree.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reviewing in a new worktree | The step may fail halfway | The review opens |

## Profile and agent limits are applied, or refused

A profile that names its extensions, as the docs show, still loads them all. With this, the limit works or the docs stop promising it.

### The problem
- Only names starting with mcp. are used; other names are just displayed.
- A name that is not installed gives no message.

### With it
- The profile runs only the extensions it names, or the docs no longer promise it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a review profile | Get every extension anyway | Get what you named, or honest docs |
| You, whose profile works today | All extensions load | Could lose some if limits apply |
| You, turning one off by name | Works | No change |

## Your agent runs a command on your other computer

Your agent says "done", but it only tried on this computer. It can now run the same command on your other one, and look at the app's window there.

### The problem
```mermaid
flowchart LR
  a["The agent fixes a bug on Windows"] --> b["You push a half-done commit"]
  b --> c["You pull it on the Mac and run it"]
  c --> d["You tell the agent what is wrong"]:::bad
  d -->|"again, for each try"| a
```

### With it
```mermaid
flowchart LR
  a["The agent types: orrery on mac -- pnpm test"] --> q["Orrery asks you once"]:::new
  q --> m["The files go over, no commit"]
  m --> r["It runs on the Mac"]
  r -->|"output and a picture"| back["The agent sees it and fixes it"]
```
- The session shows a mark for each computer: passed, for exactly these files.
- One more edit, and the marks turn grey.

### What changes on screen
- The question, once

- The session's header

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with two computers | You carry every try by hand | You press Yes once |
| Any agent with a shell | Knows only this computer | One command to type |
| Your files | Pushed as half-done commits | Copied as they are, secrets stay here |
| Someone with one computer | – | A mark for tests passed here |

### Can a prompt do it?
Partly. An agent can type ssh itself. It cannot carry uncommitted files safely, ask you, or prove that the test passed.

### What it costs
Big. Two fixes for lost connections come first, and one trial on a real Mac.
- Commands run there with your rights, so a misled agent reaches a second computer.
- If the Mac shows nothing new in ten real changes, we stop.

## orrery eval does not really compare your profiles

orrery eval run with two profiles runs the same test double for both, so their agreement means nothing. With this, you are told.

### The problem
- The docs offer the option with no warning.
- The result shows agreement that was never measured.

### With it
- The docs and output say it, or two profiles are refused until the comparison is real.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, comparing two profiles | Trust a result that compares nothing | Know it is not a real comparison |

## The home page only promises what the app does

The home page promises things Orrery Desktop does not do. With this, it says what is true.

### The problem
| The page says | The docs say |
|---|---|
| Commit, push and pull request in one dialog | The dialog only shows changes |
| Answer every session from your phone | Only sessions of Orrery's own agent |

### With it
- The home page claims are corrected.
- The docs stop saying there is no folder picker, since they describe one elsewhere.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, deciding to install | Expect features that are not there | Know what you get |

## Errors name a command that exists

Some config errors tell you to run orrery config doctor, and no such command was found. With this, they name one that works.

### The problem
- You type the suggested fix and it does not help you.
- Two messages do this.

### With it
- Both messages name the command that does this today.
- A test can check that every command named in a message exists.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a config error | Follow a dead end | Get a working fix |

## The audit shows every change a rule makes

A default rule of an extension can change the input of a call without any record. With this, the audit shows it.

### The problem
- You look in the audit for why a call ran with another input and find nothing.
- The docs say every rewrite is recorded.

### With it
- The audit names the extension and the call, with a fingerprint and no values.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, checking what ran | The change is invisible | It is recorded |

## Send a failed pull request check to its agent

When a check fails on a pull request, you carry the log to the agent by hand. The session will show failing checks and send the log for you.

### The problem
- Open Pull requests, the check, its page, copy the log, find the session, paste.

### With it
- The session header shows its pull request and failing checks.
- Press to see the end of the failed log, then Send to the agent.
- GitHub only, nothing sent on its own.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with an open pull request | Copy and paste between two places | One press |

## Allowed commands stay allowed when you chain them

You allowed cargo test and git, yet a chained line with them can be refused. Each part will be checked on its own, and the strictest answer wins.

### The problem
- A line such as cd api && cargo test is refused, not asked.
- The refusal suggests allowing every command.

### With it
- The prompt shows the answer for each part; an unlisted part is asked.
- In run -p, only that part is refused and named.
- What Orrery cannot split safely stays as strict as today.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with narrow allow rules | Refused, or allow everything | Narrow rules work |
| Your safety | Strict | A splitting mistake could let a command through |

## Copy one code block of an answer, clean

Selecting a command from an answer takes the code border with it. You will type /copy and take just the block you want.

### The problem
- A selection with shift includes the border, and the copy key takes the whole answer.

### With it
- /copy lists the code blocks and the whole answer; Enter copies.
- With one block, it copies at once.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, wanting one command | Clean it up by hand | Copy it clean |

## The agent sees the view it is building

An agent writing a view cannot learn what it drew or why it failed. It will be able to ask, then fix and look again.

### The problem
- The error shows only inside the view, and what the view logs is lost.
- Orrery's own skill never mentions views.

### With it
- A command gives the state, the error and its file, recent lines and drawn text.
- Only for linked views in development, without pictures. A view's content may be private.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You or your agent, writing a view | Guess from outside | Read what happened |

## A new view opens in your editor without errors

A new view shows red lines in your editor and has no test. It will install cleanly, know the tags, and pass a sample test.

### The problem
- A new view has no package or TypeScript setup, and no test.
- The types of the tags exist only in Orrery's own code.

### With it
- Run pnpm install and your editor knows the tags.
- Three more files, and one sample test that passes. The types are loose.

### Who it touches
| Who | Today | With it |
|---|---|---|
| TypeScript developers, first minute | Red lines | A clean start |

## Paste or drop a file to a remote agent

With an agent on another machine, pasting or dropping a file is refused. The file will be sent over, saved there, and its path typed.

### The problem
- You are told to copy the file there, then type its path.

### With it
- One pasted image or dropped files, up to 20 MB, over ssh or the relay.
- Pasting an image works on Windows only today. The relay can read the file.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with an agent on a server | Copy the screenshot by hand | Paste it |
| A machine running an older Orrery | Refused | Refused, with the fix |

## The extensions page says which work with your agent

The extensions page does not say that many entries act only on Orrery's own agent. With this, it groups them.

### The problem
- With Claude Code you cannot tell what will do nothing for you.
- The page says all are for the harness.

### With it
- Two headings: works with every agent, and only for Orrery's own agent.
- When an entry does not say, the page shows not stated.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, using Claude Code or Codex | Can install something that does nothing | See it before installing |
| Extension authors with no group stated | No note | Shown as not stated |

## A plan limit does not invent a retry time

At the limit of a Claude plan you can read try again in 2s, which is not when the limit ends. With this, no time is invented.

### The problem
- The 2 seconds are Orrery's own waiting time, not the end of your limit.

### With it
- With no known end, no time is shown.
- You are told the end is not known and what to do.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, at the plan limit | Retry in vain | Know the end is unknown |

## Changes shows the repositories inside a folder

Start an agent in a folder that holds several repositories, and you lose Files, Changes and Review. Changes will list each repository, read only.

### The problem
- Changes says the folder is not a git repository.

### With it
- One group for each repository, one level down, up to a limit.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with api and web side by side | No changes shown | Sees both |

## Edits work on files with Windows line endings

An edit of several lines can fail on a file with Windows line endings. With this, it lands and keeps those endings.

### The problem
- The lines never match, and the error only says the text is not there.
- A replaced line can leave mixed endings.
- File results reach the model with every quote and new line escaped.

### With it
- Edits match whatever the line endings and keep those of the file.
- A miss shows the closest lines with numbers.
- The model reads code as written; still refused if several places match.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on Windows | Edits can fail | Edits land |
| You, with other files | Edits work | No change to matching |

## The conversation is on screen when you come back

Resume a session and earlier turns are not drawn, so you cannot see what was decided. The last turns will be there, above your input.

### The problem
- Resume says the turns are not drawn and names another command.

### With it
- The last 10 turns, tool calls folded, and how many are above.
- A line says resumed, the title and how long ago.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, coming back next morning | Run another command to recall | Read it on screen |

## Guards with a short tool name work or warn

A guard written for bash never matches, and every call passes silently. With this, it matches, or you are warned.

### The problem
- The real name is builtin.bash, and nothing tells you.
- Refuse rules fail the same way, while the docs for mods teach the short name works.

### With it
- bash means builtin.bash.
- Any other name no tool has gives one notice with the closest name.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension author | Guard is silently ignored | It works or warns |
| You, with a dead guard installed | Calls pass | It starts to act |

## Stopping a session stops what it started

Stop ends only the session's own process, so a server it started could keep your port. Stop will end everything it started, and name what survives.

### The problem
- A program that detached can live on, and then no longer shows in Performance.

### With it
- Stop and Delete end all of it; survivors are named, with End them.
- Some programs are detached on purpose.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after Stop or Delete | May find port 3000 taken | The port is freed |

## Pasting too much text gives advice that works

After a paste over 1 MB, the terminal tells you to @mention a file, but it has no @. With this, the advice works.

### The problem
- Following the message gets you nowhere.

### With it
- The message says to save the text to a file and give its path.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, pasting very large text | Follow advice that fails | Follow advice that works |

## The docs match what the code does

Several pages about permissions, launchers, views and settings are wrong or incomplete. With this, they match.

### The problem
- Permissions are missing from the reference and from an error message.
- Some statements on keys, views and notifications are wrong or missing.
- The docs say you grant each permission; the terminal asks once for all.

### With it
- The listed pages are corrected.
- A test compares the permission table with the code.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension author | Misses permissions | Sees them documented |
| You, reading the docs | Are misled | Read what happens |

## Done says what the agent answered

Every done message looks the same, so you must open each session. It will show what Claude Code answered or asked.

### The problem
- The message says api is done, with a folder path.

### With it
- It says: api is done: Two approaches work. Which do you prefer?
- Claude Code only; other cases keep today's words. A switch turns it off.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with four sessions | Visit each one | Know which needs you |
| On a locked or shared screen | No answer shown | Private text could show |

## A background command calls the agent back when done

A long command ends after the agent's turn, nobody tells the agent, and work stops. Its result will start a new turn.

### The problem
- Only your screen is told how the command ended.
- orrery run -p ends without waiting for it.

### With it
- The agent gets the command, exit code, last lines and log path.
- It stops repeating after three failures in a row.
- It can spend money while nobody watches.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, running long builds or tests | Nudge the agent yourself | It carries on |

### Can a prompt do it?
No. Nothing starts an agent again once its turn has ended.

### What it costs
Medium. Nothing has to come first.
- It can spend money while nobody watches. Three failures in a row end that.

## Writing no longer destroys unreadable characters

An agent can rewrite a Windows-1252 or UTF-16 file and lose every accented letter. With this, such a write is refused.

### The problem
- Reading replaces what it cannot decode and does not say so.
- Editing refuses and advises replacing the whole file, which then writes anyway.

### With it
- Reading says that some characters are missing.
- Writing refuses to replace such a file and names a way that keeps the encoding.
- Editing stops advising that replacement.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with older projects | Can lose letters unasked | The file stays untouched |
| You, wanting it replaced anyway | Write does it | Write refuses |

## Quickstart works with only the desktop app

Quickstart fails for a newcomer with only the desktop app, or using PowerShell. With this, copy and paste works.

### The problem
- The app does not put orrery on your PATH, so the first command is not found.
- The key command shown does not exist in PowerShell.

### With it
- Two lines at the top: use a shell session in the app, or install the harness.
- A PowerShell line, and how to keep the variable.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Newcomer with the app only | Stops at the first command | Reaches a first answer |
| Newcomer in PowerShell | The key line fails | Has a line that works |

## An empty search says what it did not search

Your agent says a function does not exist, when it sits in an ignored folder. An empty search will say that ignored files were skipped.

### The problem
- The search answers no match, with no word on what it skipped.

### With it
- Only when nothing matched: one line on ignored entries and how to search them.
- It also says how many files were not text.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You and your agent | Trust a wrong no | Search the ignored folder too |

## New session offers Grok Build, beside Cursor

Cursor's install page now leads to Grok Build, which New session has no launcher for. You will get one, and Cursor stays if you have it.

### The problem
- The new command is grok; the older Cursor command is called legacy.
- Cursor probably still finds the new install, under the old name, with old models.

### With it
- A launcher for grok, with resume, continue, model and effort.
- Cursor stays, with a name and link that say what it is.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New to Cursor | Installs Grok, sees old names | Picks Grok Build |
| Cursor users | Use Cursor | Keep it |

## Continue reopens your conversation with Orrery's agent

In the desktop app, Continue for Orrery's own agent always starts a new conversation. With this, you get yours back.

### The problem
- Closing the app or restarting its background service does the same.
- The earlier conversation is kept, but nothing in the app shows it.

### With it
- The session remembers its conversation and reopens it.
- A new one starts only when the old one is gone.
- Until then, Continue is hidden for this agent.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, coming back the next day | Start from nothing | Find your conversation |
| You, using other agents | Their own Continue | No change |

## Orrery knows the real window of a local model

With Ollama, LM Studio or vLLM, Orrery assumes far more room than the model may have. With this, it uses the real size.

### The problem
- It assumes 128000 tokens; Ollama is really run at 16384.
- Old turns are not shortened in time, and the footer is wrong.
- Past the limit, Ollama silently drops the oldest messages, your request first.

### With it
- Orrery asks for and uses the real window.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on a local model | Can lose your request unnoticed | Turns are shortened in time |
| You, on other providers | Current behaviour | No change |

## A tool call cut at the output limit says so

When a large write is cut off, the model is told its format is bad and may repeat it. With this, it learns why.

### The problem
- It is never told the output limit was hit, so it can send the same too long call again.

### With it
- The model is told the limit cut the call, and to write smaller parts.
- You are told about the maxOutputTokens setting.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, asking for a large file | Can watch repeated failures | It writes in parts |

## Worktrees warns before deleting a folder in use

Delete in Worktrees does not say that an agent still works in that folder. The question will say so.

### The problem
- The view knows which agents are there, but the question of Delete does not say.
- Except on Windows, the folder goes from under the agent.

### With it
- Delete says when an agent runs in that folder.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, cleaning up worktrees | May delete under a working agent | Are told first |

## A run says what it was refused

A nightly job can look green though its main step was refused. The run will list every refused call, and can fail on any.

### The problem
- Only the last tool call decides failure: refused, then a harmless read, is success.

### With it
- It says how many calls were refused, which, and the rule to add.
- With --fail-on-denied, any refusal fails the run. The default stays.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with scheduled or scripted runs | Dig through events | See it at once |

## orrery attach -p fails when the run fails

A script using attach -p would see success even when the run fails or the connection drops. With this, it sees failure.

### The problem
- The same applies to attach --json.
- This was read in the code, not run.

### With it
- The same exit codes as run -p.
- One more code for a lost connection, written in the docs.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, scripting attach | The script would go on | It stops on failure |

## Review shows the branch's work, committed or not

Once your agent commits, Review says there are no changes and you cannot comment. It will show everything since the branch left the default branch.

### The problem
- Review and Changes compare with the last commit only.

### With it
- A switch: Whole branch or Since last commit.
- The header names what you compare with.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with an agent that commits | Nothing to review | Comment on all of it |

## Delete session and worktree checks before stopping

Deleting a session with its worktree can stop the agent and then fail. With this, it checks first and stops nothing if it cannot work.

### The problem
| Case | What happens |
|---|---|
| Work not committed | Refused, but the agent is already stopped |
| Commits nobody merged or pushed | The session points at a missing folder |
| Shared folder or submodule | Refused after the stop |
| Ignored files such as .env | Deleted without a word |

### With it
- It checks first and says how many files are at stake.
- For unmerged commits it offers Delete, keep the branch.
- It waits for the agent to end, and warns that ignored files go too.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, running several attempts | Can be left half deleted | Nothing stops unless it can work |

## Text piped into orrery run is read

Pipe a diff or log into orrery run -p and it is ignored without a word. It will join your message as an attachment.

### The problem
- The model answers without the text, unless you save it to a file first.

### With it
- The text joins as a labelled attachment, under the usual size limits.
- Your prompt stays the instruction.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, piping into orrery run | A temporary file and --attach | Just pipe it |

## What you typed is never lost

Clearing or replacing a half written message can lose it for good. With this, the up arrow brings it back.

### The problem
- ctrl c, ctrl u, the command palette or editing an old prompt can erase your draft.
- A question from the agent can take the box and send your draft as the answer.

### With it
- Whatever is replaced or cleared comes back with the up arrow.
- A question gives your draft back when it closes.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing long messages | Retype what was lost | Get it back |

## Extension doc examples work when copied

Some examples in the extension docs do not do what they say, sometimes silently. With this, they work when copied.

### The problem
- Some do nothing without a word, such as a rule setting the wrong field.
- Others are refused at load or should not compile.
- Some behaviour is not written anywhere.

### With it
- The examples are corrected.
- The unsaid behaviour is documented.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension author, or their agent | Copies broken code | Copies working code |

## The extension page shows what is really asked

The site misstates what an extension asks for and how you accept it. With this, you can judge trust on true facts.

### The problem
| The site says | In fact |
|---|---|
| You accept each permission | One answer covers all |
| Every permission reads anything | Git asks to start only git and gh |
| No capability, when the information is missing | The author did not say |

### With it
- The texts say what is true, including one yes for all.
- Each permission shows its real scope.
- The publish steps and filter wording are corrected.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, deciding whether to trust | Judge on wrong facts | See what is asked |
| Extension author | Told to use a removed publish route | Given the current one |

## Reply to the last answer in your editor, quoted

Answering several points of a long plan means scrolling and remembering. /reply will open the answer, quoted, in your editor.

### The problem
- By the third point, you scroll back to recall it.

### With it
- /reply opens the last answer, quoted, in your VISUAL or EDITOR editor.
- Saving puts the text in the input, not sent.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, answering a long plan | Type from memory | Write under each point |

## Add a machine finds Orrery after installing it

After a good install on your Linux box or Mac, the app can say Orrery is not there, again and again. With this, it finds it.

### The problem
```mermaid
flowchart LR
  install["Install puts Orrery in your home folder"] --> look["The app looks over ssh"]
  look --> missing["Not found: Install again"]:::bad
  missing --> install
```
- orrery machine add fails too, and agents installed there should not be found either.

### With it
- The usual install folders are also tried, and the found path is kept.
- Agents on that machine get your normal PATH.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, adding a box as a normal user | Loop on Install | It connects |
| You, installed system-wide | Works | No change |

## Find in the conversation

In a long full-screen session you cannot search for an error or command seen earlier. You will press ctrl f and find it.

### The problem
- The only search, ctrl r, looks through your own prompts.

### With it
- ctrl f searches prompts, answers and tool output, folded ones too.
- Enter goes to older hits, Esc returns where you were.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, two hours into a session | Scroll and hunt | Jump to it |

## Orrery says when it skipped your CLAUDE.md

With AGENTS.md and CLAUDE.md in one folder, only AGENTS.md is read, and nothing says so. You and the model will be told.

### The problem
- What you wrote in CLAUDE.md is silently missing.

### With it
- The model is told it was not loaded, and to read it if needed.
- The context view and the trust question show it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in a repository set up for Claude Code | Do not know it was skipped | See it |

## A node open to your network answers locally

A node opened to your network would refuse commands from its own machine. With this, they work.

### The problem
- status, down and agent hooks are refused, and down ends the node without closing its runs.
- With a node already running, --listen is ignored but success is reported.

### With it
- Commands on the same machine connect locally.
- A different --listen says how to restart.
- The security check stays as strict.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, attaching from a second computer | Local commands fail | They work |

## On a Mac, pasting a screenshot reaches the agent

On a Mac, pasting a screenshot into Claude Code in the desktop app is refused. With this, the agent gets the image.

### The problem
- The app takes ctrl v and cmd v itself, then says to save the image and drag it.

### With it
- The pasted image is saved and its path is typed for the agent.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Mac user | Saves and drags the image | Pastes it |
| Windows user | Pasting works | No change |

## Open any session of the app from any terminal

A session you started in the app can be reached only in the app. Type one command in any terminal, also over ssh, and go on there.

### The problem
| Where you are | Can you reach the session? |
|---|---|
| In the app | Yes |
| In a terminal beside your editor | Only a session of Orrery's own agent |
| On a laptop, over ssh | Only a session of Orrery's own agent |

### With it
- `orrery attach shop` shows the session live, whatever agent runs in it.
- You type in it as if you sat in front of the app.
- One key leaves it, and it goes on running.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in a terminal | Go back to the window | One command |
| People who use tmux to be safe | Keep important work out of the app | Can start it in the app |
| Someone who stays in the app | – | Sees no change |

### Can a prompt do it?
No. It is about reaching a running program, not about asking an agent for something.

### What it costs
Medium. Nothing has to come first: the part that keeps the sessions can already do it.
- Two windows of different sizes show one session: which size wins must be settled.
- It cannot take over a program that was started outside Orrery.

## Choose the text size of the terminal

The terminal text in the app has one small size, with no setting or zoom. You will set it, and change it from commands.

### The problem
- Only scaling your whole system makes it bigger.

### With it
- A row in Settings, Terminals, also written in your settings file.
- Commands for bigger, smaller and reset. The font itself cannot change yet.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on a 4K screen or with tired eyes | Scale the whole system | Change only the terminal |

## One stuck session does not stop typing elsewhere

A long paste into an agent that stops reading could freeze your other sessions. With this, only that session waits.

### The problem
- All local sessions share one connection, so keys and output elsewhere could stall.
- This was read in the code, not run; Windows may absorb more.

### With it
- Only the stuck session waits.
- It says the program does not read what you type.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several sessions | All could freeze | The others keep working |

## Slow commands in a view end with their result

A slow push or a new worktree of a large repository would fail after 30 seconds while the work goes on. You get the real result.

### The problem
- After 30 seconds the app says it got no answer, though the command still runs.
- On Windows, a view would not find commands npm installed, such as pnpm.

### With it
- A long command ends with its real result.
- A view can run pnpm test on Windows and on a Mac.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Users of Worktrees, Pull requests and Changes | A slow command can look failed | See how it really ended |
| Authors of views | pnpm test would fail on Windows | It runs |

## Performance shows finished agents, with a Stop button

Finished agents keep their memory, and Performance neither says since when nor lets you stop them. It will do both.

### The problem
- You must find the session, then press Stop there.

### With it
- Done since, for each session.
- Stop right there; Continue brings the conversation back.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with many sessions on one laptop | Memory held by finished agents | Free it in one place |

## Private GitHub extensions install and show new versions

You cannot install your extension from a private repository, even with a token. New versions of repository installs are not marked. Both will work.

### The problem
- The download uses the public address of the file, which refuses a private repository.
- After install, an extension installed from a repository is never marked as having an update.

### With it
- Your token opens your private repository.
- A newer release shows as an update.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Authors keeping an extension private | Cannot install it | Install it with a token |
| Anyone who installed from a repository | No update is shown | New releases show |

## Answer your agents from your phone

You go out, and an agent waits for a yes until you are back. Open a page on your phone: read the command, press Allow, and see what another agent has built.

### The problem
```mermaid
flowchart LR
  go(["You go out"]) --> a["Claude Code asks a question"]
  go --> b["Pi is done"]
  a --> w["Both wait until you are at the desk"]:::bad
  b --> w
```

### With it
```mermaid
flowchart LR
  a["An agent needs an answer, or is done"] --> p(["A page on your phone shows it"])
  p --> y["Allow, Deny, Stop or a message"]:::new
  p --> o["Open what it built, live"]:::new
  o -->|"a note under the page"| t["The agent's next task"]
```
- No Orrery app and no account: a page over your own private network.
- You decide for each phone: only answer, or also write.

### What changes on screen
- Phone, a session that needs you

- Phone, your sessions

- Phone, what an agent built

- Settings, Phone

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, away from the desk | Agents stand still | You answer in a minute |
| Users of Claude Code | – | Allow and Deny from the first day |
| Users of other agents | – | You see them; answers come later |
| Someone who finds your phone | – | Can never type in a shell; you end its key |

### Can a prompt do it?
No. An agent cannot show you its question on your phone, or take your answer from there.

### What it costs
Big. Five fixes to questions and marks come first.
- It opens a door on your computer: off until you turn it on, and never open to the internet.
- You need a private network such as Tailscale.

## Allow shows the command you are allowing

Answering from Needs you, you only see that Claude wants to use Bash. You will see the command itself before you press Allow.

### The problem
- Allow is blind unless you open the session, and the row comes seconds late.

### With it
- The row shows the project, the tool and the command, then Deny and Allow.
- A cut command says so. Claude Code only, at first.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, answering from the list | Allow blind, or open the session | Read, then answer |
| Secrets in commands | Not in the row | In the row, not system notifications |

## Naming a model of another provider is refused clearly

An extension or agent that names another provider's model gets it sent to yours, where it fails. You would be told why instead.

### The problem
- A cheap model named this way falls back to your main model, without a word.
- You then pay for the expensive one.

### With it
- It is refused: your session runs on one provider, name one of its models.
- The docs page says the same.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension authors | The call fails | Learn what to name |
| You, paying for the session | The expensive model can be used silently | It is said |

## orrery replay says it leaves out subagent work

You replay a session to see what a subagent did, and it is not there, though the docs promise every frame. You would be told it is left out.

### The problem
- Only the main conversation is replayed.

### With it
- A line says how many branches were left out, and the docs page says so.
- An option to include them could come later.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, checking a subagent | It is silently missing | Told it was left out |
| A script reading the replay | Takes it as complete | Gets a warning line beside it |

## Docs: comment on Claude Code plans in Files

To change two points of a long plan, you type them from memory. A short recipe will show how to comment on the plan in Files.

### The problem
- Nothing in the docs tells you the plan can be a file you comment on.

### With it
- Set plansDirectory to ./plans in your project's Claude settings.
- Comment on the plan in Files; your notes go back as one message.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, using Claude Code in the desktop app | Retype points | Comment on them |

## Quit asks about files you have not saved

Only the close button asks about unsaved files. Other ways out would close the app and lose your change. All of them will ask.

### The problem
| Way out | Asks first? |
|---|---|
| The close button | Yes |
| cmd Q on a Mac | No, the change would be lost |
| Quit in the tray on Windows | No, the change would be lost |

### With it
- The same question on every way out, an update included.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Anyone with an unsaved file | Can lose the change | Is asked |
| Anyone with running sessions | They end without a question | Is asked |

## On a Mac, the menu says Orrery

The menu bar of the Mac app reads nsh and Quit nsh. It will read Orrery.

### The problem
- The app gives no name when it starts, so another one is put in the menu.

### With it
- The menu shows Orrery.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Anyone using the app on a Mac | Reads nsh | Reads Orrery |

## The Mac app opens despite a stuck shell profile

A program started in the background by your .zshrc can keep the app from ever opening. It will open after a short wait.

### The problem
- The app reads your shell settings before showing any window, and can wait for ever.

### With it
- It opens after the limit, with the usual PATH.
- The log says why.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Mac users with such a profile | The app never opens | It opens |

## Mac banners when an agent you watch finishes

On a Mac you would get a banner for the agent you are already watching, though the docs promise never. You get none.

### The problem
- Outside Windows, the app never thinks you are looking at it.

### With it
- No banner for the agent you are watching.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Mac users watching an agent | Get a needless banner | Get none |

## On a Mac, Option types your keyboard's characters

In the Mac terminal, Option would not type characters such as the at sign on a German keyboard. Your keyboard's characters will work.

### The problem
- Option with a letter is always sent as a shortcut, a rule made for Windows.
- You would have to paste the character.

### With it
- Option types the characters of your keyboard, and follows a change of layout.
- A setting, option-as-alt: true, false, left or right.

### Who it touches
| Who | Today | With it |
|---|---|---|
| German or Polish keyboard users on a Mac | Would paste characters | Type them |
| Anyone using Option as a shortcut | It works | Can set it in the config |

## Mac command keys work on the first day

On a Mac, cmd T does nothing and cmd W closes the whole window, or asks to. With no preset written, Mac keys will apply.

### The problem
- The default main key, ctrl space, switches keyboards on a Mac that has two.
- Settings names it wrongly as Ctrl+B.

### With it
- cmd T opens New session, cmd W closes the pane.
- shift cmd W closes the window.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New Mac users, say from iTerm2 | Keys do the wrong thing | Keys they know |

## Screen reader mode asks its questions as numbered lines

With screen reader mode on, the question to trust a folder and the model list are not shown. They become numbered lines you answer.

### The problem
- You get an empty box when asked to trust a folder.
- The lists for model, session and extensions are not shown either.

### With it
- Lines such as: trust this folder, 1 yes, 2 no. Type a number.
- The same for models and sessions, each printed once and whole.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Blind users with a screen reader | Cannot answer these questions | Answer with a number |

## Agent text stays readable on the light theme

Colors made for a dark screen can be nearly invisible on the light theme. Text too close to its background will be adjusted until it reads.

### The problem
- White and faint text on a light background are very hard to read.

### With it
- Only text is adjusted, on both themes; a key turns it off.
- It changes colors the program chose, so text art can shift.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on the light theme | Strain to read | Read it |

## The way back to a session reads on white terminals

On a light terminal, the line that says how to resume your session is nearly invisible when you quit. You will be able to read it.

### The problem
- The summary is printed in near white, on your white background.

### With it
- It uses your terminal's own text colour, only bold or faint.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on a light terminal | Cannot read the resume line | Can read it |

## One key shows the next agent that needs you

From your editor, you hear an agent waits, then hunt for the window and session. One key will bring you there.

### The problem
- You find the window first, then the session.

### With it
- A global key, off until you set it, opens the longest waiting session.
- Press again to hide Orrery. Any agent, Windows and Mac.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, working with three agents | Hunt for the session | One key there and back |

## Light terminals are readable from the first start

On a light terminal, orrery can start with near white text you cannot read. It will start with a light look there.

### The problem
- The dark colours are used on many terminals whatever their background.
- The way out, ORRERY_THEME=paper, is only in the docs.

### With it
- A light terminal gets light colours at the first start.
- A theme you chose yourself always wins.

### Who it touches
| Who | Today | With it |
|---|---|---|
| New users on a light terminal | Would not read the first screen | Read it |
| Anyone who chose a theme | Their theme | No change |

## What a view stored survives a damaged file

If a view's stored file were damaged, your waiting review comments would be erased by the next save. The file is kept and you are told.

### The problem
- A file that cannot be read counts as empty, and is then written over.
- Two running copies of the app would overwrite each other's changes.

### With it
- A damaged file is set aside and reported.
- Saving is made safe against both cases.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with comments waiting in Review | Could lose them all | The file is set aside |

## Two settings changed at once are both kept

If two places change your config.toml at the same moment, one change could be lost without a word. Both will be kept.

### The problem
- One session and another, or the app, can write over each other. The moment is probably short.

### With it
- Changes wait their turn, so both are saved.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a session and the app open | A change can vanish | Both are kept |

## A view knows when an agent is working or done

A view you write cannot tell if an agent is working or done, only that it runs. It will get that state.

### The problem
- A board or a view that refreshes after a reply cannot know the reply ended.
- A plain JSON mod is told, but code is not.

### With it
- A new field says working or done; existing views keep working.
- Only Claude Code reports it well today.

### Who it touches
| Who | Today | With it |
|---|---|---|
| View authors | Only see running | React when a reply ends |

## Use orrery with the ChatGPT plan you already pay for

You pay for ChatGPT and have no API key, so you cannot send a first message in orrery. Sign in with ChatGPT and start typing.

### The problem
| You have | Can you start? |
|---|---|
| An API key | Yes |
| ChatGPT Plus and no key | No: a key is the only way in |

### With it
```mermaid
flowchart LR
  p["Open /providers"] --> s["Sign in with ChatGPT"]:::new --> b(["You approve in the browser"]) --> m["Pick a model and type"]
```
- `/model` says that it uses your ChatGPT plan.

### What changes on screen
- Terminal, /providers and then OpenAI

### Who it touches
| Who | Today | With it |
|---|---|---|
| Someone new, with a plan | Stops at the first screen | Types a message in a minute |
| Someone with a key | Works | No change |
| Someone on a server without a browser | Needs a key | Still needs a key |

### Can a prompt do it?
No. It happens before there is an agent to ask.

### What it costs
Big. Nothing has to come first.
- OpenAI calls it a preview, and does not say clearly which plans count.
- Some tools are refused on a plan.

## Welcome offers the folders you used with Claude Code

You already have projects in Claude Code, but Orrery Desktop opens empty. Press one button, tick your folders, and continue your last conversation there.

### The problem
- Welcome shows none of your projects.
- You add each folder and session by hand.
- Import knows only the old app and cmux.

### With it
```mermaid
flowchart LR
  w["Welcome"] --> b["Show the folders you used with Claude Code"]:::new --> t(["You tick some"]) --> c["Continue opens the last conversation"]
```
- Up to five folders of the last 14 days, none ticked.
- Nothing is read before you press.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Someone new, with Claude Code | An empty app | Their own work, in a minute |
| Users of other agents | An empty app | No change for now |
| Someone who does not want it | – | Does not press: nothing is read |

### Can a prompt do it?
No. It is the first screen, before any agent runs.

### What it costs
Big. Nothing has to come first.
- It reads the files where Claude Code keeps its sessions, and those can change.
- Only the last conversation of a folder comes over, not a list of all.

## An imported Codex conversation reopens itself

After an import, continuing a Codex conversation would open the folder's last one instead. You get the one you picked.

### The problem
- The dialog says it continues your conversation, but the last one opens, without a word.

### With it
- Codex opens the conversation you picked.
- An agent that cannot do that says so before.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Anyone importing Codex sessions | May get another conversation | Gets the right one |

## One long task goes on when memory fills

A large task you leave running would stop once it alone fills the model's memory. Its older steps are summarized and work goes on.

### The problem
- Only what came before your current request can be shortened.
- The run stops, and nobody is there to send another message.

### With it
- Finished steps are summarized; your request and latest steps stay word for word.
- A marker shows it happened.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, leaving a large task | It would stop | It goes on |
| Users of small local models | Hit this first | Go on too |

## Your own words survive a shortened conversation

When a long conversation is shortened, a rule you gave can be lost in the summary. Your messages will be kept word for word beside it.

### The problem
- A model writes a free summary, and nothing checks what it keeps.
- A rule given with /compact is gone at the next automatic shortening.

### With it
- Your newest messages stay, within a share of the window, with context for short replies.
- The marker says how many were kept.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in long tasks | Repeat your rules | They stay |

## Summaries use your current model and are never cut

In a long session, the summary still goes to the model you started with, and a cut summary would be saved as whole. Both are fixed.

### The problem
- After /model, the old model still writes and bills the summary.
- The list of changed files loses those from before the last summary.

### With it
- The model in use writes the summary.
- A cut one is asked again, or you are told.
- The list keeps earlier files.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after switching model | Billed by the old one, or stuck | The new one does it |
| Anyone in a long session | May lose details silently | Is told |

## A new worktree is set up before the agent starts

Every new worktree starts without your packages, so you install in each one, or the agent finds out by failing. Say once what to run, and Orrery runs it first.

### The problem
```mermaid
flowchart LR
  n["Four agents, four new worktrees"] --> e["Nothing is installed in any"]:::bad
  e --> y(["You install four times"])
  e --> a["Or each agent fails first"]
```

### With it
- New session shows one line, Prepare, filled in from your lockfile: `pnpm install`.
- You accept or change it once for each repository.
- It fails? You see the last lines, Try again and Start anyway.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with parallel tasks | Install in every worktree | Say it once |
| Your agents, of any maker | Spend their first minutes on failing | Start in a folder that works |
| Someone who came from another app | Writes the setup again | Orrery reads that app's setup file |

### Can a prompt do it?
Partly. Each agent can install by itself, but you pay for that every time.

### What it costs
Big. Copying your local files into a new worktree comes first.
- A repository could bring a harmful command: you see it and say yes before it runs.
- It works on this computer only, with one command for each repository.

## A new branch says where it starts, or main

New session starts new branches from whatever is checked out, without saying. You will see the start point and can choose the main one.

### The problem
- On an old feature branch, four new agents all start on old code.

### With it
- From: your current branch, or origin/main with the age of its last fetch.
- Nothing is fetched for you.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, starting agents on new branches | May start on old code | See and choose |

## Worktrees shows each branch against main

After you merge one branch, you cannot see which others still fit. Worktrees will say how far behind main each is, and if it conflicts.

### The problem
- Worktrees compares only with a remote branch, so new branches show no upstream.

### With it
- For each: 3 behind main, fits, or conflicts in 2 files.
- Checked against origin as last fetched, without touching your files.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with four agents merging in turn | Find conflicts at merge | Know before |

## A slow local model is not cut off

A local model that needs over five minutes before answering fails, and your request is sent again. It gets more time and says what it does.

### The problem
- You only see thinking and a timer, whatever the model is doing.

### With it
- You see loading, then reading, with the size.
- A longer wait is allowed for a model on your computer, starting with Ollama.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Users of local models | Fails after five minutes and retries | Waits and shows progress |

## A model that answers nothing is reported

If a model returns nothing, orrery run would print an empty line and report success. You and your script are told it failed.

### The problem
- An earlier piece of text can even be passed off as the answer.

### With it
- It says the model answered nothing: continue, or try another model.
- Your script gets a failure code.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Scripts using orrery run | See success with no answer | See a failure |
| Users of small models | An empty line | A clear message |

## Ollama thinking models keep their thinking between tools

A thinking model in Ollama loses its reasoning after each tool and starts again. It gets the reasoning back with the results.

### The problem
- Orrery drops the thinking before the next step, though Ollama asks to return it.

### With it
- The thinking of your current request goes back with its tool results.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Users of thinking models in Ollama | The model starts over | It carries on |
| Users with a small memory window | More free room | Less room during a request |

## Orrery uses the MCP servers your project has

A project set up for Claude Code has MCP servers that Orrery ignores without a word. It will use them, after you trust the project.

### The problem
- The shared project file, .mcp.json, is never read.

### With it
- The trust question names the servers, and they work.
- Your own settings win; a server with an unset variable is skipped, and says so.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in a colleague's repository | Servers missing | Servers work |

## A project's unavailable model is refused with the fix

A project can set a model your provider does not have, and it is sent there anyway. It will be refused by name, with the way out.

### The problem
- Nothing checks that your provider has the project's model.
- The automation guide never says to trust the folder, so project settings are skipped.

### With it
- The error names the model and the fix.
- The guide shows the trust step.

### Who it touches
| Who | Today | With it |
|---|---|---|
| A colleague on another provider | Gets the wrong model sent | Is told the fix |
| Anyone running Orrery in automation | Project settings quietly skipped | Knows to trust the folder |

## New session offers Codex models that exist

When you pick Codex, most models in the list are retired or going. You will get today's models.

### The problem
- The Copilot list also misses Opus 5.6 and Sonnet 5.6.

### With it
- Today's Codex models are listed, each one tried once.
- The list will age again over time.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Codex users signed in with ChatGPT | May pick a dead model | Pick a working one |
| Copilot users | Newer models missing | Listed |

## Orrery says which MCP server fails, and the fix

An MCP server that misses a program or variable is skipped silently. You will be told at start which one, why, and how to fix it.

### The problem
- The reason goes to a log nobody opens, so the agent works without the tools.

### With it
- One line at start for each failed server, with reason and fix.
- /mcp shows the same reason.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in your team's repository | Cannot tell why tools are missing | Fix it at once |

## Type a model that is not in the list

New session offers a fixed list of models, so today's new one or a gateway model is missing. You will type its id.

### The problem
- The list can be months old, and some agents offer no model at all.

### With it
- Choose Other, type the id, then Create. Used ids are offered again.
- The same in Settings. A typo fails in the agent itself.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, wanting a new or gateway model | Not in the list | Type it |

## Edit session applies the model and effort you pick

Edit session lets you change model and effort, then ignores them. Your pick will apply at restart.

### The problem
- The restart starts without them, and changing only the model restarts nothing.

### With it
- Your pick is used at the restart.
- Changing it offers to restart.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Anyone changing a session's model | The change is ignored | It applies |

## Files asks before writing over the agent's changes

You edit a file, the agent changes it, and Save all erases the agent's work without asking. You will be asked first.

### The problem
- Restore this version does the same, though the docs say nothing is lost.
- On Windows, one file can open twice with two different edits.

### With it
- If the file changed on disk, you are asked.
- The disk version is kept in history before being replaced.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, editing beside an agent | Its work can vanish | You decide |

## Replace changes only what search showed

On very long lines, replace changes more than the count showed. Search also misses files starting with a dot. Both will be fixed.

### The problem
- A very long line is not shown, but every match in it is replaced.
- Files such as .env.example are never found.

### With it
- Long lines show around the match with their true count, or are left out and reported.
- Dot files are found, except .git.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Anyone replacing in minified or JSON files | Unseen changes | Sees what changes |
| Anyone searching project settings | Dot files missing | Found |

## Jump through the places the agent names

The agent names files and lines, and you find each one by hand. One key will list them, and Enter opens the file at its line.

### The problem
- For each: open Files, find the file, type the line.

### With it
- A list of places on screen, newest first, opening beside the session.
- Next and Previous walk the rest; seen ones are ticked.
- Only existing files; in full screen, only what is visible.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, checking an agent's work | Find each place by hand | One key, then Enter |

## Your own agents work in the background, together

Ask your own agents for three reviews and they run one after another while you wait. All will start, and report as each ends.

### The problem
- The waits add up.
- After 5 minutes the wait is cut, and the report seems to reach nobody.

### With it
- They run side by side and you keep talking.
- A command you type still waits, without the cut.
- The main agent may go on before a result it needed.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with your own reviewer agents | Wait for the sum | Get reports as they come |

## The cost shown includes the helpers

The cost on screen counts only the main agent, so helpers can spend far more than you see. You see them included.

### The problem
- A spending limit counts helpers, so a run can stop while showing less than the limit.

### With it
- The cost shows the helpers' share, such as 1.42 dollars, helpers 0.97.
- Each task row shows cost and model.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, using helpers | See too low a cost | See what was spent |
| Scripts reading the total | Read the main agent's cost | May get a separate field first |

## Esc stops helpers, and the screen tells the truth

With helpers running, Esc does nothing and some of what you see is wrong. Both will behave as said.

### The problem
- The effort you ask for helpers is said to apply but is never set.
- A long report is cut with only three dots, and you lose its end.

### With it
- Esc stops the helpers that work.
- Effort and helper names are true.
- A cut says where the rest is.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, running helpers | Cannot stop them with Esc | Can |
| You, reading a long review | End is lost | Finds the rest |

## Delete and Discard in Changes leave a way back

In Changes, a delete or discard is final and can take more than the file you chose. The file goes to the trash first.

### The problem
- An hour of agent work can be discarded for good.
- Discarding a file like [id].tsx may also discard a neighbour.

### With it
- The file goes to the trash before the old version returns, and the question says so.
- Without a trash, you are asked again.
- Only the named file is touched.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Anyone discarding or deleting | No way back | Finds it in the trash |
| Anyone with staged edits | Can lose them | Staged text that differs is still lost |

## Changes and Review work from any folder

Open a session in a subfolder and Review says files have no changes. A comment you are writing can also vanish. Both are fixed.

### The problem
- File names with accents fail too.
- Press Enter while the agent writes, and your comment can be dropped.

### With it
- Review finds your files from any folder, accents included.
- A comment that cannot be placed stays in its box, with the reason.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Users of subfolders | Review shows nothing | Sees the changes |
| Anyone commenting while the agent works | Text can vanish | It stays |

## A pull request holds all the commits counted

The dialog counts commits you have not pushed, then creates the pull request without them. It will offer to push first.

### The problem
- An open pull request can also jump back to another one, after a slow answer.
- You could then check out the wrong one.

### With it
- You see: 2 commits are not on GitHub, Push and create.
- The open pull request stays the one you chose.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, creating a pull request | Latest commits missing | Push and create |
| You, after switching folder | May check out the wrong one | Checks out the right one |

## SSH asks its questions in the app

Adding a server fails when SSH needs you to confirm its identity or type a passphrase. The app will ask you.

### The problem
- You are told to go and check SSH in a shell.

### With it
- The dialog shows the server's fingerprint or asks for the passphrase, then goes on.
- A server whose identity changed is always refused, with the reason.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Windows users adding a server | The connection fails | Answer in the app |
| Users with a passphrase key | Need a key helper running | Type it, kept in memory only |

## An outdated machine says so and updates from its row

After your desktop updates, a server can stay on an older Orrery, and things fail later. You will see it and update it.

### The problem
- Installing there may change nothing while the old one keeps running.

### With it
- The row says older Orrery, with Update.
- It names the agents that would stop and waits for your yes.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a remote server | Fails on a missing feature | Updates from the row |
| You, if nothing needs the new version | No notice | Sees a label you may not need |

## A shell opens on a machine with another system

From Windows, a shell on a Linux server looks for PowerShell there and fails. It will use that machine's own shell.

### The problem
- The shell is chosen by your computer, not the server.
- After a server restart, its agents can still show working.

### With it
- The server's own shell opens.
- Agents show their real state after a restart.
- No black window should flash on Windows.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on a server of another system | Shell fails to open | It opens |

## Workflow steps use their agents and can retry

A workflow cannot loop until tests pass, because a failing command ends it all. It will, and each step runs as its named agent.

### The problem
- A second step in parallel is refused as busy.
- The agent's own model and instructions are ignored.
- A loop that never passes still says completed.

### With it
- A failed check can be fixed and run again.
- Each step runs as the agent it names.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Workflow authors | Cannot write fix until it passes | Can |
| Scripts running a workflow | See success on failure | See the truth |

## New extension and client starters build for outsiders

Following the docs to start your own client or Rust view stops at the first build. It will build, or say first that it cannot.

### The problem
- The starter needs code that is not public yet.

### With it
- The commands of the page work, or warn you first.
- A JSX view is offered instead.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Outside authors | Stuck at the first build | Builds, or knows why not |

## Piping a conversation works after first use

After your first run at a terminal, piping a conversation into orrery fails. It will work.

### The problem
- The first run saves the screen interface as default, and it is used even without a terminal.

### With it
- Without a terminal, the output meant for programs is used.
- Naming one with --ui still wins.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, piping into orrery | It ends with an error | It answers |

## Show a bug once, and agents replay it to prove the fix

You describe a bug, the agent says fixed, and you click through it again. Press That's wrong: Orrery replays your clicks for the agent, and again after later changes.

### The problem
```mermaid
flowchart LR
  y(["You find an empty cart"]) --> w["You write down the steps"] --> f["The agent says fixed"]
  f --> c(["You click through it again"])
  c -->|"weeks later it is back"| y
```

### With it
```mermaid
flowchart LR
  y(["You press That's wrong"]) --> s["The steps go to your agent"]:::new --> r["It plays the same clicks"]:::new --> k(["You press Fixed"])
  k --> l["Played again when an agent finishes"]:::new
```
- One line beside the page says "6 old bugs still fixed", or which one is back.

### What changes on screen
- The Browser pane, beside the session

- That's wrong

- After the play, before Send

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Type steps, then test by hand | Click once, then watch |
| Your agent, of any maker | Guesses from your words | Gets the steps and the errors |
| The next agent | Brings an old bug back unseen | You see it at once |
| Your data | – | Steps that save something run alone only after your yes |

### Can a prompt do it?
Partly. An agent can write a test from your words. It did not see your clicks, and nobody runs that test for you later.

### What it costs
Big. The first steps need nothing; keeping bugs needs two other fixes.
- Real apps may not replay well: then we stop after the part you press yourself.
- Your clicks are kept in memory, never passwords, and you can turn it off.

## A limit you state holds until the job ends

When you tell an agent no push, it is only advice. It will become a rule that blocks the call.

### The problem
- You allowed commands, so the agent can still ignore your words.

### With it
- Above the input: This job: writes only in packages/web, no push.
- A call outside is refused with that reason.
- You can remove a limit with a key; the agent cannot.

### What changes on screen
- Terminal, above the input while the job runs

- Terminal, a call outside your limit

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, delegating a job | Hope it obeys | Calls outside are refused |
| You, relying on it as a sandbox | No protection | Still none: an allowed script can push |

### Can a prompt do it?
Partly. A prompt states the limit. It cannot make an agent keep it.

### What it costs
Medium. Nothing has to come first.
- The agent has to notice your limit first.
- An allowed script can still push, and the screen says so.

## The agent asks its questions before a long run

You leave at six, the agent asks something at seven, and the night is lost. It now tries the job for ten minutes and asks you first.

### The problem
```mermaid
flowchart LR
  y(["You leave at six"]) --> a["The agent works"] --> q["At seven it asks a question"]:::bad --> n["Nothing happens until morning"]
```

### With it
```mermaid
flowchart LR
  j(["You describe the job"]) --> t["Ten minutes in a throwaway copy"]:::new --> q(["You answer what it met"]) --> s["Start, until seven, no push"]
  s -->|"a question nobody saw"| b["It builds both ways"]:::new --> m(["You pick one in the morning"])
```
- The parts that do not depend on that answer go on.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a long job | Come back to a question | Come back to work done |
| Your repository | One branch | Two for a choice; the other goes, with Undo |
| Users of other agents than Claude Code | – | Have to wait for a later step |

### Can a prompt do it?
Partly. "Ask me everything first" helps, but an agent does not know its questions before it has tried.

### What it costs
Big. Saved agents and the files of a new worktree come first.
- The app must stay open, and a choice built twice costs twice.
- If a trial foresees under half of the questions, we change the idea.

## Test your app from the screen you are on

You stand twenty clicks deep in a refund and can try one path by hand. Press From here: a hundred copies each try another path and show which ones break.

### The problem
- To try a second path, you click the twenty again.
- When an agent changes the code, all you tried is unproven again.

### With it
```mermaid
flowchart LR
  h(["You press From here"]) --> c["Copies of page, server and data"]:::new
  c --> a["One goes back"] --> e["Six endings to look at"]:::new
  c --> b["One loses the network"] --> e
  c --> d["One presses twice"] --> e
```
- Play a strange ending as a film, or step into the page where it ended.
- Keep the moment, and the same paths run again after each change.

### What changes on screen
- From here: your app, and where each path ends

- An ending, played as a film

### Who it touches
| Who | Today | With it |
|---|---|---|
| Whoever tests the app | One path, by hand | A hundred, while they watch |
| Your agent, of any maker | Never sees what it broke here | Gets the moment and the path |
| Payment and mail services | – | Not reached: a path stops there |
| A small computer | – | Fewer copies at once |

### Can a prompt do it?
Partly. An agent can write tests that start from zero. It cannot copy the running app in the middle of your work.

### What it costs
Big. A trial comes first: eight copies must fit in 8 GB of memory.
- The app has to run in a small virtual machine from the first click.
- One web app and its database, on Windows 11 only at first.

## Jobs you repeat become steps that need no model

Every week your agent works out the same release from the start, and you pay and wait. Orrery finds such jobs and replays them as fixed steps, without a model.

### The problem
| Job | Today, each time |
|---|---|
| Release, done 4 times | 31 minutes of an agent |
| Reset the test database, 9 times | A model for a few commands |
| Any of them | You wonder whether it skipped a step |

### With it
```mermaid
flowchart LR
  p(["You press Look through past sessions"]) --> l["Release: a list of steps"]:::new --> r["Runs the same way each time"]:::new
  r -->|"an answer it never gave before"| a["The agent wakes and deals with it"]
```
- You can say "release 1.5" to any agent, or type it with none.
- Tick "ask me first" on a step such as publish.

### What changes on screen
- Jobs, with one open

- A job, after a new answer

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Pay for the same thinking again | Pay only where thinking is needed |
| A colleague without a key | Cannot run it | Can run most of it |
| Your past sessions | Nobody reads them | Read on this computer, only after your press |

### Can a prompt do it?
Partly. You can ask an agent to write a script. You must know what repeats, and the script gives up when something is new.

### What it costs
Big. Finding the jobs needs nothing; running them needs two small fixes.
- If past runs do not line up, or you want to run none, we stop there.
- Claude Code keeps its sessions for 30 days, so older jobs are not found.

## One question before a view runs a command for you

Several coming views want to run a command of your project, and each would ask in its own way. You get one question, the same everywhere, and one list of what you allowed.

### The problem
| A view wants to | Today |
|---|---|
| Run the steps of a job you repeat | It cannot ask you |
| Set up a new worktree | It cannot ask you |
| Try your work on another computer | It cannot ask you |

### With it
```mermaid
flowchart LR
  v["A view hands over a command"] --> q["The whole command, the folder, who asks"]:::new --> y(["Run once, Always or No"]) --> j["It runs, and goes on when the view closes"]:::new
```
- Always counts for this exact text and these files. A change asks again, and shows it.
- One list shows what you allowed, and each line can be taken back.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Would meet several kinds of questions | One, that you learn once |
| Extension authors | Can start only programs they named before | One call for any command, after your yes |
| Agents | – | Can never press Always for you |

### Can a prompt do it?
No. A question that protects you has to come from the app, not from an agent.

### What it costs
Big. It is never built alone, only together with the first view that needs it.
- A command you allow can run other files too. The question says so.
- An agent with a shell and your rights could change the list.

## Every folder and session says in one line what goes on

With nine sessions open you click each one to remember what it is for. The sidebar gets a second line: what the project is, or which agent waits for you.

### The problem
| Where | What you see today |
|---|---|
| A folder in the sidebar | A name and a number |
| A session | A name and a state |

### With it
- A folder shows your description, or "checkout-fix: allow git push?" while an agent waits.
- A session has a line too: in its header, in Go to and in Needs you.
- You can write both lines yourself, and nobody overwrites them.

### What changes on screen
- Sidebar

- Needs you

- The header of a session

- Go to

- Pointing at a tab

- The menu of a folder

- The menu of a session

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with many sessions | Open each to look | Read the sidebar |
| You, with very many folders | See more at once | See fewer: each row is higher |
| Extensions with a part in the sidebar | Have more room | Get a little less |
| Someone with a screen reader | Name and number | One label that says it all |

### Can a prompt do it?
No. It is about what the sidebar shows. It asks no model at all.

### What it costs
Medium. Nothing has to come first. Three drawings of the sidebar come before the code.
- A program can put anything in its title, so the line is plain, cut text.
- After a restart it shows only the description, until something happens.

## The app asks your own agent for a sentence

Orrery cannot sum up what a session does, though you already pay for an agent that could. You pick one, say yes once, and it writes the line of each session.

### The problem
- The line of a session is a window title or your first words, not what was done.
- Orrery has no model, and a second key only for that would be too much.

### With it
```mermaid
flowchart LR
  e["An agent finishes or asks"] --> c["The agent you picked gets the last answer"]:::new --> l["Checkout fixed, tests pass, not pushed"]:::new
```
- Settings: one agent and model for simple work, one for hard work.
- When: at the end of a turn, on creation, from time to time or never.
- No agent installed? The app works as before, and says how to set one up.

### What changes on screen
- Sidebar

- Needs you

- The header of a session

- Before the first use

- Settings

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with many sessions | Guess from titles | Read what happened |
| Your plan | – | Pays a little, with a cap for each day |
| Your words | Stay with that agent | The last answer also goes to the one you picked |
| Extension authors | – | Get the same call later |

### Can a prompt do it?
No. You would ask every session after every turn, and copy the answer into its name.

### What it costs
Big. The lines in the sidebar come first.
- The terms of Claude do not clearly allow the app to use your plan by itself. You decide.
- An update of an agent can break the way we ask it.

## Cost panel in Settings

When the app asks your agent something, it uses up your plan, and you cannot see how much. Settings shows the tokens and the estimated price over time.

### The problem
- The app will ask your agent by itself, for the lines in the sidebar.
- Nothing says how often, for what, and what it would cost.

### With it
- Tiles on top: all tokens, input, output, read from the cache, questions, estimated price.
- A chart over a day, a week, a month or a year, split by model or by who asked.
- A list with one line for each question, and the off switch beside it.

### What changes on screen
- Settings, Cost

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on a plan | Do not know what the app used | See it, and what it would cost with a key |
| You, with a key | See it on the bill | See it before the bill |
| Extensions that ask your agent | – | Stand in the list by name |

### Can a prompt do it?
No. Agents do not know what the app asked them, all together.

### What it costs
Medium. The app asking your agent comes first: before that there is nothing to count.
- The price is an estimate. A model without a known price shows none.
- It counts only what the app asked, not what your own sessions cost.

## An extension asks your agent, and gets data back

An extension that wants a summary has to bring its own key today. It can ask the agent you picked, with your yes, and get text or ready data back.

### The problem
```mermaid
flowchart LR
  x["An extension wants a summary"] --> k["It asks you for another key"]:::bad
  x --> h["Or it starts an agent, and you do not see it"]:::bad
```

### With it
```mermaid
flowchart LR
  x["An extension asks, and names the form of the answer"] --> o["Orrery checks your yes and the cap"]:::new --> a["The agent you picked"] --> r["Text, or data in that form"]:::new
```
- Data can be a list of risks with file and line, tags, or the fields of a form.
- Orrery checks the answer. It does not fit twice? The call fails and says why.

### What changes on screen
- Installing an extension

- An update that wants more

- Settings, Cost, once that idea is built

### Who it touches
| Who | Today | With it |
|---|---|---|
| Extension authors | Bring a key, read loose text | One call, typed in TypeScript and Rust |
| You | One more key for each extension | One yes at install, a cap and an off switch |
| Your plan | – | Pays: the Cost panel names the extension |

### Can a prompt do it?
No. This is a call for a program, not something you ask in a chat.

### What it costs
Big. The app asking your agent comes first.
- Somebody else's extension uses up your plan, so the cap matters more here.
- An extension that gains this in an update stays without it until you say yes.

## Agents and extensions can open and name sessions

An agent can open a file for you, but not a session: you create, find and rename each one yourself. Now it can do that too, and asks where it matters.

### The problem
- You say "put this in a session of its own", and the agent cannot.
- Ten sessions carry names that say nothing, and you rename them by hand.

### With it
| It wants to | What happens |
|---|---|
| Show a session, or rename its own | At once, with Undo for the name |
| Create one | New session opens, filled in, and you press Create |
| Rename or remove another one | You are asked in the window |

### What changes on screen
- New session, opened by an agent

- Footer, after an agent renamed its own session

- An agent asks to remove a session

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Do it all by hand | Press Create |
| Your agent, of any maker | Knows only files and pages | Sees names and states of sessions |
| Extension authors | Cannot reach sessions | The same six commands |
| Your worktrees | – | Never touched by Remove |

### Can a prompt do it?
No. An agent has no command for sessions today.

### What it costs
Medium. Nothing has to come first. Agents that work as a team build on it.
- Any agent can see the names of all your sessions.
- It works only while the window of the app is open.

## Your users change their own screen, with an agent

A clerk asked months ago for a list sorted by shelf. She points at it, says so, and works in her own version minutes later. You decide what joins the app.

### The problem
```mermaid
flowchart LR
  u(["A user wants a small change"]) --> d["It is one of thirty wishes"] --> g["You guess what it means"]
  d --> w["They print lists and keep spreadsheets"]:::bad
```

### With it
```mermaid
flowchart LR
  u(["She points and writes: by shelf"]) --> v["An agent makes her version"]:::new --> k(["She presses Keep"])
  k --> o["Offered to others, after your yes"]:::new --> t(["You take it into the app, or not"])
```
- Original is always one press away, also when a version breaks.
- You read "6 of 11 still choose this over yours after 9 days".

### What changes on screen
- The clerk's page: point at it, say what should change

- Versions, for you who build the app

- The app, looking at the new version

### Who it touches
| Who | Today | With it |
|---|---|---|
| People who use your app | Wait, or work around it | Get their change in minutes |
| You, who build it | Guess from thirty wishes | See what people really keep |
| Your server and data | – | Not touched: only the page changes |
| Someone who wants nothing | – | Sees the app as it is |

### Can a prompt do it?
No. Your users have no agent and no code, and a prompt cannot limit what a stranger may change.

### What it costs
Big. Limits on what each person may spend come before you invite anybody.
- Your computer has to stay on, and the agent runs on your account.
- Only web apps that build to plain files. Ten wishes made by hand come first.

## Rehearse a database change on copies before the real one

You approve each step of a risky database change without seeing where it leads. Watch it on copies, with your apps running on them, then run exactly those steps.

### The problem
- Twelve apps share a live database, and you must rename a column.
- You say yes to each step, and cannot see what it breaks.
- You find out when customers are already in it.

### With it
```mermaid
flowchart LR
  a["The agent works on copies and writes 14 steps"] --> r["Orrery plays them while your apps run"]:::new
  r --> s["Steps 6 to 9: checkout fails"]:::bad --> f(["You ask for another way"])
  f -->|"play again, until all is green"| r
  r --> p["Perform: the same steps, for real"]:::new
```
- Click a step, and the shop opens as it would be at that moment.
- For real, a step gives another answer? It stops there.

### What changes on screen
- Rehearsal, after a play with an error

- Perform?

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, who press the button | Hope | Have seen it green |
| Your customers | Meet the error first | The copy meets it |
| Your agent, of any maker | Works on the real database | Gets only copies |
| Your team | Hears about it afterwards | Can look at the steps before |

### Can a prompt do it?
Partly. An agent can make a copy and try. It cannot show you every app at every step, or promise that the same lines run for real.

### What it costs
Big. The shared question "may this command run?" comes first.
- It needs Docker, and copies of your apps in memory. Only Postgres at first.
- If your apps do not start on copies, we stop after the first trial.

## One list of comment threads, from every view

You find six wrong things in four places, and a comment is gone once sent. Comment where you see each one, send all at once, and each stays as a thread until you resolve it.

### The problem
| Where you look | Can you comment there? |
|---|---|
| Review | Yes, but a comment is gone once sent |
| Files | Yes, but only Review shows the list |
| Changes | No, you describe the line in the chat |
| An extension from someone else | Only by adding a line to Review's list |

### With it
```mermaid
flowchart LR
  a["A line in Changes"] --> list["Your threads beside the session"]:::new
  b["Three lines in a file"] --> list
  c["A place in any extension"] --> list
  list -->|"Send all"| agent["The agent gets one message"] --> look(["You look: Resolve, or reply"]):::new
  look -->|"Reply"| list
```
- The line keeps a mark in Review, Changes and Files. If the code moved, the thread says so.
- Next open takes you to the next thread. Send all takes only words not sent yet.
- Threads stay with the session through a restart, a new name or a merge. Deleting it deletes them.

### What changes on screen
- Changes, and all your comments beside it

- Changes, a line you comment on

- Send all

- A thread you resolved

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | One message for each remark | One list, one Send, and a count of what is open |
| Extension authors | Can only add a line to Review's list | One call opens a thread |
| Your agent, of any maker | Guesses the line you describe in the chat | Gets the file, the lines and the quote |
| Someone who only uses Review | A comment is gone once sent | It stays until you resolve it |

### Can a prompt do it?
Partly. You can type each file and line, and ask the agent to keep a list. But no line is marked, and the agent decides what is done.

### What it costs
Big. Each session needs an id that lasts, and saved data has to survive a damaged file.
- An extension must never read what another one quoted.
- A new Review on an older app has to keep its own list.

## Comment on a page in the Browser pane

"The second table, no, the one below": the agent changes the wrong one. Click the thing on the page, write your comment, and send it with your comments on code.

### The problem
```mermaid
flowchart LR
  y(["You see a button under a menu"]) --> w["You describe it in words"] --> g["The agent looks for it"] --> x["It changes the wrong one"]:::bad
```

### With it
```mermaid
flowchart LR
  p(["You press Comment and click the button"]) --> l["Your comment threads"]
  c["Two lines in Changes"] --> l
  l -->|"Send all"| a["The agent knows which button"]:::new
```
- A number stays on each thing while the page is open. The thread stays with the session.
- The agent gets the address, the text and how to find it in the page.

### What changes on screen
- The Browser pane, beside the session

- Send all

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, looking at a page | Describe where it is | Click it |
| Your agent, of any maker | Guesses | Goes to the right element |
| The page | – | Cannot read what you write |

### Can a prompt do it?
No. The agent does not see what you see, and you cannot name the element.

### What it costs
Medium. The one list of comment threads comes first.
- Only pages of this computer, and no parts that come from another site.
- Pressing Comment may close an open menu. A key in the page has to help.

## Comment threads where agents answer and you resolve

The agent says all nine are done, and you look for nine places again. Now it answers in each thread, opens its own where it was unsure, and only you resolve them.

### The problem
```mermaid
flowchart LR
  s(["You send nine comments"]) --> d["The agent says all done"] --> l(["You find nine places again"]) --> t["Two are not done"]:::bad
  d --> u["It guessed once, and nobody tells you"]:::bad
```

### With it
```mermaid
flowchart LR
  a["checkout: I rounded here, is that right?"]:::new --> y(["You: yes, but per line"])
  y -->|"Send all"| d["checkout: done, says resolved"]:::new --> r(["You see before and after: Resolve"]):::new
```
- Every comment shows who wrote it: you, or an agent under the name of its session.
- Ask another agent in the same thread: Codex can check what Claude Code wrote.
- Orrery passes an agent's words to another only when you send them, so two never go on without you.

### What changes on screen
- Changes, after the agent answered

- Reply, with another agent under To

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Remember what you asked for | See which threads wait for you |
| Your agent, of any maker | Says "all done" | Answers in each thread, or asks on the line |
| An agent on another computer | Gets your words | The same: it cannot answer yet |
| Extensions | – | Can open threads, cannot change what was sent |

### Can a prompt do it?
Partly. You can ask for a report. It has no place you can press, no before and after, and a second agent cannot add to it.

### What it costs
Medium. The one list of comment threads comes first.
- An answer proves nothing, and the name on it is the one the agent gave. No agent can resolve.
- With Orrery's window closed, agents cannot answer at first, and some never say that they stopped.

## Agents share one running app, and queue for tests

Five agents in one folder start five servers, run all tests at once, and all repair the same failure. Now they share one app, take turns with tests, and one agent gets the repair.

### The problem
```mermaid
flowchart LR
  a["Claude Code"] --> t["Five full test runs at once"]:::bad
  b["Codex"] --> t
  c["Pi and two more"] --> t
  t --> d["They empty the same test database"]
  d --> f["A test fails for no reason in the code"]
  f --> e["All five start to repair it"]:::bad
```

### With it
```mermaid
flowchart LR
  q["One test run is going, the others ask and wait"] --> r["One next run serves them all"]:::new
  r -->|"it fails"| o["Codex changed that file last, so Codex fixes it"]:::new
  r -->|"it fails"| g["The other four go on"]:::new
```
- Running, in the sidebar, shows one app, its address and the agents that use it.
- A session says "waits for tests, second in the queue". Move the urgent one up.
- Add anything only one can use, such as a test phone or a database.

### What changes on screen
- Sidebar

- The session's header

- An agent asks to share an app

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several agents | A slow computer, and failures without a cause | One app, fewer runs, one agent fixing |
| Your agents, of any maker | A server and a test run each | Same commands. One that cannot reach the queue works as today |
| Extension authors | Would each build a lock of their own | One call to hold something, or queue for it |
| Someone with one agent | – | Sees no change |

### Can a prompt do it?
Partly. A prompt or a small script can make agents take turns. One forgets, and no script knows who changed a file last.

### What it costs
Big. Nothing has to come first. Codex may be shut out by its own sandbox. A trial of one day decides: if the commands of two agents do not reach the queue, we stop.
- It is not a lock: an agent can go around it. Running then shows that program, with Stop.
- If Orrery does not know who changed a file last, all agents get the failure, as today.

## An agent shows you its work, place by place

An agent hands you a page of text about forty files. Press Show me: you settle the choices it made for you, then the app opens each place, one by one.

### The problem
```mermaid
flowchart LR
  agent["The agent worked all night"] --> page["A page of text"]
  page --> you(["You hunt for each place"])
  page --> lost["What it decided or left out: not said"]:::bad
```
- In real sessions, an agent's final report named about 9 percent of its steps, small ones included.

### With it
```mermaid
flowchart LR
  you(["You press Show me"]) --> decide["I rounded per order, not per line: Keep or Change?"]:::new
  decide --> web["The running page, the new button framed"]:::new
  web --> lines["The changed lines, marked"]:::new
  lines --> test["The test"]:::new
  test --> count["35 of 40 changed files were not shown"]:::new
```
- Nothing opens by itself. The session's header says "Show me, 6, 2 to decide".
- Change puts your words in your list of comments, sent to the agent when you press Send all.
- Stop and go on later, even with the agent closed. Orrery must be open when it hands over its stops.

### What changes on screen
- The app opens each place, with what the agent says

- The session's header

- The last stop, Orrery's own count

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, back after a long run | You read, then hunt for each place | You answer the choices, the rest is optional |
| Your agent, once it has Orrery's skill | It writes a summary | It also hands over a list of stops |
| Extension authors | Others can open your view, not a place in it | A comment, a stop or a search opens a place in it |
| You, with an agent on another machine | You read its summary | Nothing changes yet |

### Can a prompt do it?
Partly. An agent can list its choices, and open a file for you. But it must still be running, your typing jumps to that file, nothing is marked, and nobody counts what it left out.

### What it costs
Big. The shared list of comments comes first, then the part that frames a button on a page.
- An agent can forget to name a choice, so the count of files not shown stays.
- The stops are the agent's own pick. Orrery shows them and never says they were checked.

## Sessions wait for reviews, then go on by themselves

You check all evening whether a review came, then type "go on". Now the session asks once, waits for it, and goes on by itself, also while you sleep.

### The problem
```mermaid
flowchart LR
  pr["The agent opens pull request 212"] --> stop["Its turn ends, nothing watches"]:::bad
  stop --> you(["You look all evening"])
  review["The review comes at 23:10"] --> you
  you --> late["Next morning you type: go on"]:::bad
```
- Agents that wait keep asking. In Codex, one developer counted 30 percent of their input tokens for that.

### With it
```mermaid
flowchart LR
  ask["Go on when 212 is reviewed?"]:::new -->|"Yes"| row["Waits for review of 212"]:::new
  row -->|"23:10"| say["Review came on 212, fix the comments."]:::new
  say --> work["The agent fixes and pushes"]
  work --> morning["Went on at 23:10, pushed 2 commits"]:::new
```
- Needs you asks after a pull request, if you use GitHub's program gh. Then you can close the window.
- It can also wait for finished checks, a time, or another session, so one agent can wait for others.
- It never types over your words or answers a question. If it cannot go on, you see Send.

### What changes on screen
- Needs you, the agent has opened a pull request

- The session's header, after the Yes

- Needs you, next morning

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, waiting for a review | You look, then type go on | One Yes, then read the result |
| An agent with helpers | Asks again and again | Sleeps until they are done |
| Extension authors | No way to wake a session | Add an event in a few lines |
| Agents other than Claude Code, at first | You type go on | You press Send |

### Can a prompt do it?
Partly. Claude Code can watch a pull request while it runs, and Claude's own app has a switch for it. Neither wakes another maker's agent, and an extension cannot add its own events.

### What it costs
Big. First, a session needs an id that survives a restart.
- Orrery types the sentence you agreed to while you are away. The agent then acts on what the reviewer wrote.
- The computer must be on and awake. After a restart you press Continue yourself.

## Rules Orrery checks before any agent commits or pushes

You write "Only the agent Release may push", and another one forgets and pushes.
Orrery itself checks such rules when an agent commits or pushes, and stops it with the reason.

### The problem
```mermaid
flowchart LR
  you(["You: only Release may push"]) --> release["Release, a Claude Code agent"]
  you --> server["Server, a Codex agent"] -->|"forgets"| pushed["Half-done work is pushed"]:::bad
```
- A rule in AGENTS.md is a request. In one study, agents broke one in a third of the tasks.

### With it
```mermaid
flowchart LR
  agent["An agent commits or pushes"] --> check["Orrery checks your rules"]:::new
  check --> through["It goes through"]
  check --> stopped["Refused, with the reason"]:::new
  check --> wait["Refused until you say yes"]:::new
```
- Rules, in a folder's menu, finds plain sentences you wrote and asks: "Check it from now on?"
- Three kinds: who may push, files that need a yes, and a look by a different agent, which you confirm.
- Claude Code, Codex and Orrery's own agent are stopped before their edit tools change a file that needs a yes.

### What changes on screen
- Rules of a folder

- Rules, the first time

- Needs you

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several agents | You watch who pushes what | You see who was stopped, and say yes or no |
| Agents of any maker | Each reads the rule its own way | All you run in Orrery are checked at commit and push |
| You, pushing by hand | Nothing stops you | Nothing changes |
| Extension authors | Can stop only Orrery's own agent | Can add a rule, such as no push while a comment thread is open |

### Can a prompt do it?
Partly. An agent can write a Git hook that blocks a push. The hook does not know which agent pushes, and cannot ask you for a yes.

### What it costs
Big. It changes an earlier choice: the app would set rules for agents again. Nothing has to come first.
- An agent runs with your rights, so one that wants to can get around it. A protected branch stays safer.
- Other agents are stopped only at the commit, when the edit is already made.

## A card for each of your agents and accounts

New session has no place for a second account or your usual permissions. Now each agent and account on this computer has a card, and one press starts it the way you like.

### The problem
- A second account means a plain shell, without Continue, and for Claude Code without Allow and Deny.
- New session does not ask how much an agent may do, so you set it inside each agent.

### With it
| Card in New session | What Start does |
|---|---|
| Claude Code | As today |
| Claude Code, work | Found on this computer: your second account |
| Careful Codex | Saved by you: it reads, and asks before anything else |
- Press Start on a card, and it begins where the session in front works, else in your home folder.
- Change a choice, press Save as, give it a name: one more card.

### What changes on screen
- New session, the cards

- New session, with Codex picked

- Settings, New session

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with two accounts | A plain shell for the second | Two cards |
| You, with one agent | One card | The same card, and Save as |
| Extension authors | Describe an agent's command and models | Also its accounts and permission levels |
| Your sign-ins | In each agent's own folder | They stay there. Orrery only remembers which folder |

### Can a prompt do it?
Partly. An agent can write you a small extension that adds a card for one account. It cannot find your accounts or save a choice from New session.

### What it costs
Medium. Nothing has to come first.
- A second account has its own settings and conversations, and Orrery's skill is not in it.
- An account in an unusual folder is not found. You enter it once.

## An agent starts other agents after your one yes

You start every helper by hand and look when it ends. Now one agent proposes its helpers, one yes starts them, and their results are saved under your session.

### The problem
```mermaid
flowchart LR
  you(["You"]) -->|"open, paste"| one["Session 1"]
  you -->|"open, paste"| two["Session 2"]
  one --> look["Done, stuck or waiting? You go and look"]:::bad
  two --> look
```
- An agent's built-in helpers come from its own maker only. One of another maker, you start.

### With it
| Helper | Task | May |
|---|---|---|
| Codex | Check the money rules | Only read |
| Claude, a cheaper model | Write the tests | Edit its own copy |
| Codex | Check the tests, once they are written | Only read |
- Swap an agent, strike a row, set how many more it may start, then press Allow.
- The helpers stand under your session in the sidebar, with their state. Codex tells less than Claude Code.
- Results outlive the app and your first session. New helpers start only while the app is open.

### What changes on screen
- Needs you

- The question: start helpers

- Sidebar

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Open, paste and check each session | One yes to start them, then only the questions a helper asks |
| You, with one agent | One session | No change |
| Extension authors | Cannot start an agent | Can, and you get the same question |
| Your files | Agents work in your folder | A helper that writes gets its own copy |

### Can a prompt do it?
Partly. An agent can run another agent's program in its shell. But you do not see that helper, and cannot answer what it asks.

### What it costs
Big. Saved agents, agents that open sessions, and sessions that wait come first. Then a trial whether Codex can reach Orrery without asking you each time.
- Several helpers spend at once. Their number and time are limited, their money is not.
- What a helper may do is enforced by its own program, not by Orrery.

## Agents ask each other, and you correct wrong answers

A helper (an agent another agent started) with a question stops, or guesses. Now the agent that started it answers, you see both and can correct it, and your own typing stays untouched.

### The problem
```mermaid
flowchart LR
  ask["Helper: per line or per order?"] --> guess["It guesses"]:::bad --> work["More work is built on the guess"]:::bad
  ask --> stop["Or it stops until you notice"]:::bad
```

### With it
```mermaid
flowchart LR
  ask["Helper: per line or per order?"] --> first["First agent answers: per order"]:::new --> goes["The helper goes on"]
  first --> row["Both stand under the helper in the sidebar"]:::new --> you(["Wrong? You press Correct"])
```
- If the first agent does not know, it asks you in its own session.
- Only a question, an answer, a result or a helper that ended without one wakes an agent.

### What changes on screen
- Sidebar, a helper asks

- Sidebar, the first agent answered

- Correct

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Notice a stopped helper and answer it | Read the answer, correct a wrong one |
| Your first agent | Is not told that a helper is stuck | Gets the question and answers it |
| You, with one agent | One session | No change |
| Extension authors | Send text to an agent after your yes | Also ask and answer the agents they started |

### Can a prompt do it?
Partly. Claude Code sessions already ask and answer each other, even without being told to. They cannot reach an agent of another maker, and nothing lets you correct an answer for both.

### What it costs
Medium. First come starting helpers, and the call that lets a session wait.
- At first only an idle Claude Code wakes by itself. For others you press a button on the row.
- Two agents could talk without end. After 20 questions the next one comes to you.

## Several agents in one folder, each one's work apart

Two agents in one folder overwrite each other, and a commit mixes their work. Now Claude Code and Codex take turns on a file, and you keep or take out each agent's work.

### The problem
```mermaid
flowchart LR
  login["Login agent"] --> file["The same cart file"]:::bad
  cart["Cart agent"] --> file
  file --> commit["One commit, with half the work of both"]:::bad
```
- A copy for each agent does not always work: sometimes all must stay on one branch.

### With it
```mermaid
flowchart LR
  cart["Cart agent writes the cart file"] --> free["It commits, or you press Keep: the file is free"]
  login["Login agent wants it too"] --> line["It gets in line and does other work"]:::new
  free --> told["Login agent: yours, 12 lines changed"]:::new
  line --> told
```
- Changes lists the files under each agent.
- Keep commits one agent's files. Take out removes its work, and you can undo that.

### What changes on screen
- Changes

- Needs you, when another agent waits for the file

- The line at the bottom, after Take out

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with agents in one folder | Sort out mixed changes | Keep or take out one agent's work |
| You, with a copy for each agent | They meet at the merge | No change |
| Extension authors | Cannot tell who writes which file | Can see it, and reserve files too |
| Your files | The last writer wins | One writer at a time, where the agent allows it |

### Can a prompt do it?
Partly. You can tell each agent which files are its own. In one study that was not enough in longer work, and a copy each did better. No prompt stops an edit.

### What it costs
Big. Sessions that wait come first.
- Claude Code is stopped before an edit, Codex once you trust the check. Other agents are not.
- Edits by shell commands and other agents are listed as "not known who".

## One page shows all agents, then the finished result

Five helpers do not fit on your screen, and their results are in five places. One page shows what each does now, and becomes one result to keep or send back.

### The problem
- Marks show who works and who waits. What each one does, you learn only in its terminal.
- At the end you read five answers and put them together yourself.

### With it
- While they work: one line each, in starting order. Press the one that needs you, and its question opens.
- When all have ended and the first agent has summed up, the page shows this:

| On the page | Example |
|---|---|
| Who did what | Claude: 6 files. Haiku: 3 test files |
| What was caught | Codex: rounding error, fixed |
| Still open | Nobody knows the return period |
| Your choice | One branch with all changes: Keep or Send back |

### What changes on screen
- Helpers, while they work

- Helpers, when all is done

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Five terminals, five answers | One page, then Keep or Send back |
| You, with one agent | One session | No change |
| Extension authors | No list of the agents of a job | Can build a page of their own from it |
| Your files | Copies stay until you remove them | Keep asks, merges the work and removes the helpers' copies |

### Can a prompt do it?
Partly. An agent can write a summary at the end. Claude Code also lists its own helpers while they work, but not another maker's. A summary is what the agent believes. The page takes who changed what from git.

### What it costs
Medium. Starting helpers and merging their branches come first.
- What was caught and what is open is what the agents say. The page marks it so.
- It shows the time. Tokens come later, and only for agents that report them.

## Pin a folder: it stays open and in place

A folder's tab closes with one slip, and its spot moves when others open. Pin a folder: it stays open, in its place, until you unpin it.

### The problem
- Shop was the third tab. You opened two folders listed above it, and now it is the fifth.
- The ✕ sits beside the name. One slip, and the folder is out of the bar.
- Agents and extensions get more commands. Nothing says which folder is only yours to close.

### With it
- Right-click a folder, then Pin. In the sidebar it stays where it is. On top it goes first.
- A pin takes the place of the ✕. Agents and extensions get no way to close it.
- Only you unpin it, in the window. Drag in the sidebar to order them.

### What changes on screen
- Top bar

- The menu of a folder

- The menu of a pinned folder

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Folders move, and close by a slip | Pinned folders stay put, also after a restart |
| Agents and extensions | Cannot touch folders yet | Never get to close a pinned one |
| You, without pins | Your folders as they are | No change |

### Can a prompt do it?
No. An agent can edit your setup file once. It cannot stop the next slip.

### What it costs
Small. Nothing comes first.
- A program that can write your files can still take the pin away.
- The pin holds the folder. The tabs and sessions in it still close as today.

## An extension's own folder, first one: your GitHub issues

Your issues live in a browser, your agents in Orrery. An extension can now have a folder of its own, and the first one is a board of the GitHub issues assigned to you.

### The problem
```mermaid
flowchart LR
  gh["An issue in the browser"] -->|"copied by hand"| you(["You"]) --> s["A session in Shop"]
  s --> q["Which agent has which issue?"]:::bad
```
- An extension's board opens as a tab inside one folder of sessions, or as a small section of the sidebar.

### With it
```mermaid
flowchart LR
  row["Issues, a pinned folder"]:::new --> board["To do, With an agent, Closed"]:::new
  board -->|"Start"| sess["New session, filled in"] --> agent["The agent takes the card"]:::new
  agent --> board
```
- The board fills the window. Each card shows its repository, labels, and the session that has it.
- Click Issues on the left or on top. Its number says how many issues are open.
- Turn the extension off and its folder goes. Turn it on, and it is back in its spot.

### What changes on screen
- The Issues folder, open

- New session, after Start on a card

- The Issues folder, when there is nothing to show

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Issues copied into sessions by hand | A board one click away that says who works |
| Extension authors | A view inside a session's folder | A folder of their own, declared in four lines |
| Agents on this computer | Can move Backlog tickets, not issues | Take a card in their session's name |
| Your team | Works on GitHub | No change: the board only reads it |

### Can a prompt do it?
Partly. An agent can list your issues in its session. It cannot give them a folder that stays.

### What it costs
Big. Pins come first. Start works from day one. Going from a card to its session comes later.
- Many extensions could fill your sidebar. Each gets one folder, and you can hide it.
- You need GitHub's own command, installed and signed in. Jira comes after.

## An extension runs once, for its folder and every session

Each pane of an extension reads the same data again for itself. Now an extension can run once for the whole app, and its folder and panes all read from it.

### The problem
```mermaid
flowchart LR
  p1["Pane in session 1"] --> gh["GitHub, asked three times"]:::bad
  p2["Pane in session 2"] --> gh
  p3["Its board in a tab"] --> gh
  gh --> you(["You see three ages of one list"]):::bad
```

### With it
```mermaid
flowchart LR
  gh["GitHub, asked once"] --> app["The extension, running once"]:::new
  app --> f["Its folder"]
  app --> p1["Pane in session 1"]
  app --> p2["Pane in session 2"]
```
- Press Refresh in one place, and all of them change.
- Close every pane: the number on the folder still counts.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Panes of one extension can disagree | One answer everywhere |
| Extension authors | A hidden popup, used as a trick | One file that runs once |
| Your computer | Every tab and popup view loads at start | Views of extensions that use this load when first opened |
| Extensions you have | Work as they are | No change |

### Can a prompt do it?
Partly. An agent can write an extension that hides this in a popup, as Browser does. That popup follows the session in front, and starts over when you switch light and dark.

### What it costs
Medium. It is best after the folder, which uses it first.
- Each open pane still needs memory of its own to draw. The saving is not measured yet.
- It runs as long as Orrery does, so a badly written one costs you all day.
