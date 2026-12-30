# Validated ideas

Written by the loops. Do not edit.

| Added | Priority | Product | Kind | Idea | Why it is worth it | Status | Run |
|---|---|---|---|---|---|---|---|
| 2026-12-26 | 2 | desktop | enhancement | New session: keyboard picking, and a way out without an agent | With no agent found, New session is a dead end, and you cannot pick a card without a mouse. It gets install links, a new check, and keys. | new |  |
| 2026-12-26 | 2 | desktop | bug | Start an agent on Welcome opens New session | On Welcome, the main button only closes the screen, just as Skip does. It will open New session, with an agent found on your computer already picked. | new |  |
| 2026-12-26 | 3 | desktop | bug | New session: Create waits for the default agent | Helps people who set a default agent for new sessions. The default is applied only once the check for installed agents ends, but Create and Enter work before that, so a quick Enter saves and starts a shell in place of the agent. A failed check does the same. Change: while the default is still being checked and no card was picked, Create is off and the footer says which agent is being checked; if the check fails, ask for a card. Places: create, the default Run effect and the footer in harness/clients/desktop/ui/screens/new-agent.tsx, tests/new_agent.rs. The older start in harness/clients/app/ui/panels.tsx already waits. | merged |  |
| 2026-12-26 | 3 | desktop | bug | New session checks everything before it makes anything | A wrong folder or a refused save makes New session close or get stuck, and your first prompt can be lost. It will check first, keep your text, and let you try again. | new |  |
| 2026-12-26 | 3 | desktop | improvement | New session: choose what to run with the keyboard | Helps keyboard and screen reader users. The Run cards, the main choice of the dialog, cannot take focus, have no focus ring, show the pick only by a border colour and do not say it in their label. Enter always creates. So without a mouse the only route to an agent is a default set in Settings. The other controls of the kit (Chip, Toggle, Pick, OnOff) can all be reached. Change: cards that can be picked take focus with the shared focus ring, Enter or Space on one picks it, the picked card has a check mark and says selected; the cards stay three a row and 32 high, as decided. Places: Tile and its Enter binding in harness/clients/desktop/ui/screens/new-agent.tsx, tests/new_agent.rs, the design board, the keys in docs-site/use/desktop.md. The session switcher and the terminal rows also refuse focus but the switcher has its own arrow keys, so it is fine as it is. | merged |  |
| 2026-12-26 | 3 | desktop | improvement | The dialog is called New session everywhere | Some messages and docs tell you to open New agent, but no dialog has that name. Every text you read will say New session. | merged |  |
| 2026-12-26 | 2 | desktop | bug | New session: your first prompt reaches Orrery's agent | New session takes a First prompt for Orrery's own agent, then would drop it without a message. With this, the agent gets it. | new |  |
| 2026-12-26 | 1 | desktop | bug | Orrery's own agent uses the directory picked in New session | Helps everyone who starts Orrery's own agent from New session on this computer. The dialog says it runs in the directory or the new worktree picked, but that choice does not reach the agent, and the file picker of its input lists the picked directory all the same. Other agents run in a terminal and do get it. Seen in the code, not yet tried in a window. Change: the new session opens in the directory picked, and a directory that is refused is said in the tab with the fix. Places: harness/clients/app/ui/panels.tsx, harness/clients/desktop/ui/main.tsx, harness/clients/app/ui/catalog/index.tsx, harness/clients/app/src/session.rs, NewSession in harness/core/crates/orrery-transport/src/node.rs, harness/core/crates/orrery-node/src/cmd/repo.rs, tests on both sides, docs-site/use/desktop.md. | built | run3: Orrery's own agent works in the folder you pick |
| 2026-12-26 | 2 | harness | enhancement | Setup: change the address when the server does not answer | When your own model server does not answer, setup asks for the key again. It will name the address and let you try again or change it. | new |  |
| 2026-12-26 | 2 | harness | bug | Your first prompt waits until a model is chosen | With no model set, the prompt you send is dropped, and the welcome keeps saying No provider yet. It will wait, be sent once a model is chosen, and the welcome will update. | new |  |
| 2026-12-26 | 3 | harness | improvement | Missing provider errors name the command that fixes them | When a provider is missing, the error points to the wrong file or does not help. It will name the command that installs and sets it up. | merged |  |
| 2026-12-26 | 3 | harness | improvement | The trust question is asked once, on the real screen | On first run, the trust question comes as a plain numbered menu, and can come back. It will be asked once, on the trust screen, after the install. | new |  |
| 2026-12-26 | 3 | harness | improvement | First setup lists providers by name, with a description | Your first choice in the terminal is a list of bare ids, hardest first. It will show names and descriptions, with providers that need a typed address last. | new |  |
| 2026-12-26 | 3 | harness | bug | The welcome stops saying No provider yet | After you choose a model, the terminal welcome still says No provider yet. With this, it updates at once. | merged |  |
| 2026-12-26 | 3 | sdk | bug | Reload loads what you changed, new mods too | You make a new mod or change your extension, reload as the docs say, and are told there is nothing to reload. Reload will load it, and name what changed. | new |  |
| 2026-12-26 | 3 | sdk | enhancement | Try one tool of your extension without a model | The test command says ok although it only starts your extension. It will say what it checked, and run one of your tools with the input you give, so you see its answer. | new |  |
| 2026-12-26 | 2 | sdk, harness, desktop | enhancement | A failing extension tells you and your agent why | When an extension or a view fails, the reason is in a log nobody reads, or nowhere. One list for each extension will say what failed, when, and how to fix it. | new |  |
| 2026-12-26 | 3 | sdk | enhancement | ext pack prints the list entry and a working link | Publishing ends with a page you do not have, and you write the list entry by hand. ext pack will print it, with a link to the published page. | merged |  |
| 2026-12-26 | 3 | sdk | bug | Pack, check and install agree, up to the list entry | Packing, checking and installing look for different files, so sharing an extension fails on Windows, and the last step names a page you do not have. They will agree, and print the entry to publish. | new |  |
| 2026-12-26 | 3 | sdk | bug | A new extension builds, type-checks and packs as written | The starters need files only our own copy of the code has: red lines in the editor, no release steps, a pack that refuses the result. Every starter will work in an empty folder. | new |  |
| 2026-12-26 | 4 | harness | improvement | Help says what Orrery is and how to make extensions | The help of orrery opens with words for maintainers and never says how to create an extension. It will say what Orrery is, and what you can do. | new |  |
| 2026-12-26 | 4 | sdk | improvement | Teach ext dev as the way to work on an extension folder | Helps new authors, who meet two commands for the same thing: install --link in the tool scaffold and the docs, ext dev in the view scaffold. The scaffolds also write an older spelling of the manifest, while the tutorial starts from a hand-written one. Change: teach ext dev everywhere, keep install --link for the workspace and for scripts, write the current manifest spelling in the scaffolds, and build the tutorial on the scaffold. Places: orrery-cli-core/src/cmd/ext/new.rs and new/view.rs, docs-site first-extension.md, install.md, manifest.md and cli.md, and the first extension clip. | merged |  |
| 2026-12-26 | 2 | harness | enhancement | Allow this exact command for the session, and say when every command is allowed | Anyone in a long session. Today it is yes each time, or a, which allows every command for the session. A rule does not help: naming a command in allow denies the unnamed ones, and ask is walked before allow, so git freely and ask for the rest cannot be written, though permissions.md advises it. With it: the consent bar also offers always allow git status here; it writes one visible rule and other commands still ask. Evidence: Claude Code saves the shown prefix per repository. Why us: Orrery already splits chained commands and explains rules. Smallest: one key for this session, then saving. Check: git status runs, npm test asks, git status followed by rm asks. Left open in decisions 0132 and 0041; needs a decision. Places: orrery-policy engine.rs near 274 and 399, orrery-config merge.rs, the consent element in every client, boards, permissions.md. Against: it touches the boundary, so an ask written by a person or a managed layer must still win. | built | run13: Trusting one command leaves the others as they were |
| 2026-12-26 | 1 | harness, desktop | bug | A permission prompt or a question rings, and Desktop shows it as needing you | Someone who switches window while the agent works. Today the bell and the notification come only when a turn ends, so a prompt is silent; after 60 seconds it is denied and the model is told the person is away. They come back to unfinished work. With it: the terminal rings and says needs approval with the command, and the prompt waits while someone who can answer is attached. Smallest: notify on a prompt or a question, which can ship alone, then a longer or configurable wait; run -p still refuses at once. Places: ratatui app.rs near 1730, orrery-policy engine.rs near 186 and 778, cmd/acp.rs near 1338, permissions.md, a config key. Against: the 60 seconds is deliberate in plan 37, so keep a long limit. | built | run18: It calls you when it needs you, and only then |
| 2026-12-26 | 2 | desktop | bug | Continue opens the conversation of that session | With two sessions of one agent in one folder, Continue can open the folder's last conversation in both, and messages can go missing. Each will return to its own, or say that it cannot. | new |  |
| 2026-12-26 | 2 | desktop | bug | Review comments stay with their session after restart | After a restart, your queued review comments can land on another session. With this, they follow their own session. | merged |  |
| 2026-12-26 | 3 | desktop | enhancement | New worktrees get the files listed in .worktreeinclude | A new worktree lacks your local settings files, so the app or its tests fail until you copy them. Orrery will copy the ignored files you list. | merged |  |
| 2026-12-26 | 2 | harness | bug | Large MCP servers show all their tools | From a large MCP server only the first page of tools is read, with no message. With this, every page is read. | merged |  |
| 2026-12-26 | 2 | harness | bug | The model gets tool results as text and pictures | A screenshot from a tool reaches the model as a wall of text it cannot see, and you pay for it. It will see the picture, and plain text comes without extra marks. | new |  |
| 2026-12-26 | 3 | harness | bug | A newer MCP server connects, or says why not | A server that speaks only the newest MCP version does not work with Orrery, and the error can hide why. You get the reason, then the connection. | skipped |  |
| 2026-12-26 | 3 | sdk, harness | bug | An extension that declares an MCP server brings it | An extension can declare an MCP server, but installing it does not add the server. With this, the install brings it. | new |  |
| 2026-12-26 | 3 | site, harness | bug | Links from the site and errors work | Some links land in the wrong place or on a missing page. With this, they reach the section they name. | new |  |
| 2026-12-26 | 2 | site | bug | The harness page only calls built in what is | The harness page says some extensions ship with orrery when a fresh install does not have them. With this, it shows what is true. | merged |  |
| 2026-12-26 | 3 | site | improvement | Docs search shows the section and line that answer | Docs search only hides sidebar links, so an error you paste may lead nowhere useful. It will show the page, section and matching line, best first. | new |  |
| 2026-12-26 | 3 | site | enhancement | Your agent can read the docs, page by page | You tell your agent to read the docs, but it finds one link and web pages only. It will get a list of every page, each also as plain Markdown. | new |  |
| 2026-12-26 | 2 | desktop, relay | bug | A network blip keeps your relayed machines | If reading the list of your relayed machines fails once, they are all removed. With this, the last list is kept. | merged |  |
| 2026-12-26 | 2 | desktop, relay | bug | Your machines stay listed and reconnect by themselves | One network hiccup removes all your relayed machines, and after sleep a dead one still reads connected. Machines will stay listed, show their real state, and reconnect without you. | new |  |
| 2026-12-26 | 1 | harness | bug | A forked agent reads its history in the right order | Someone whose agent starts another one with the whole conversation (context fork). Today the new branch numbers its turns from 1 again, and the view sorts the turns of parent and child together by that number, so they interleave and the model reads a scrambled conversation, with no error. With it: the turns of the parent come first, then those of the child. Evidence, by reading: orrery-ext-session-sqlite lib.rs near 280 registers the child at 1; read.rs near 532 returns the rows in the right order; orrery-session algebra.rs near 180 sorts them by number; the fork is started in orrery-agents lib.rs near 1365. The tests compare two uses of the same sort, so they miss it. Smallest: a test with three parent turns and two child turns, seen failing first, then keep the order of the ancestry. Check also compaction: the watermark is compared with the same numbers and is looked up on the child only, so a fork of a compacted conversation gets the whole history back. | built | run16: A helper keeps its history, its report arrives and it can go on |
| 2026-12-26 | 2 | desktop | bug | A session stops saying working after Esc or an error, and Orrery's own agent shows its state | Someone with several sessions who looks at the dots to know which agent works, is done or needs them. Today only the Claude Code launcher reports through hooks; the launchers of Codex, Copilot, Cursor, pi, Gemini and Orrery set no state and depend on a terminal signal, and our own agent never sends the one for working. The state can also stay stuck on working: it has no time limit, and the Claude launcher listens to Stop but not to an interrupt or a failure. With it: each agent shows working, needs you and done, also after Esc or an error. Evidence, by reading: orrery-node terminal/signals.rs near 57 and 92, ratatui host.rs near 516, the orrery.toml of each launcher, launchers.md near 95. First find out what each CLI really sends. Smallest: our own agent and the stuck state of Claude Code. Staying awake and phone alerts depend on it. Against: some CLIs may offer no signal. | built | run18: It calls you when it needs you, and only then |
| 2026-12-26 | 2 | site | bug | permissions.md says what happens to a chained command | Someone who writes a narrow allow rule. The page says in three places that a chained line it does not cover is asked, but naming one command drops the built-in ask, so the line is denied, as the same page says further down. With it: the three places say denied, and the last limit warns that allow rules deny what they do not name. Places: docs-site/use/permissions.md near 39, 161, 162 and 165; check each with orrery permissions explain. | built | run13: Trusting one command leaves the others as they were |
| 2026-12-26 | 3 | harness | bug | A cancelled MCP call stops on the server | You press Esc on a slow MCP call, and the server is not told in a way it understands. With this, it is told to stop. | merged |  |
| 2026-12-26 | 2 | desktop | bug | Pull requests view: review in a new worktree works | Opening a pull request in a new worktree may fail after the worktree is made. With this, the branch would be checked out there. | merged |  |
| 2026-12-26 | 2 | harness | bug | The limits in your profile really hold | A profile that names its extensions still loads them all, and a budget under a profile name with a dot is not read. Each limit will hold, or the start says it does nothing. | new |  |
| 2026-12-26 | 3 | site | improvement | Docs: a recipe to run until the tests pass | Someone who wants the agent to go on until a command passes, alone or in CI. It can probably be done today with a small loop around orrery --continue run -p, and no page shows it. With it: a recipe in docs-site/automate/run.md, for a Unix shell and PowerShell, with a cap on tries, a budget per try, the allow rules a run with nobody needs, and a look at the changed tests at the end. Run it once for real with the fixture provider. The same page promises an exit code for a grader or gate that said no, which nothing sends: correct that line, near 55. | built | run12: Leave an agent until a command passes |
| 2026-12-26 | 3 | desktop | feature | Together: one running app of what all your agents are building, where pointing at a part reaches the agent that made it | Problem: Someone has Claude Code, Codex and Orrery's agent on one shop, each in its own folder. To see the work they run three servers and look at three shops, none of which will ship. When something looks wrong, they hunt for the right terminal. Whether the pieces fit shows only at the merge. With it: They open Together, tick the sessions, and type pnpm dev and the page once. One shop runs with all three pieces, uncommitted work included. Each session has a switch: Discounts off, and the page changes while the server stays up. When an agent ends a turn, its work joins. If two changed the same lines, both rows say so, and the later one waits outside. They press Point and pick a part. The outline says Discounts, Codex. They type "too wide on a phone" and press Send. Codex fixes it in its own folder, and the page reloads. A part no session touched says so and asks who should take it. Smallest version: the running copy, switches, joining and clashes, for one git repository on this computer. Only Together's copy is written: no agent's folder, no branch, not main; the shared .git gains objects and a worktree entry, which the Worktrees list must know. In the first version the person opens New session in the copy and types the command there, so the copy is a workspace (0177) and no new kind of question is needed. Pointing comes next. The way there: 1. A job on the node builds the copy, answers at once and reports progress: a snapshot of each folder, combined with git merge-tree, one commit per session. Reuse snapshot of the handoff (harness/core/crates/orrery-node/src/cmd/handoff.rs 355 to 457): it has an index of its own and leaves out untracked secrets; it sits behind the cloud feature, so move it out. Promises needs the same copy, write it once. 2. An extension: switches and clashes, and a call that can name this computer. 3. Views hear that an agent finished, so work joins by itself; Join now stays, since not every agent reports its end. 4. Point and its note come from Punch list. Together adds the name: the page gives file and line, git blame in the copy gives the session. 5. Check: when tests fail, run them without each session in turn. When leaving out either of two sessions passes, say that these two do not work together. Evidence: Test "on the merged code, not on each branch": https://stackness.dev/blog/running-coding-agents-in-parallel-git-worktrees-and-the-merge-check (2026-10-24). Closest for one app: GitButler, all agents in one folder: https://docs.gitbutler.com/ai-agents/parallel-agents (undated), and it can take one branch out of the folder and back: https://docs.gitbutler.com/commands/but-unapply (undated); ours keeps each agent of any maker in its own folder. Closest for pointing: a plugin where one choice of session holds for a whole address: https://github.com/rahulshah5/claude-ui-feedback-plugin (undated). A page can tell its file and line, also with React 19: https://github.com/KernelMcgregor/openfleet/pull/261 (2026-12-19). Against: pieces that pass alone and fail together were rare in merged Django pull requests, 1 of 834 runs, while made-up tasks failed in 97 percent: https://arxiv.org/abs/2609.25396 (2026-09-21). Why us: agents of any maker, their folders and the page share one window, and the app knows when each one stops. Needs first: Fmy4x8qwsbj and Fmy5pmzeqax, the copy needs the local settings files and an install. Fmy5ouj4pix for step 3, a view hears that an agent finished. Point of Punch list, Fmy5mr7wvdb, for step 4; if Together gets there first, build that step once, as Punch list describes it. Fmy5nj9l4n8 only for Check, it lengthens exec and no other call. No item: a view that hears how a command ended (harness/clients/app/ui/sdk/app.ts near 87), and a view call that names a machine (harness/clients/app/src/host.rs near 1161). A yes to the exact text of a command, for later, is the one approval described in Promises and Fmy5pmzeqax: build it once. Its board in design/. Shares the reading of merge-tree with Fmy5pry3jl1 and Fmy5pmzgqrr. How a part is traced: the app asks the page for file and line, from a mark on the element or the data of React and the source map; git blame --first-parent in the copy gives the commit, so the session. The name comes from git, never from the page. Line unchanged since the base: No session changed this. Several sessions: all are named, one press changes it. No file and line (pages made by a server, a canvas, a frame, a finished build): Cannot tell from the page, and the person picks, or presses Find out, which loads the page without each session in turn. A style in another file can point at the wrong session, so the box shows the file and the name before Send. Decisions: a proposed one extends 0145 part 3, 0151, 0184 and 0192. It builds on 0153, 0197, 0168, 0177 and 0186. Invariants: none breaks. Notes are typed in the pane, not in the page (12). An agent gets another's change, or a note, only when the person presses Send (13). Traps: work joins at the end of each turn and the server runs it as the person, outside the agent's own sandbox, while the text pnpm dev stays the same: ask again when scripts, the lockfile or the server's config change. The page is code the agents wrote, so what it says is data: resolve its path inside the copy, pass it after two dashes, send only the checked file, line and the person's words. A session that merged a newer main gets the lines of main blamed on it, so merge the newest base first as its own commit. The server may change tracked files in the copy; an update overwrites them there only. A view can run git in the folder of a session, but cannot set an index of its own, and the copy is no workspace yet (harness/core/crates/orrery-policy/src/view.rs near 795). New node calls join the list at host.rs near 1132, and older nodes lack them (0180). Pointing crosses two extensions, so Browser needs a declared run grant (0168) to ask Together for the name. One database serves all pieces, so two migrations can still collide. Check runs a failing set twice first. Two sessions in one folder are one row. Not run: the blame step on a combined copy, prove it first with a small repository; the speed on a large one; submodules and large files. Left out: one shared copy for a whole team, it needs a computer that is always on and a sign-in, and Cloud comes later. | skipped |  |
| 2026-12-26 | 5 | desktop | feature | Your agent runs a command on your other computer | Your agent says "done", but it only tried on this computer. It can now run the same command on your other one, and look at the app's window there. | new, big |  |
| 2026-12-26 | 4 | site | improvement | The home page starts from how you work today | You already run agents, and the home page reads like every other feature list. You pick how you work and see what would change. | skipped |  |
| 2026-12-26 | 1 | harness | bug | A command with long output keeps its exit code and the end of its output | Someone whose agent runs a test suite with a lot of output. When the output passes the limit, builtin.bash returns that it was cut before it looks at the exit code (orrery-ext-tools-builtin/src/bash.rs near 97), so a failed run looks only cut and the agent can take it for a success. Seen in the code, not run. With it: the result carries the exit code and the cut output, and the model reads both. Test: a command that prints past the limit and exits 1. Check the other places that return early, and tools of other extensions that start a process. | built | run20: Long output keeps its exit code and its end, and the agent can read what was kept |
| 2026-12-26 | 3 | harness | bug | orrery eval refuses to compare two profiles | orrery eval with two profiles plays the same recorded answers for both, so their agreement means nothing. Until it can run the real agent, it will refuse and say why. | new |  |
| 2026-12-26 | 2 | site | bug | The site only promises what Orrery does today | The home page promises commits from the Changes window, and the harness page calls four extensions built in that a fresh install lacks. Both pages will say what is true. | new |  |
| 2026-12-26 | 3 | harness | bug | Errors name a command that exists | Some config errors tell you to run orrery config doctor, and no such command was found. With this, they name one that works. | merged |  |
| 2026-12-26 | 3 | harness | bug | The audit shows every change a rule makes | A default rule of an extension can change the input of a call without any record. With this, the audit shows it. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Send a failed pull request check to its agent | When a check fails on a pull request, you carry the log to the agent by hand. The session will show failing checks and send the log for you. | merged |  |
| 2026-12-27 | 2 | harness | improvement | Allowed commands stay allowed when you chain them | You allowed cargo test and git, yet a line that chains them asks every time, and a script is refused. Each part will be checked on its own, and the strictest answer wins. | new |  |
| 2026-12-27 | 3 | harness | enhancement | Copy one code block of an answer, clean | Selecting a command from an answer takes the code border with it. You will type /copy and take just the block you want. | new |  |
| 2026-12-27 | 3 | sdk | enhancement | The agent sees the view it is building | An agent writing a view cannot learn what it drew or why it failed. It will be able to ask, then fix and look again. | merged |  |
| 2026-12-27 | 3 | sdk | enhancement | A new view opens in your editor without errors | A new view shows red lines in your editor and has no test. It will install cleanly, know the tags, and pass a sample test. | merged |  |
| 2026-12-27 | 3 | desktop | enhancement | Paste or drop a file to a remote agent | With an agent on another machine, pasting or dropping a file is refused. The file will be sent over, saved there, and its path typed. | new |  |
| 2026-12-27 | 3 | site | bug | The extensions page says which work with your agent | The extensions page does not say that many entries act only on Orrery's own agent. With this, it groups them. | merged |  |
| 2026-12-27 | 2 | harness | bug | A plan limit does not invent a retry time | At the limit of a Claude plan you can read try again in 2s, which is not when the limit ends. With this, no time is invented. | new |  |
| 2026-12-27 | 4 | site | bug | The docs of the desktop app and views say what is true | Someone who follows the pages. desktop.md near 1563 says there is no folder picker, lines 430 describe it; desktop-extensions.md near 519 says no key opens the outline, one does; near 95 a sentence lost its start; near 461 a line is twice; views.md near 1236 says a hidden Rust view gets ticks, 1034 and 1201 say no; views.md near 1276 says calling another extension is not built, 445 shows it. | merged |  |
| 2026-12-27 | 1 | harness | bug | A rule for a command also allows it with nothing after it | Someone who writes allow = ["spawn(cargo test *)"], as the docs advise, and whose agent runs cargo test. It is refused and not asked, because the star needs a space and something before it (orrery-policy/src/match.rs near 253), and the refusal of a bare command suggests a rule that does not match it either (engine.rs near 1084). Claude Code lets a star at the end match the bare command: https://code.claude.com/docs/en/permissions . Works when cargo test, cargo test -p x are allowed, cargo tester is not, and every suggested rule allows the line it was suggested for. | built | run13: Trusting one command leaves the others as they were |
| 2026-12-27 | 3 | desktop | enhancement | Files and Changes in a folder of several repositories | Start an agent in a folder that holds several repositories, and Files, Changes and Review are gone. Files stays in any folder, and Changes lists each repository, read only. | new |  |
| 2026-12-27 | 4 | desktop | enhancement | A stopped session says what it was about | After a restart, eight stopped sessions show only a path and two buttons. Each now shows its last title and when it last spoke. | skipped |  |
| 2026-12-27 | 3 | site | bug | The docs say which folders the views of a repository load from | Someone who commits a view with a repository, as docs-site/extend/overview.md near 72 describes, and whose colleague trusts the folder. In the desktop app it loads only for the folder the app started in, whatever session is open. desktop.md near 1482 and the line after Trust (clients/desktop/ui/notices.ts near 59) also say it will load. Say it on both pages and in that line, with the way round: orrery ext dev on the committed folder. | merged |  |
| 2026-12-27 | 1 | harness | improvement | The agent can read any part of a file | Someone on a local model with a 32k window asks about a 20 KB source file, or a long test log. Today read takes a path and a number of bytes from the start (orrery-ext-tools-builtin/src/lib.rs near 122). A long result is cut to 10 percent of the window, 70 percent of it from the start and 20 from the end, and the message says read parts of it with your tools (orrery-kernel/src/output.rs near 77), which read cannot do; reading the kept copy is cut the same way. The way round is a shell command, asked about each time and refused under run -p. With it: a start line and a number of lines, the lines numbered, and the cut names the next call. Compare: https://opencode.ai/docs/tools/ pages with offset and limit; Pi does too. Weighed: a larger cap, which fills small windows; an outline first, a parser per language; a helper agent, costly and inexact. Works when a model with a 32k window quotes a line from the middle of a 60 KB file under run -p with no shell. Also: the broker ignores the offset of a read (orrery-harness/src/broker.rs near 803), so an extension silently gets the start. Decision 0119. Against: a small model may page through whole files, and limit means bytes today. | built | run17: The agent reads and searches exactly what it asked for |
| 2026-12-27 | 1 | harness | bug | Edits work on files with Windows line endings | An edit of several lines can fail on a file with Windows line endings. With this, it lands and keeps those endings. | new |  |
| 2026-12-27 | 2 | harness | improvement | The conversation is on screen when you come back | Resume a session and earlier turns are not drawn, so you cannot see what was decided. The last turns will be there, above your input. | new |  |
| 2026-12-27 | 2 | sdk, harness | bug | A guard that can never match is reported | You write a guard for bash, but the tool is called builtin.bash. It never matches, and every call passes in silence. Loading will name the mistake and the right tool. | new |  |
| 2026-12-27 | 3 | site | bug | The docs say what is not open yet | Someone with a laptop and a desktop opens Machines in the docs. ssh and the relay are offered as equal choices (docs-site/use/desktop.md near 1033) with no word on where a relay comes from; cloud.md near 9 and phone.md near 9 speak in the present, while the home page says Coming soon (landing/index.html near 562); running your own also needs a control plane that no page explains. With it: one line on those pages, not open yet, use ssh for your own second computer. The owner must first say who can use the hosted relay. | merged |  |
| 2026-12-27 | 1 | desktop | improvement | Stopping a session stops what it started | Stop ends only the session's own process, so a server it started could keep your port. Stop will end everything it started, and name what survives. | new |  |
| 2026-12-27 | 4 | harness | bug | Pasting too much text gives advice that works | After a paste over 1 MB, the terminal tells you to @mention a file, but it has no @. With this, the advice works. | merged |  |
| 2026-12-27 | 3 | site | bug | The docs match what Orrery does | Pages on permissions, launchers, views, settings and providers say things that are not so, or leave keys out. One pass corrects them, and a test keeps the tables right. | new |  |
| 2026-12-27 | 1 | harness | bug | Searching one file finds what is in it, and reading from an offset gets that part | An agent told that the whole output is in a file runs grep on that file and reads no match, though the text is there: the walk only lists folders and skips what it cannot list (orrery-harness/src/broker.rs near 617, orrery-ext-tools-builtin/src/search.rs near 149). It answers the same for a folder that does not exist. With it: a file is searched as one file, and a path that is not there is an error that says so. Works when grep on a kept output finds a line of its middle, and a wrong path never reads as no match. | built | run17: The agent reads and searches exactly what it asked for |
| 2026-12-27 | 2 | sdk | bug | An extension that reads from an offset gets that part | An author who reads a large file in pages, as docs-site/extend/first-extension.md near 161 describes. The broker never uses the offset (orrery-harness/src/broker.rs near 803), so each page is the start again, with no error. Works when a file read in two pages equals the file. Needed by Fmy5ki9k7vj for files over 1 MiB. | merged |  |
| 2026-12-27 | 2 | desktop | enhancement | The app understands the status agents already send | Problem: with agents of several makers open, a person cannot trust the dots, so they open each session to look. Today only the launcher of Claude Code reports through hooks; the others fall back to the bell and OSC 9, and osc_state drops everything else (orrery-node/src/terminal/signals.rs near 200). OSC 7501, a small protocol for the status of a program, says idle, working, blocked with its reason, done or error: https://www.superlogical.com/rex/docs/build/program-status . another product lists the agents it saw send it, Claude Code, Codex, Copilot, pi and OpenCode, not Gemini or Cursor: https://github.com/stablyai/orca/blob/main/src/main/agent-hooks/README.md ; Claude Code names it in https://code.claude.com/docs/en/terminal-config.md . Rivals that read it: another product, cmux, iTerm2, Rex. Weighed: hooks for each agent; titles or the screen; asking each agent again and again. Smallest: read the main record, answer the probe once, blocked is needs you, error is needs you with failed, idle never announces a success; once a terminal sent it, ignore its OSC 9 and bell; the permission hook of Claude stays. Traps: nothing found on it through the Windows console, test first; a dev server can keep Claude on working; we cut a message at 1024 bytes and a report may be 4096; any printed text can fake a state, so it never enables Allow. Completes Fmy4xf2sfaw; Fmy4x8sgfuj and Fmy4x8slrl6 wait on it. Amends decision 0151. | built | run18: It calls you when it needs you, and only then |
| 2026-12-27 | 3 | desktop | improvement | Done says what the agent answered | Every done message looks the same, so you must open each session. It will show what Claude Code answered or asked. | merged |  |
| 2026-12-27 | 2 | harness | enhancement | A background command calls the agent back when done | A long command ends after the agent's turn, nobody tells the agent, and work stops. Its result will start a new turn. | new |  |
| 2026-12-27 | 1 | harness | bug | Writing no longer destroys unreadable characters | An agent can rewrite a Windows-1252 or UTF-16 file and lose every accented letter. With this, such a write is refused. | new |  |
| 2026-12-27 | 2 | harness | improvement | A tool says which arguments it ignored | Someone whose agent reports that a function does not exist when it does. Today the built-in tools accept arguments they do not know and say nothing (orrery-ext-tools-builtin/src/lib.rs near 127), so grep with glob searches everything and read with offset returns the start; and grep answers no match without naming ignored paths, files that are not text and folders it could not list (search.rs near 162, orrery-harness/src/broker.rs near 618 and 643). With it: no match for X, not searched: 212 ignored paths, 1 file that is not text; and glob is not an argument of grep, it takes pattern, path, max_matches. Evidence: https://github.com/anthropics/claude-code/issues/84161 , https://forum.cursor.com/t/agent-grep-tool-silently-returns-no-matches-inside-root-gitignored-nested-repos/179382 , https://github.com/anthropics/claude-code/issues/50184 , https://lucumr.pocoo.org/2026/7/4/better-models-worse-tools/ . Weighed: accept the names of other agents; strict decoding; better descriptions; refuse everything unknown. Chosen: a tool that only reads runs and says first what it ignored, a tool that writes or starts something refuses. Counts only, never names of refused paths. After Fmy5kmi4dke. Against: refusals cost turns, so measure on a local model. | built | run17: The agent reads and searches exactly what it asked for |
| 2026-12-27 | 1 | site | bug | Quickstart works with only the desktop app | Quickstart fails for a newcomer with only the desktop app, or using PowerShell. With this, copy and paste works. | new |  |
| 2026-12-27 | 4 | site | bug | The launchers page says what sets needs you | An author of a launcher. docs-site/extend/launchers.md near 234 says needs you shows when a program sets its title, and titles are ignored (orrery-node/src/terminal/signals.rs near 255); near 95 it does not say that any OSC 9 text counts as needs you, so a program that uses it for a finished turn looks as if it asks. | merged |  |
| 2026-12-27 | 3 | harness | improvement | An empty search says what it did not search | Your agent says a function does not exist, when it sits in an ignored folder. An empty search will say that ignored files were skipped. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | New session offers Grok Build, beside Cursor | Cursor's install page now leads to Grok Build, which New session has no launcher for. You will get one, and Cursor stays if you have it. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | A launcher for Antigravity CLI | Someone who used Gemini CLI with a personal account or a Google AI plan: that access moved to Antigravity CLI, command agy, on June 18, 2026, https://github.com/google-gemini/gemini-cli . Licences and paid keys stay with Gemini CLI, whose launcher comes with the Gemini provider and stays. Today agy runs only as Other command, with no icon, no Continue and no install link. A launcher is one file of data. Flags: --conversation ID, -c or --continue, --model, --effort, https://antigravity.google/docs/cli/reference . | merged |  |
| 2026-12-27 | 1 | desktop | bug | Continue reopens your conversation with Orrery's agent | In the desktop app, Continue for Orrery's own agent always starts a new conversation. With this, you get yours back. | new |  |
| 2026-12-27 | 2 | harness | improvement | Trusting one command does not refuse all the others | Someone who adds allow = spawn(cargo test *), as the docs and our own refusal advise. Before, each command was asked about; after, every other command is refused and not asked, so trusting one command makes the agent less able. Cause: a layer that names an aspect replaces its default (orrery-config/src/merge.rs near 195, decision 0132), and ask is read before allow (orrery-policy/src/engine.rs near 399), so git freely, ask for the rest cannot be written. With it: a command no rule covers is asked, as for a person with no rules. Weighed: better splitting only (Fmy5jlt341a); a new key else = ask, which nobody finds; the default ask read last, after every allow. Smallest: spawn only, the layers of the person and of the project; a managed layer that names spawn stays closed; deny and a written ask still win; run -p still refuses. It makes the page true that Fmy4xmerwuh would rewrite, softens Fmy5jpt9nqw and Fmy5jlt341a, and opens Fmy4xmec54y. Amends 0132. Against: some rely on only what I name, which must stay possible. It moves a default of the boundary, so the user decides. | built | run13: Trusting one command leaves the others as they were |
| 2026-12-27 | 1 | harness | bug | Orrery knows how much text a local model holds | With a local server, Orrery assumes far more room than the model has, so the start of your talk is dropped silently. It will ask the server, and refuse a size it cannot use. | new |  |
| 2026-12-27 | 3 | desktop, sdk | enhancement | Make an installed view yours, and let your agent change it | You dislike a small thing in a view, and an update would erase your edit. Make it mine gives you your own copy with your agent in it, and each save shows at once. | later |  |
| 2026-12-27 | 3 | harness | bug | A tool call cut at the output limit says so | When a large write is cut off, the model is told its format is bad and may repeat it. With this, it learns why. | merged |  |
| 2026-12-27 | 3 | desktop | improvement | Worktrees warns before deleting a folder in use | Delete in Worktrees does not say that an agent still works in that folder. The question will say so. | merged |  |
| 2026-12-27 | 2 | harness | improvement | A run says what it was refused | A nightly job can look green though its main step was refused. The run will list every refused call, and can fail on any. | merged |  |
| 2026-12-27 | 1 | harness | bug | orrery attach -p fails when the run fails | A script using attach -p would see success even when the run fails or the connection drops. With this, it sees failure. | merged |  |
| 2026-12-27 | 2 | desktop | enhancement | Review shows the branch's work, committed or not | Once your agent commits, Review says there are no changes and you cannot comment. It will show everything since the branch left the default branch. | new |  |
| 2026-12-27 | 1 | desktop | bug | Delete session can really remove its worktree | Also remove its worktree fails today, after your agent was already stopped. Delete will check first, say what you would lose, and stop nothing when it cannot work. | new |  |
| 2026-12-27 | 3 | harness | enhancement | Text piped into orrery run is read | Pipe a diff or log into orrery run -p and it is ignored without a word. It will join your message as an attachment. | new |  |
| 2026-12-27 | 2 | harness | bug | What you typed is never lost | Clearing or replacing a half written message can lose it for good. With this, the up arrow brings it back. | new |  |
| 2026-12-27 | 2 | sdk, site | bug | Extension doc examples work when copied | Some examples in the extension docs do not do what they say, sometimes silently. With this, they work when copied. | new |  |
| 2026-12-27 | 3 | site | bug | The extensions page tells the truth about each one | Nothing says that most extensions act only on Orrery's own agent, and the page misstates what each one asks for. Two headings will split them, and each page lists what is really asked. | new |  |
| 2026-12-27 | 3 | harness | enhancement | Reply to the last answer in your editor, quoted | Answering several points of a long plan means scrolling and remembering. /reply will open the answer, quoted, in your editor. | new |  |
| 2026-12-27 | 2 | desktop | bug | Add a machine finds Orrery after installing it | After a good install on your Linux box or Mac, the app can say Orrery is not there, again and again. With this, it finds it. | new |  |
| 2026-12-27 | 3 | harness | enhancement | Find in the conversation | In a long full-screen session you cannot search for an error or command seen earlier. You will press ctrl f and find it. | new |  |
| 2026-12-27 | 3 | harness | improvement | Orrery says when it skipped your CLAUDE.md | With AGENTS.md and CLAUDE.md in one folder, only AGENTS.md is read, and nothing says so. You and the model will be told. | merged |  |
| 2026-12-27 | 4 | harness | bug | A node open to your network answers locally | A node opened to your network would refuse commands from its own machine. With this, they work. | new |  |
| 2026-12-27 | 2 | desktop | feature | Punch list: point at what is wrong, send it all at once, check it all at a glance | Problem: Someone tries the app an agent just built. A menu covers a button, a total is wrong, a terminal warns, one diff line is odd. Each must be put into words. Then the agent says all done, and they must remember and find every spot again. With it: They press Point above the page, press the wrong thing and type "covers Pay now". A pin stays and keeps a picture of its spot. Terminal lines, files and the diff take notes into the same list. One Send gives the agent one numbered message in plain text. When it stops, "9 to check" opens one screen with nine rows: the note, then, now. Files and diffs show old and new lines; a terminal note shows its lines and whether they came back. They tick seven at a glance, press Not yet on one (it goes back), and open the real page only for the last. Only the person ticks. Smallest version: all of that for one session; pictures stay on this computer. The way there: every step works alone. 1. Review's queue becomes the list: each note gets a place, number and state (review.ts near 27 and 411). 2. Point, in the Browser extension: Native Shell 0.6.1 already runs a script in a page and hears back. 3. To check: one row for each note, then and now for files and diffs; views learn when an agent finished (clients/app/ui/sdk/app.ts near 87). 4. Note on a terminal selection (terminal.tsx near 545). 5. Pictures of the page: the web view takes none, so the app pictures its own window (clients/app/src/window.rs), and a second pane visits each address for "now". A menu that was open does not open again by itself: the row then says it could not get back to this spot, never a wrong "now". A new decision extends 0151, 0153, 0168, 0178, 0184 and 0192. Evidence: https://hackernoon.com/i-counted-every-time-i-corrected-my-coding-agents-here-are-the-7-mistakes (2026-12-22): 87 of 294 corrections were "said done, still broken", many in the UI. https://github.com/openai/codex/issues/22719 (2026-05-14, closed a day later, one key now sends several): people object to sending notes one by one. Closest: https://orca.dev/docs/browser/design-mode removes notes once sent; https://crit.md (2026-09-29) keeps them open, also on running pages, but lists no terminal; https://developer.chrome.com/blog/devtools-agents-context-comments (2026-12-08) queues comments, and the agent closes them. No then-and-now screen for pages was found. Why us: any agent's page, terminals, files and diffs share one window, and the app knows when it stops. Needs first: Fmy4x8qrnli. Invariants: none breaks; notes are typed in the pane, never in the page (12). | split |  |
| 2026-12-27 | 2 | desktop | bug | On a Mac, pasting a screenshot reaches the agent | On a Mac, pasting a screenshot into Claude Code in the desktop app is refused. With this, the agent gets the image. | new |  |
| 2026-12-27 | 2 | desktop | feature | Open any session of the app from any terminal | A session you started in the app can be reached only in the app. Type one command in any terminal, also over ssh, and go on there. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Choose the text size of the terminal | The terminal text in the app has one small size, with no setting or zoom. You will set it, and change it from commands. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | New session starts your agent with your flags | Picking Claude Code in New session skips the flags you always use. You will set extra arguments once for each agent. | merged |  |
| 2026-12-27 | 1 | desktop | bug | Looking away from an agent does not clear needs you | Someone sees Claude ask for a permission, then switches to the browser. For a program that asked for focus reports, the loss of focus is sent as ordinary input (clients/app/ui/terminal.tsx near 221); the node takes all input as typing (orrery-node/src/terminal/mod.rs near 677) and clears needs you and the question (signals.rs near 114). The session goes back to working, the bell and the tray lose it, and Allow would be refused. That Claude Code asks for focus reports is what users read, https://github.com/anthropics/claude-code/issues/17010 , confirm with one real session. With it: it stays needs you until the person answers. Smallest: the window marks what it sends by itself (focus, answers on colours near 167, moves of the mouse) as not typed, and the node writes it without clearing; an older node still takes it. Test: ask, send the loss of focus, still asked. Mentioned only as a trap in Fmy5n5dh2q2. | built | run18: It calls you when it needs you, and only then |
| 2026-12-27 | 2 | desktop | bug | One stuck session does not stop typing elsewhere | A long paste into an agent that stops reading could freeze your other sessions. With this, only that session waits. | new |  |
| 2026-12-27 | 2 | sdk, desktop | bug | Slow commands in a view end with their result | A slow push or a new worktree of a large repository would fail after 30 seconds while the work goes on. You get the real result. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Performance shows finished agents, with a Stop button | Finished agents keep their memory, and Performance neither says since when nor lets you stop them. It will do both. | merged |  |
| 2026-12-27 | 3 | desktop | improvement | The Mac window rests when minimised | On a Mac, the minimised app keeps waking as often as when you use it, also on battery. It slows down, as it does on Windows. | skipped |  |
| 2026-12-27 | 4 | harness, sdk | bug | Private GitHub extensions install and show new versions | You cannot install your extension from a private repository, even with a token. New versions of repository installs are not marked. Both will work. | skipped |  |
| 2026-12-27 | 3 | desktop, phone | feature | Answer your agents from your phone | You go out, and an agent waits for a yes until you are back. Open a page on your phone: read the command, press Allow, and see what another agent has built. | new, big |  |
| 2026-12-27 | 2 | desktop | improvement | See the whole command before you press Allow | In Needs you, the row only says that the agent wants to use Bash, so you allow it blind. You will read the command itself, and get only Open when it does not fit. | new |  |
| 2026-12-27 | 2 | harness, sdk | bug | Naming a model of another provider is refused clearly | An extension or agent that names another provider's model gets it sent to yours, where it fails. You would be told why instead. | new |  |
| 2026-12-27 | 4 | harness | bug | orrery replay says it leaves out subagent work | You replay a session to see what a subagent did, and it is not there, though the docs promise every frame. You would be told it is left out. | merged |  |
| 2026-12-27 | 2 | harness | bug | The agent can read back the output that Orrery kept for it | Someone runs the own agent of Orrery in the desktop app in a folder they picked. A build prints more than the cap, or runs in the background; the agent is told to read the kept file and the rules refuse it, so it runs the command again. The released app does not have this: its agent works in the home of Orrery, where the state is too. run2 and run3 of the builder bring it, since the home is closed to file tools (orrery-policy/src/home.rs) and the session works elsewhere. Today it already happens to sessions in a worktree made by the node and to nodes with their own state folder. No other tool gives the output; the shell can, after a question, and never under run -p. With it: a session reads its own kept output and logs wherever they are, and deny rules still win. Read in the code, not run. | built | run20: Long output keeps its exit code and its end, and the agent can read what was kept |
| 2026-12-27 | 3 | site | improvement | Docs: comment on Claude Code plans in Files | To change two points of a long plan, you type them from memory. A short recipe will show how to comment on the plan in Files. | skipped |  |
| 2026-12-27 | 1 | desktop | bug | Quit asks about files you have not saved | Only the close button asks about unsaved files. Other ways out would close the app and lose your change. All of them will ask. | new |  |
| 2026-12-27 | 2 | desktop | bug | On a Mac, the menu says Orrery | The menu bar of the Mac app reads nsh and Quit nsh. It will read Orrery. | merged |  |
| 2026-12-27 | 2 | desktop | bug | The Mac app opens despite a stuck shell profile | A program started in the background by your .zshrc can keep the app from ever opening. It will open after a short wait. | new |  |
| 2026-12-27 | 3 | desktop | bug | Mac banners when an agent you watch finishes | On a Mac you would get a banner for the agent you are already watching, though the docs promise never. You get none. | merged |  |
| 2026-12-27 | 1 | desktop | bug | On a Mac, Option types your keyboard's characters | In the Mac terminal, Option would not type characters such as the at sign on a German keyboard. Your keyboard's characters will work. | new |  |
| 2026-12-27 | 2 | desktop | improvement | The Mac app has Mac keys and its own name | On a Mac, cmd T does nothing, cmd W can close the whole window, the menu says nsh, and banners come for agents you are watching. These four will work as you expect. | new |  |
| 2026-12-27 | 2 | harness | bug | Screen reader mode asks its questions as numbered lines | With screen reader mode on, the question to trust a folder and the model list never appear, so you cannot answer. They become numbered lines: type the number. | new |  |
| 2026-12-27 | 2 | desktop | improvement | Agent text stays readable on the light theme | Colors made for a dark screen can be nearly invisible on the light theme. Text too close to its background will be adjusted until it reads. | new |  |
| 2026-12-27 | 3 | harness | bug | The way back to a session reads on white terminals | On a light terminal, the line that says how to resume your session is nearly invisible when you quit. You will be able to read it. | merged |  |
| 2026-12-27 | 3 | desktop | enhancement | One key shows the next agent that needs you | From your editor, you hear an agent waits, then hunt for the window and session. One key will bring you there. | new |  |
| 2026-12-27 | 1 | harness | bug | Light terminals are readable from the first start | On a light terminal, the first screen and the line that resumes your session are near white and cannot be read. Orrery will start with a light look there. | new |  |
| 2026-12-27 | 1 | desktop | crash | Orrery always opens, with your last good setup | Problem: one file holds each folder, session, tab and machine, and when it cannot be read the app does not open. The start loads config-ade.toml before any window and ends on an error (clients/app/src/lib.rs near 92): a wrong edit by hand or by an agent, a key written by a newer version (unknown keys are refused, orrery-config/src/ade.rs near 154, so going back a version or two versions on one synced home stops it), a file cut by a power loss (the shared writer renames without syncing, atomic.rs near 39). An empty file reads as an empty setup, all sessions gone without a word. On a Mac the reason goes only to stderr (clients/desktop/src/main.rs near 129). No copy of the file is kept. With it: the window opens and says your setup could not be read, line 41, opened with the one from 14:32, with Open the file and Use this one; the bad file stays aside; an unknown key gives a notice. Evidence, others: https://github.com/anthropics/claude-code/issues/28847 , 26 thumbs up, where Claude Code recovers from its own copy. Weighed: only a clearer error; sessions in a database, against decision 0003; a full history with undo; the last good copy, chosen. Traps: edit refuses unknown keys too (ade.rs near 1700); a file emptied on purpose; an older app must not write over the newer file; never defaults in silence. | built | run11: Orrery Desktop always opens, with your last good setup |
| 2026-12-27 | 1 | desktop | bug | Installing an update asks about files you have not saved | Someone with an unsaved edit in Files presses Update now, and the edit is lost without a question; with the updates mode auto it can happen at an hourly check with nobody pressing anything. installUpdate goes straight to the host (clients/desktop/ui/update.tsx near 77), which ends the app after starting the setup (clients/desktop/src/update.rs near 750), and auto installs when it finds a version (near 679); askBeforeQuit (clients/desktop/ui/tabs.ts near 196) is not on that path. The popup promises that sessions keep running, so people press it without care. With it: the same question as at the close; in auto the install waits until all is saved and the chip says why. Ask before the download and look again after it. Read in the code, not run. With Fmy5ohg3vrk. | merged |  |
| 2026-12-27 | 2 | desktop | bug | What a view stored survives a damaged file | If a view's stored file were damaged, your waiting review comments would be erased by the next save. The file is kept and you are told. | new |  |
| 2026-12-27 | 4 | harness, desktop | improvement | Old installers and logs no longer pile up | After a year of daily use your home folder can be large, because some things are never removed. Each now has a limit of age and size. | skipped |  |
| 2026-12-27 | 4 | harness, desktop | bug | Two settings changed at once are both kept | If two places change your config.toml at the same moment, one change could be lost without a word. Both will be kept. | new |  |
| 2026-12-27 | 2 | sdk | enhancement | A view knows when an agent is working or done | A view you write cannot tell if an agent is working or done, only that it runs. It will get that state. | new |  |
| 2026-12-27 | 2 | desktop | enhancement | Orrery says when Claude Code waits for its limit and needs you to go on | Someone leaves Claude Code at work, the limit of the plan is reached, and Claude waits to go on alone; after the computer slept it waits for Enter, or it gives up, and nobody is told. Claude Code sends notifications for this since 2.1.234: quota_auto_resume_stale, quota_auto_resume_disabled and quota_auto_resume_fired, https://code.claude.com/docs/en/hooks.md . With it: the first two show needs you, the third shows working. Three more matchers in the hooks of our launcher (orrery-ext-provider-claude-code/orrery.toml near 22), no change in Rust. | merged |  |
| 2026-12-27 | 3 | harness | enhancement | Use orrery with the ChatGPT plan you already pay for | You pay for ChatGPT and have no API key, so you cannot send a first message in orrery. Sign in with ChatGPT and start typing. | new, big |  |
| 2026-12-27 | 3 | desktop | enhancement | Welcome offers the folders you used with Claude Code | You already have projects in Claude Code, but Orrery Desktop opens empty. Press one button, tick your folders, and continue your last conversation there. | new, big |  |
| 2026-12-27 | 2 | desktop | bug | An imported Codex conversation reopens itself | After an import, continuing a Codex conversation would open the folder's last one instead. You get the one you picked. | merged |  |
| 2026-12-27 | 4 | site | bug | The harness page and Settings say what is really there | A newcomer reads Sign in or paste a key on the harness page (landing/harness.html near 1335), and OpenAI has no sign in while Anthropic and Gemini need an OAuth client of their own. desktop.md near 1024 lists the pages of Settings without Migrations and Skill (settings.tsx near 66). | merged |  |
| 2026-12-27 | 2 | harness | bug | A setting you write counts, or Orrery says it does not | Problem: a person cannot tell a setting that works from one Orrery never reads. Someone writes modle, or contextLength = 32768 as a number, and nothing is said, though config.md near 66 promises that a misspelt key or a wrong type fails at load. Only a few tables check their names (orrery-config/src/validate.rs near 146), config set only parses the TOML (edit.rs near 413) and config explain calls the wrong key in force (explain.rs near 108). With it: at the start, config.toml:12 nothing reads this key, did you mean model; config set refuses it, explain says so, a wrong type fails with its line. Evidence, the same fault elsewhere: https://github.com/anthropics/claude-code/issues/94232 , closed as stale without reactions; https://claudelab.net/en/articles/claude-code/claude-code-settings-typo-key-silently-ignored-doctor-gate . Weighed: strict types, loses the lines and an older version would refuse a newer file; record which keys the code reads, false alarms; only a test of page against code; one table of keys, chosen, it serves the loader, set, explain, the page and the test. Smallest: name and type of each core key, checked after the merge, warn on unknown names, refuse wrong types; free parts stay free. Traps: the old provider table, the list of extensions, and live keys no page names (retry.baseMs, node.image) go in first; one false warning teaches people to ignore them. The test that each documented key has a reader is in Fmy4xx7z533. | built | run14: A setting you write counts, or Orrery says it does not |
| 2026-12-27 | 4 | desktop | bug | Settings of the desktop app do what their page says | Someone edits config-ade.toml by hand while the app runs. A wrong layout.height is taken without a message and the next start fails: the watch uses the unchecked load (clients/app/src/config_watch.rs near 18), the start the checked one (lib.rs near 92). After any bad edit notifications.when never notifies again (notify.rs near 311) and updates.mode off offers updates (clients/desktop/src/update.rs near 558), though the page says near 498 that the setup before stays. Settings offers layout.size.right, which sizes nothing (settings.tsx near 586). The page: layout.left makes header buttons, shown is one for each folder, and the table leaves out notifications.cue and volume, log.trace, feedback.errors and terminal.copy-on-select. | merged |  |
| 2026-12-27 | 2 | harness | bug | A context size written as a number is used, and a wrong price is refused | Someone runs orrery config set providers.ollama.contextLength 32768, or writes it by hand as TOML writes numbers. Our own command writes a number (orrery-config/src/edit.rs near 324) that is dropped without a word, and the default size runs; only the text form works (orrery-harness/src/config.rs near 615). Under prices, an entry with a text, a decimal or without outputPerMillion is skipped (near 680), the cost shows a dash and maxUsd stops nothing for that model (orrery-kernel/src/budget.rs near 116). With it: a whole number counts, and what cannot be used is refused with its line. | built | run14: A setting you write counts, or Orrery says it does not |
| 2026-12-27 | 1 | harness | bug | One long task goes on when memory fills | A large task you leave running would stop once it alone fills the model's memory. Its older steps are summarized and work goes on. | new |  |
| 2026-12-27 | 2 | harness | improvement | Your own words survive a shortened conversation | When a long conversation is shortened, a rule you gave can be lost in the summary. Your messages will be kept word for word beside it. | new |  |
| 2026-12-27 | 2 | harness | bug | Summaries use your current model and are never cut | In a long session, the summary still goes to the model you started with, and a cut summary would be saved as whole. Both are fixed. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | A new worktree is ready before the agent starts | Every new worktree lacks your packages and local settings files, so each agent begins by failing. Say once what to copy and what to run, and Orrery does it first. | new, big |  |
| 2026-12-27 | 2 | desktop | improvement | A new branch says where it starts, or main | New session starts new branches from whatever is checked out, without saying. You will see the start point and can choose the main one. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | See which branches still fit, and agents can ask | After you merge one branch, nobody can say which others still fit. Worktrees shows how far behind each one is and what conflicts, and an agent gets the same answer in one call. | new |  |
| 2026-12-27 | 1 | desktop | bug | A question stays until it is answered | Someone whose Claude asks for a permission while its subagents or other tools still work. Each tool that ends reports working through the hook PostToolUse (orrery-ext-provider-claude-code/orrery.toml near 22), and any working wipes the question and needs you (orrery-node/src/terminal/signals.rs near 86, a test near 299 asserts it), so the session leaves Needs you and the bell while the prompt still waits. Subagents fire the same hooks and tools in parallel end one by one, https://code.claude.com/docs/en/hooks . With it: the row stays until an answer, done or exit. Smallest: a working that comes from a hook does not clear a standing permission. Trap: a question answered in another place stays until done. The cause is one flag and one question for each terminal (near 52), which also stands behind Fmy5nuzaxpp, Fmy4xf2sfaw and Fmy5kymb14a. Read in the code, not run. | built | run18: It calls you when it needs you, and only then |
| 2026-12-27 | 2 | harness | enhancement | An agent that goes in circles is stopped, and told why | Problem: a model repeats the same failing step until the person notices. Someone gives a model a task and goes for coffee; nothing in the kernel looks for repeats, turns have no limit in a session and 200 in run (orrery-kernel/src/turn.rs near 629, orrery-harness/src/config.rs near 135). With it: at the third call with the same name, arguments and result, the model is told that it changed nothing and to try another way; if it goes on, the turn stops: read src/a.ts ran 5 times with the same result, with go on or change model. Evidence: https://news.ycombinator.com/item?id=48545304 , gets into loops quite often; https://news.ycombinator.com/item?id=50785159 . Others: Gemini CLI has it on by default, https://raw.githubusercontent.com/google-gemini/gemini-cli/main/docs/reference/configuration.md ; OpenCode had doom_loop, https://opencode.ai/docs/permissions/ . Weighed: a lower limit of turns, cuts good work; a second model as judge; a restart with a clean conversation; exact repeats, chosen, cheap and easy to explain. Traps: waiting for a build repeats on purpose, warn first and let the person turn it off; near repeats and loops inside the thinking are missed. | built | run12: Leave an agent until a command passes |
| 2026-12-27 | 2 | harness | bug | A slow local model is not cut off | A local model that needs over five minutes before answering fails, and your request is sent again. It gets more time and says what it does. | new |  |
| 2026-12-27 | 2 | harness | bug | An empty or cut answer is not called success | A model that returns nothing counts as success, and one whose long write was cut is told its format is bad. You, your script and the model will hear the real reason. | new |  |
| 2026-12-27 | 2 | harness | bug | Ollama thinking models keep their thinking between tools | A thinking model in Ollama loses its reasoning after each tool and starts again. It gets the reasoning back with the results. | new |  |
| 2026-12-27 | 2 | harness | improvement | Orrery uses the MCP servers your project has | A project set up for Claude Code has MCP servers that Orrery ignores without a word. It will use them, after you trust the project. | new |  |
| 2026-12-27 | 3 | harness | bug | A project's unavailable model is refused with the fix | A project can set a model your provider does not have, and it is sent there anyway. It will be refused by name, with the way out. | merged |  |
| 2026-12-27 | 2 | desktop | bug | New session offers Codex models that exist | When you pick Codex, most models in the list are retired or going. You will get today's models. | merged |  |
| 2026-12-27 | 2 | harness | improvement | Orrery says which MCP server fails, and the fix | An MCP server that misses a program or variable is skipped silently. You will be told at start which one, why, and how to fix it. | merged |  |
| 2026-12-27 | 3 | desktop | enhancement | Type a model that is not in the list | New session offers a fixed list of models, so today's new one or a gateway model is missing. You will type its id. | new |  |
| 2026-12-27 | 3 | desktop | bug | Edit session shows only what it can change | Edit session lets you pick another model and effort, then ignores both. It will no longer show them; you pick them in New session. | new |  |
| 2026-12-27 | 1 | desktop | bug | Files asks before writing over the agent's changes | You edit a file, the agent changes it, and Save all erases the agent's work without asking. You will be asked first. | new |  |
| 2026-12-27 | 2 | desktop | bug | Replace changes only what search showed | On very long lines, replace changes more than the count showed. Search also misses files starting with a dot. Both will be fixed. | new |  |
| 2026-12-27 | 3 | desktop | enhancement | Jump through the places the agent names | The agent names files and lines, and you find each one by hand. One key will list them, and Enter opens the file at its line. | new |  |
| 2026-12-27 | 2 | harness | enhancement | Your own agents work in the background, together | Ask your own agents for three reviews and they run one after another while you wait. All will start, and report as each ends. | new |  |
| 2026-12-27 | 2 | harness | bug | The cost shown includes the helpers | The cost on screen counts only the main agent, so helpers can spend far more than you see. You see them included. | new |  |
| 2026-12-27 | 1 | harness | bug | Esc stops your helpers too | When only helpers are working, Esc does nothing, and the effort you ask for is only a sentence in their task. Esc will stop them, and the effort will be set. | new |  |
| 2026-12-27 | 2 | harness | enhancement | A helper that stopped says how to go on, and a message to it is never lost | Someone runs three reviewers; one reaches its 16 turns. A message to it would go on with its thread (orrery-agents/src/lib.rs near 1699 and 2274), but nothing says so, and the main agent starts a new one from zero. A message to one the person stopped answers delivered and is lost, its cancel is never renewed (near 1818). With it: the report of a helper out of turns or failed says that a message continues it; a message of the person to a stopped one starts it again; one of the model is refused with the reason, as in Claude Code, https://code.claude.com/docs/en/sub-agents . Codex users ask for it, https://github.com/openai/codex/issues/19140 . | built | run16: A helper keeps its history, its report arrives and it can go on |
| 2026-12-27 | 1 | harness | bug | An agent that works longer than five minutes still delivers its report | Someone types /reviewer or the main agent calls one of the agents in .orrery/agents, and the review takes six minutes. The call fails with did not answer in time (orrery-host-rpc/src/runtime.rs near 544), the agent goes on and spends, and its report goes to the wait that ended, never to the main agent (orrery-agents/src/lib.rs near 1961 and 1986). wait_for could still fetch it, but the error names no id. With it: at the cut the agent goes to the background, the answer names its id, and its report arrives as that of any helper. Test: an agent that runs longer than the limit still reports. | built | run16: A helper keeps its history, its report arrives and it can go on |
| 2026-12-27 | 1 | desktop | bug | Delete and Discard in Changes leave a way back | In Changes, a delete or discard is final and can take more than the file you chose. The file goes to the trash first. | new |  |
| 2026-12-27 | 2 | desktop | bug | Changes and Review work from any folder | Open a session in a subfolder and Review says files have no changes. A comment you are writing can also vanish. Both are fixed. | merged |  |
| 2026-12-27 | 2 | desktop | bug | A pull request holds all the commits counted | The dialog counts commits you have not pushed, then creates the pull request without them. It will offer to push first. | new |  |
| 2026-12-27 | 2 | desktop | enhancement | SSH asks its questions in the app | Adding a server fails when SSH needs you to confirm its identity or type a passphrase. The app will ask you. | new |  |
| 2026-12-27 | 3 | desktop | improvement | An outdated machine says so and updates from its row | After your desktop updates, a server can stay on an older Orrery, and things fail later. You will see it and update it. | merged |  |
| 2026-12-27 | 2 | desktop | bug | The app asks each machine what it is | Your server may run another system or an older Orrery, but the app treats it like your own computer, so a shell fails to open. It will ask once and act on the answer. | new |  |
| 2026-12-27 | 3 | harness | bug | Workflow steps run as real agents, with their limits | A workflow step ignores the model, prompt and limit you gave it, and one failing command ends everything. Each step will run as its agent, within its limit, and a failure can be handled. | new |  |
| 2026-12-27 | 2 | sdk | bug | New extension and client starters build for outsiders | Following the docs to start your own client or Rust view stops at the first build. It will build, or say first that it cannot. | merged |  |
| 2026-12-27 | 2 | harness | bug | Piping a conversation works after first use | After your first run at a terminal, piping a conversation into orrery fails. It will work. | new |  |
| 2026-12-27 | 3 | desktop | feature | Choices: what your agents decided without asking, clashes first | Problem: Agents left alone settle questions nobody asked them, and settle the same one in different ways. Shop stores dates in UTC, Reports in local time. Each diff looks right alone, so the person finds out when the numbers are wrong. With it: The sidebar shows Choices, for all sessions. It opens with the clashes: "How are dates stored? Shop: UTC. Reports: local time. Which one?" Press UTC, and Reports gets the message, which you see first. Below come the single choices: question, pick, other option, file. Keep, or Change. The next agent CLI, of any maker, reads your answers before it chooses. Smallest version: that list, for agent CLIs in terminals on this computer. An agent notes its pick, and the app saves it. Only then does the agent get the subjects still open in that project, four plain words at most, never a pick. It links its own to the same one. You can split a wrong link or join rows by hand. At most 7 open per session. The way there: 1. By hand: ten finished sessions, and three pairs on one project. Go on if most hold a choice worth changing that the last answer left out, and the pairs link rightly. 2. Mockup, then an extension: sidebar view (0191), actions to note, link and list (0186), sending that asks first (0153). 3. A line in Orrery's skill (0189), and a rule so the CLI does not ask before a note or link. A proposed decision adds to 0188. 4. An agent of another maker reads the diff and adds what was left out. Evidence: https://openai.com/index/human-oversight-of-ai-research/ (2026-12-18, research work): Codex told just under half of its decisions in its last answer. https://hackernoon.com/four-ai-coding-agents-one-codebase-and-a-coordination-problem (2026-10-08, a vendor): the same coder run three times named one column user_id, id, user_id, a choice nobody had asked about. Closest: https://github.com/pirate/codex-structured-steering and https://github.com/isaacpovey/agent-drs . No clashes between agents were found on either page. Why us: agents of any maker write to one list, and the app can type the answer back. Needs first: Fmy4x8qrnli, Fmy5otal4gl. Invariants: none breaks. Between sessions only your answers and those subjects cross, never a pick (7). A choice is never an approval. | skipped |  |
| 2026-12-27 | 5 | desktop | feature | Show a bug once, and agents replay it to prove the fix | You describe a bug, the agent says fixed, and you click through it again. Press That's wrong: Orrery replays your clicks for the agent, and again after later changes. | skipped |  |
| 2026-12-27 | 3 | harness | enhancement | A limit you state holds until the job ends | When you tell an agent no push, it is only advice. It will become a rule that blocks the call. | merged |  |
| 2026-12-28 | 3 | desktop | feature | Promises: Orrery finds what your software must always do, and shows which promises hold, since when, and which change broke one | Problem: A team knows what its product must always do. It stands only in their heads. Several agents change the code, nobody reads every diff, and a customer finds what broke. With it: They open Promises and press Find. Any agent reads the code, the tests and the past bug fixes, and offers up to eight promises in plain words, each with its source: "A paid order is never lost, from a fix in October". They press Yes, No, or reword. For each yes it writes a proof, and a small change that breaks the promise on purpose. Orrery runs both: the proof must pass on the code and fail on the broken copy, or it does not count. Then it runs them through the history, and the page fills in: seven hold, one broken since 3 December, by "faster checkout". They typed nothing. Repair puts an agent on it. When an agent finishes, the promises run in its folder; a broken one goes back to it, three tries. People read the promises first, and the diff only where one moved. Smallest version: one git repository, this computer: offers, proofs seen to fail, history, Check, Repair; no speed promises. The way there: 1. An extension, promises: offers, proofs, Check. 2. History and Repair. 3. Checks when an agent finishes. 4. Speed, with numbers. 5. Another maker's agent attacks a promise. 6. CI. Orrery works after each. Evidence: Most models broke something that worked in over three of four long series of changes: https://arxiv.org/html/2603.03823v2 (2026-03-17). 80 percent of agents' test changes check weakly or not at all: https://arxiv.org/html/2606.18168v1 (2026-06-16). Closest: Kiro, tests from requirements, https://kiro.dev/docs/specs/correctness/ (2026-08-04); Agents Remember, invariants with tests in git, https://github.com/Foxfire1st/agents-remember/issues/111 (2026-11-12). Neither page shows since when a promise holds. Why us: any agent, a folder for each session, and proofs that also run without Orrery. Needs first: Fmy5nj9l4n8 and Fmy5pmzeqax for step 1. Step 3: Fmy4xf2sfaw, Fmy5kymb14a, Fmy5ouj4pix, and the node telling an extension that an agent finished (no item). Invariants: none breaks: no command runs before a yes to its exact text; an edit asks again. | skipped |  |
| 2026-12-28 | 3 | desktop | enhancement | The agent asks its questions before a long run | You leave at six, the agent asks something at seven, and the night is lost. It now tries the job for ten minutes and asks you first. | skipped |  |
| 2026-12-30 | 5 | desktop | feature | Test your app from the screen you are on | You stand twenty clicks deep in a refund and can try one path by hand. Press From here: a hundred copies each try another path and show which ones break. | skipped |  |
| 2026-12-30 | 4 | desktop | feature | Journey: right-click a wrong value, read on one page how it got there | Problem: A developer sees a wrong total. To learn how it got there he must hold eleven files in his head, and loses the thread at the sixth. Agents now write those files, so he answers for a path he never read. With it: His shop runs in the web pane beside his agent. Follow keeps the last two minutes by itself. The total says 37.80; he expected 42.00. He right-clicks it and picks How did this get here? One page opens, from the button he pressed down to that number: only the six lines that made it, each with what went in and came out. The rest is one fold away. The fourth line applies an old discount. He changes it there, or marks it and asks any agent. The page plays again and marks what differs: 42.00. Outside calls get the answers of the first play, so nobody is charged twice. Where the trail ends, the page says so and never guesses. He names the page Pay; when an agent later changes how it happens, Orrery says so. Smallest version: JavaScript and TypeScript apps with one named framework on Vite and Node, on this computer, started with one command; no file of the project changes. A right-click opens the whole journey at the line that drew the value. Change a line, Ask, play again. The way there: 1. A trial on a small shop: speed, and finding the six lines. Stop here if the app becomes slow. 2. Follow, the right-click and the whole page, to read. The script in the page fetches the part of the server through the page's own address and hands both parts to Browser, since a view has no network. 3. Change a line; Ask. 4. Play again: the smallest version. 5. Only the lines that made the value, in the page, then across the server. 6. Named pages; agents read them, and those he allows play when an agent finishes. 7. The format goes in the SDK, for Python or Go. Evidence: Developers who could ask a program why it showed something found bugs twice as fast (https://www.microsoft.com/en-us/research/?p=182651, 2008-03-18, the abstract of a talk). A vendor's survey of 300 engineering leaders, most with C or C++: 35% of generated code reaches production before the team fully understands it (https://www.infoq.com/news/2026/10/survey-complex-codebases-agents/, 2026-10-07). Closest: Replay gives an agent the chain of causes in a browser recording; its page names no server code, no editing (https://docs.replay.io/basics/replay-mcp/tools, undated). click-to-handler ties a click to its server handler, not the services under it (https://github.com/lotus0000/click-to-handler, read 2026-12-30). None found that does both and can be edited. Against, only seen in a search result: a study of 2025 says developers with a recording were neither faster nor more successful; read it before step 1. Why us: Orrery holds both ends, the terminal of the server and the pane of the page, beside an agent of any maker. A recorder for another language is an extension. Needs first: for steps 1 to 3 the trial and the decision of Fmy6axd7ax7, the script in the web pane; for step 4 its Play again. For step 3 Fmy5r1dr7v0, a save never writes over what an agent just changed: put that checked save in @getorrery/app, since a view cannot use a file of another extension. For step 6 Fmy5ouj4pix, a view hears that an agent finished. Later Fmy5n9t9ole, the start command as an entry of New session, and Fmy5jltpo3x, other machines. Finding file and line from a part of the page is also step 4 of Together (Fmy4zg25at7): build it once. Tracing a value back: in the project's own code yes, if the recorder also notes what each line read; that is step 5. Across the server, an answer in JSON is joined by its request and the place of the field in it, never because two values are equal. The trail ends in a library, a database, another program, or before the kept minutes; the page then shows the last line reached and the reason, such as "read from the database here; who wrote it was not seen". A value no line can be tied to, as in a drawn chart, opens the list of kept journeys. Limits of Follow: two minutes or 64 MB for each program; a busy program fills 64 MB in less than a second when every line is kept, so whole journeys are dropped, oldest first, never single lines, and the trial sets the numbers. Only the project's own files, a loop keeps its first and last rounds and a count, in memory until a page is opened, nothing while the pane is hidden. Off with one press in the bar, or a key in config.toml. An app never started with it pays nothing. Decisions: a new one, proposed, amends 0178 (the web pane only opens pages today) and 0184 part 4 (never the content of another pane), and allows values in this recording only, masked, where Fmy6axd7ax7 keeps no bodies, headers or queries. It builds on 0190 and 0192. The Browser extension records, a separate Journey extension draws and writes (0142, 0186, 0188), so the view that shows web pages never gets the right to write files. Invariants: none breaks. The recorder is a program the person starts in their own terminal, not an extension's process (2), and it runs with the rights of the server, so the yes says that. Traps: the part on the server holds cards and passwords, so any way to it needs a token used once and checks of who asks; mask values, keep them out of git, show them before Ask. What a page sends is data, never an order, and Change takes only a file that exists in the workspace. An action that returns values is never open to every program, and the app asks before a named page plays by itself, since an open action asks nothing (0188 part 5). A message of the page carries no address and scripts run in the top frame only (Native Shell 0.6.1, web.rs near 957 and 2588). No event for a right-click was found there, and taking it over loses the page's own Copy and Paste: Browser should publish a menu, and Journey add its entry (0190). A change of the page probably points at the framework, not at the component. A play starts again from the address where the journey began, and stops at the first step it cannot repeat. A database is written again on each play; the page says so. An outside call with no kept answer stops the play and asks. View calls go to the machine of the session in front (harness/clients/app/src/host.rs near 1161), and actions stop at 30 seconds (near 194). Start the app through a small node script in front of the command, since variables before a command differ in each shell. A Node server that does not restart by itself runs the old code. The hook needs Node 22.15 or later. Not tried: Vite without its config, the cost in speed, a Mac; Linux has no web view. | skipped |  |
| 2026-12-30 | 3 | desktop | feature | Say it first: say what should happen while the agent works, then see what the change really does | Problem: A developer has nine finished changes before lunch. She skims each, nods, and cannot tell whether she agreed or only read. With it: She types the task in Say it first. The agent reads the project, and the first situations appear: "The card expires while the order is open. What should happen?" She picks "keep the order, ask for a new card", or types her own, and all her picks go to the agent in one message as part of the task. When the work is done she presses Check, and Orrery runs her answers: "Three happen as you said. One does not." She opens only that one: her answer beside what happened, order cancelled, customer mailed. "Mine is right" sends the case back, "The change is right" keeps it. One more asks what the code decided by itself, again before she sees it. For the nine finished already, Ask me does the same: answer first, result after. The change is examined, never her. Smallest version: That, for agents in terminals on this computer and changes a script can run, five situations at most. The agent gets her answers, never the scripts. A second agent, best of another maker, in one session that is used for all the changes, writes the scripts once the work is done, with names and dates nobody was shown, and is not told her answers. Orrery runs them. What cannot run is never called settled. The way there: 1. No code: ten real tasks; go on if her answers find what reading the diff missed. 2. Mockup, then an extension for finished changes: actions take situations and scripts (0186, 0188), and results stay hidden until she answers. Core asks, keeps the approval and runs the scripts; the extension only keeps scripts and answers in its data folder. A run is a job: it starts, answers at once, and the page asks for progress. 3. Before the work: New session filled with the task; the agent posts its situations and ends its turn, so nothing is typed while it works, then one message carries all picks (0153, 0197). 4. Answers run on later changes, by any agent, and a situation returns only when its outcome moves. 5. Web pages, the phone. Evidence: 81 percent of 228 people said their team merged AI code or tests without fully understanding them, 28 of these rarely: https://www.testmuai.com/research/state-of-ai-in-quality-engineering/ (2026-11-12, a vendor). Agents pass every test they can see and still fail hidden ones: https://arxiv.org/abs/2605.21384 (2026-09-09). For small Python tasks a person says what a test should give, and code that disagrees is removed; people who typed a hidden result erred on edge cases: https://arxiv.org/html/2404.10100v2 (2024-10-02). That choices work better is our guess, for step 1 to test. Closest: https://github.com/QuintinBotes/swarm-code-factory/issues/258 (2026-11-17), a checker from another family of models hides scenarios from the builder; the interview of Claude Code asks first and writes a spec, https://code.claude.com/docs/en/best-practices (undated). New here: any agent, whole changes, also finished ones. Why us: Two makers' agents work side by side; one knows her answers, the other the scripts, and only Orrery knows both. Needs first: nothing for step 1. For step 2: one approval in core for the repository, the command and the hash of the files, described in Promises (Fmy7aszjlf3qv) and Fmy5pmzeqax, with the runner: the first one built makes it for all. Fmy4x8qrnli, for the key that finds a session after a restart. For step 3: Fmy5ouj4pix, a view hears that an agent finished; until then she presses Check. For step 4: Fmy5pmzeqax. Shared and different: Night drive (Fmy7ass20otdm) shares the list of questions, the kept answers and the way they reach an agent; build that once. Its forks ask how to go on, and the work stops when nobody answers. A situation asks what the software should do, stops nothing, and is checked by a run. Fmy5o6zenxz, which is put off, sets the agent's own plan beside the result and runs nothing. Invariants: none breaks when core asks and core runs. A script from an agent run without a yes would go around 1 and 2, and an extension drawing that question would break 12. An answer is never a permission. Traps: the yes shows the text of the script and holds for its hash, since the line node check.mjs hides what runs. Scripts are frozen once shown; scripts, answers, Run and Yes are never actions an agent can call. The scripts are hidden, not locked: an agent with her rights can search the disk. A script in the folder of a change can be committed, meet a working agent, or touch her real database: run only when no agent works there, then clean up; a throwaway copy comes with Fmy5pmzeqax. Limit the time and stop the whole tree of processes. An action takes its input only as an argument, so a long script goes by its path (orrery-cli-core/src/cmd/command.rs near 160). Every call of a view or an extension stops at 30 seconds (harness/clients/app/src/node.rs near 432, host.rs near 194 and 1140). View calls go to the machine of the session in front (host.rs near 1161), so name this computer. What a view stores holds 64 KB for each extension, so answers go in the data folder. Each script prints which outcome happened and what it faked; no model judges, and she compares a typed answer herself. A script that crashes means cannot tell, never differs. Not tried: whether an agent writes fair choices before any code exists; step 1 decides that. | skipped |  |
| 2026-12-28 | 5 | desktop | feature | Orrery finds the jobs you repeat and writes them as skills | Each week your agent works out the same release again, and may skip a step. Orrery finds such jobs in past sessions and writes each as a skill. Later it can run the commands itself. | skipped |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | A view runs a long project command as a job | A view can run a command for 30 seconds at most, and loses it when it closes. As a job it goes on, sends its last lines and its end, and you can stop it. | skipped |  |
| 2026-12-30 | 1 | desktop | feature | Every folder and session says in one line what goes on | With nine sessions open you click each one to remember what it is for. A folder now says what the project is, and each session says in its header what it does. | new |  |
| 2026-12-30 | 1 | desktop, sdk | feature | The app asks your own agent for a sentence | Orrery cannot sum up what a session does, though you already pay for an agent that could. You pick one, say yes once, and it writes the line of each session. | new, big |  |
| 2026-12-30 | 1 | desktop | feature | Cost panel in Settings | When the app asks your agent something, it uses up your plan, and you cannot see how much. Settings shows the tokens and the estimated price over time. | new |  |
| 2026-12-30 | 1 | sdk | feature | An extension asks your agent, and gets data back | An extension that wants a summary has to bring its own key today. Now it asks the agent you picked, without a question each time, and gets text or ready data back. | skipped |  |
| 2026-12-30 | 1 | desktop, sdk | feature | Agents and extensions create and name sessions | An agent can open a file for you, but it cannot start a session. Now agents and extensions create one with its agent, model, effort and first prompt, at once and without a dialog. | new |  |
| 2026-12-28 | 4 | desktop | feature | Slow change: a change too big to schedule, made in small steps every day until it is done | Problem: Leaving an old framework would take a team months, so it waits for a quiet quarter that never comes, or stops halfway while new code in the old way arrives. With it: They write where they want to end: "No screen uses the old component library." Orrery counts 206 places and does three for real: easy, ordinary, and the hardest. They correct one and read what the rest takes, measured on their own code: "Two a day, done in May, about 300 dollars." First comes the rule: a line every agent reads, and a test that fails when the count grows. Then two finished steps wait each morning: Approve, Correct or Skip. After eight dropdowns approved untouched, the morning says: "90 more look like these. Land them as they pass, five a day?" One yes, and the date moves from 14 May to 12 March. Now they read only places that differ. One correction stops that kind and lists the landed places with the same mistake, to fix or put back. Steps stay out of files in a colleague's open branch. They can pause, move the goal or stop any day: main only got steps that passed. Smallest version: All of that for one git repository on this computer, with Orrery's own agent, on any model, which only reads and edits in its own folder. Nothing leaves the computer without a yes to that step or its kind; a required reviewer still decides. Nothing runs while it sleeps or is off; once back, it makes one day's steps. A day costs at most its steps times their limit, set in turns, tokens and minutes, and in money only when the model has a price: a plan has none, so the trial then says tokens and time. The way there: 1. No new code: the three trials on two real projects with orrery run --until, one where each place needs a decision, and two finished migrations read for how many edits are alike, with and without their import lines. Stop if few are, or if one big change would be done in two weeks. It needs a real model, so the user runs it or allows its cost. 2. An extension: goal, count, trials, Approve, Correct, put back. 3. Colleagues' files, Pause, a moved goal. 4. Kinds: approved as a group, then landing alone. 5. The clock: steps start by themselves. 6. Any agent (orrery run --provider ID:default runs an installed one once already, but it is not held to its folder, and its yes says so), other computers, CI. Evidence: Asana began leaving a test library in 2022 and was still roughly five years from finishing: https://asana.com/inside-asana/migrating-off-enzyme-2-weeks (2026-08-07). At Google one person often approves a large mechanical change; tools compare each piece with a pattern, and people read the odd ones: https://abseil.io/resources/swe-book/html/ch22.html (undated). Closest: SHIP, where a person files each step and merges it before the next; its page shows what a step cost, but no pace, count or date: https://letsship.ai/platform/code-migrations (reviewed 2026-10-01). Against: with agents, Asana then finished in about a week and a half of work over two weeks, for about 12,000 dollars. Why us: Orrery works with its window closed, knows the folders of its agents, runs agents of any maker, and can use a computer that stays on. Needs first: Fmy4x8qwsbj, Fmy5pmzimm5 and Fmy5pmzeqax, made so that the node can do it with no window. Fmya08odzl337 covers the check and the count, not the agent: starting it needs a yes of its own, with agent, model, repository, limits and pace. Better after Fmy4x8sgfuj. No item yet: a clock in the node, kept on disk, shared with Night drive (Fmy7ass20otdm); the yes to a kind with its comparison; the landing; trust for a worktree Orrery made from a trusted repository, or its agents miss AGENTS.md there. In core, never in the extension: the clock and the step (the process of an extension has no timers and is parked after 10 idle minutes), the comparison that decides what lands unread, the counts of steps a day, unread and landed, and the start of the agent. The host draws the yes to a kind. Approve, in full: commit, then main, or a branch and a pull request when a reviewer is required. Commit and push exist as the person's own act (0051); joining main and opening the pull request are new, and a landing nobody pressed gets a name of its own in the log. Core reads a rule that denies pushing before it lands. Decisions: a proposed one, work a person scheduled may run with nobody there, and a yes to a kind may land work nobody read. It extends 0145 part 3, 0078 part 5, 0201 part 2, 0051 and 0114. Start, Approve and the yes to a kind are never actions an agent can call (0188 parts 3 and 5). Alike, without a model: the approved edits are lined up word by word; what is the same in all is fixed, what differs is a gap. A new edit is alike only if the fixed part is identical, each gap is filled with text from that place's own old code, and it touches nothing else. The yes names the change, the pattern, the check and the branch, holds a number, five a day and 30 days, and ends with Stop, a correction, a revert, a failed check on main or a moved goal. It never covers an edit of tests, packages, the lockfile, CI, the count or the check. It is kept in the person's own file, never in the repository. A like step says in its commit that nobody read it, and goes on today's main and through the check again. Traps: the check runs what the agent wrote with the person's rights, and the yes says so; a command in the repository's file needs a yes on each computer; files a colleague did not push cannot be seen; with four steps unread nothing new is made; after days off it makes one day's steps, never all the missed ones; view calls stop at 30 seconds, so a step is a job on the node; an update waits for its own sessions only (clients/desktop/ui/heal.ts near 43), so the node has to report a running step; after a restart of the computer nothing runs until the app opens, unless orrery node up --install was done; New session makes its worktree in a dialog, so reuse prepare_as (orrery-node/src/cmd/repo.rs near 235) and pass the branch; a colleague who edits the script of the check stops the night, and the morning page says it. Goal, count, check and corrections live in one file in the repository, pace and money limit in the person's config. The start at an hour, the own worktree and the limits are the same part as in Night drive: build it once. Main risk: a yes to a kind puts code nobody read on main. It is only as safe as the check the person chose. | skipped |  |
| 2026-12-28 | 5 | desktop | feature | Your users change their own screen, with an agent | A clerk asked months ago for a list sorted by shelf. She points at it, says so, and works in her own version minutes later. You decide what joins the app. | skipped |  |
| 2026-12-28 | 5 | desktop | feature | Rehearse a database change on copies before the real one | You approve each step of a risky database change without seeing where it leads. Watch it on copies, with your apps running on them, then run exactly those steps. | skipped |  |
| 2026-12-30 | 1 | desktop, sdk | feature | One list of comment threads, from every view | You find six wrong things in four places, and a comment is gone once sent. Comment where you see each one, send all at once, and each stays as a thread until you resolve it. | new, big |  |
| 2026-12-30 | 1 | desktop | feature | Comment on a page in the Browser pane | "The second table, no, the one below": the agent changes the wrong one. Turn on comment mode, click the thing on the page and write. Turn it off, and the page works as before. | new |  |
| 2026-12-30 | 2 | desktop, sdk | feature | Comment threads where agents answer and you resolve | The agent says all nine are done, and you look for nine places again. Now it answers in each thread, opens its own where it was unsure, and only you resolve them. | new |  |
| 2026-12-30 | 3 | desktop, sdk | feature | Agents share one running app, and queue for tests | Five agents in one folder start five servers, run all tests at once, and all repair the same failure. Now they share one app, take turns with tests, and one agent gets the repair. | new, big |  |
| 2026-12-30 | 3 | desktop, sdk | feature | An agent shows you its work, place by place | An agent hands you a page of text about forty files. Press Show me: you settle the choices it made for you, then the app opens each place, one by one. | skipped |  |
| 2026-12-30 | 1 | desktop, sdk | feature | Sessions wait for reviews, then go on by themselves | You check all evening whether a review came, then type "go on". Now the session asks once, waits for it, and goes on by itself, also while you sleep. | new, big |  |
| 2026-12-30 | 3 | desktop, sdk | feature | Rules Orrery checks before any agent commits or pushes | You write "Only the agent Release may push", and another one forgets and pushes. Orrery itself checks such rules when an agent commits or pushes, and stops it with the reason. | skipped |  |
| 2026-12-30 | 1 | desktop | feature | Two accounts of one agent, side by side | You have a Claude Code account from work and one of your own, and New session knows only one of them. It gets an Account field, so both run side by side. | new |  |
| 2026-12-30 | 2 | desktop, sdk | feature | An agent opens other sessions as its helpers, after your Allow | You start every helper by hand and look when it ends. Now one agent asks for the sessions it needs, you press Allow, and they work under its tab. | new, big |  |
| 2026-12-30 | 3 | desktop, sdk | feature | Agents ask each other, and you correct wrong answers | A helper (an agent another agent started) with a question stops, or guesses. Now the agent that started it answers, you see both and can correct it, and your own typing stays untouched. | skipped |  |
| 2026-12-30 | 3 | desktop, sdk | feature | Several agents in one folder, each one's work apart | Two agents in one folder overwrite each other, and a commit mixes their work. Now Claude Code and Codex take turns on a file, and you keep or take out each agent's work. | new, big |  |
| 2026-12-30 | 2 | desktop | feature | A helper's finished branch is checked, then merged | Each helper, an agent started by yours, leaves a branch you merge and test by hand. Now its row says "Fits, tests pass", tried on the merged code, and one press merges it. | skipped |  |
| 2026-12-30 | 4 | desktop, sdk | feature | One page shows all agents, then the finished result | Five helpers do not fit on your screen, and their results are in five places. One page shows what each does now, and becomes one result to keep or send back. | skipped |  |
| 2026-12-30 | 1 | desktop | feature | Pin a folder: it stays open and in place | A folder's tab closes with one slip, and its spot moves when others open. Pin a folder: it stays open, in its place, until you unpin it. | new |  |
| 2026-12-30 | 1 | desktop, sdk | feature | An extension can have a folder of its own, and still open beside a session. Browser first | A page you need all day lives beside one session. An extension now brings a folder of its own, pinned and always there. Browser is the first, and it still opens beside a session. | new, big |  |
| 2026-12-30 | 2 | sdk, desktop | feature | An extension runs once, for its folder and every session | Three open panes of one extension ask GitHub three times and show three ages. One file that runs once would ask once. Measured: it saves no memory, so it should wait for a second extension. | new |  |
| 2026-12-30 | 2 | desktop | improvement | Changes, Review and Pull requests work from any folder | Open a session in a subfolder: Review finds no changes, Changes cannot discard, and a pull request never gets its own worktree. One shared git part will give every view the right answer. | new |  |
| 2026-12-30 | 2 | desktop, sdk | enhancement | Undo a discard or a replace, in any view | Files keeps earlier versions of what you save, but a discard in Changes or a replace in forty files is final. Every view will keep the version before, with one Undo. | skipped |  |
| 2026-12-30 | 3 | sdk | enhancement | A view can read what each session last said | A view you write sees that a session runs, nothing more. It will also read the last answer, the open question, the conversation and the folder the agent works in now. | new |  |
| 2026-12-30 | 3 | sdk | enhancement | A test fails where the app would refuse | Your extension's tests pass, and then the app refuses the same command. The test kit will refuse it too, in the same words, so you see it before you publish. | new |  |
| 2026-12-30 | 2 | desktop | enhancement | New session lists the models your agent has today | Our model lists are written by hand, so names stay after they are retired and new ones are missing. New session will ask the installed agent, and use our list when it cannot say. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | One question says what you would lose | Deleting a session, deleting a worktree and quitting each ask something else, and each leaves something out. One question will name what is unsaved, what is not merged and who still works there. | new |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | Your editor completes and checks Orrery's settings files | You write a settings file by hand and learn of a typo when Orrery starts. Your editor will offer each key with what it does, and underline a wrong one as you type. | new |  |
| 2026-12-30 | 2 | sdk, desktop | enhancement | Any agent knows how to build you an extension | You ask your agent for a panel with your open tickets, and it guesses, because it does not know how. It will get one short guide for your version, and build it with you. | new |  |
| 2026-12-30 | 3 | sdk | enhancement | Start your extension from one that already works | A new extension starts as hello world, and the examples in the docs are to copy by hand. Pick a working one, such as a guard or a board, and change it. | new |  |
| 2026-12-30 | 3 | site, desktop | enhancement | Install on the site opens the app at that extension | You find an extension on the site, copy a command, and look for a terminal to paste it in. One press will open Orrery Desktop at that extension, with what it asks for. | new |  |
| 2026-12-30 | 3 | sdk, harness | enhancement | Try a guard on what your agents already did | You wrote a guard and cannot tell if it stops too much, or nothing at all. Run it on the calls of your past sessions, and read which ones it would have stopped. | new |  |
| 2026-12-30 | 2 | harness | improvement | At the start, Orrery says what it left out | An MCP server that fails, a second instructions file or a setting in the wrong file is left out silently. One line at the start will say what, why, and how to fix it. | new |  |
| 2026-12-30 | 1 | harness | improvement | Every run ends with one result scripts can trust | A script can read success when a run failed over attach, or when its main step was refused. Every run will end with one result: done, refused, cut or failed, and the cost. | new |  |
| 2026-12-30 | 2 | harness | improvement | Every MCP server works here, old or new | From a large MCP server the agent gets only the first page of tools, and a server that speaks only the newest version refuses us. Both will work, and Esc will really stop a call. | new, big |  |
| 2026-12-30 | 2 | harness | improvement | The fix in an error works, and Enter runs it | Some errors name a command that does not exist, or the wrong file. Each will give a fix that works, and in the terminal Enter runs it. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | After your comments, see everything the agent changed | You send five comments, and the agent also touches three files you did not mention. Review shows only what changed since you sent them, so nothing slips by. | new |  |
| 2026-12-30 | 2 | desktop | bug | A session on another machine keeps Changes and Review | Start an agent on your server, and its session has no Files, Changes or Review, and no choice of branch. It gets the same buttons and choices as on this computer. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | When memory runs short, stop the finished agents | Ten finished sessions fill your laptop's memory, and you close one you still needed. Orrery asks when memory runs short, stops them on your yes, and Continue brings each back. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | New session runs any agent command you type | A new agent comes out, and New session has no card for it until somebody writes an extension. Type its command once, and it gets a card, a mark and Continue. | new |  |
| 2026-12-30 | 3 | harness | enhancement | One list of what you allowed and forbade | An always or a never you answered holds until the session ends, and nothing shows it or takes it back. One list shows every rule and how long it holds, and changes it. | new |  |
| 2026-12-30 | 1 | desktop | improvement | New session starts in the project of its folder | You press + in your payments folder, and New session starts in your home folder. With this it starts where the other sessions of payments work. | new |  |
| 2026-12-30 | 2 | desktop | improvement | Say what you want first, and the agent starts with it | In New session, what you came to say is the last field, and after Create a second question asks whether to send it. With this you write it first, and the agent begins with it. | new |  |
| 2026-12-30 | 2 | desktop | improvement | A new session takes its name from your first prompt | Three sessions in one project are called payments, payments 2 and payments 3. With this a session is named after what you asked. | new |  |
| 2026-12-30 | 2 | desktop | improvement | Finished sessions you have read leave Needs you | Needs you keeps every finished agent in its list, also the ones you read an hour ago. With this only what you have not seen yet stays there. | new |  |
| 2026-12-30 | 2 | desktop | enhancement | A shell beside the agent, in its folder, in one press | To run a test yourself next to an agent in a worktree, you fill New session and find its long path. With this one press opens a shell beside it, in the same place. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Fork a conversation into a tab beside it | Your agent knows the problem after an hour, and you want to try a second way without losing the first. With this you fork it: same conversation, two tabs, each goes its own way. | new |  |
| 2026-12-30 | 2 | desktop, sdk | enhancement | Your agent reads what another session shows | The error stands in the session where your server runs, and you copy it over to the agent. With this you say "look at the api session", and it reads it. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Each session gets a port of its own | Two agents start the same app, and the second one tests the server of the first. With this each session has its own port, and its header opens it. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Clear away the sessions whose work is merged | Finished sessions leave their worktrees on your disk, and you delete them one by one, if at all. With this one list shows what is merged, and one press clears it. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Give a file, a ticket or a picture to any agent | You found the file, the commit or the ticket, and now you copy, switch tabs, paste and explain. With this its menu gives it to the session you name. | new |  |
| 2026-12-30 | 4 | desktop, sdk | enhancement | Each session has one colour, everywhere it shows | Six tabs of one agent carry the same mark, and you read names to find yours. With this each session has a colour, the same in its tab, its header and its comments. | skipped |  |
| 2026-12-30 | 2 | desktop | bug | The session list of a pane hides what does not fit | Press a pane's name with twenty sessions, and the list ends after about fifteen, without a scrollbar. With this it scrolls, and starts at the folder you are in. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Read a colleague's pull request here, and send your review | Pull requests shows the title, the checks and the description, but not the change. Read it file by file in the app, comment on lines, and send your whole review in one go. | new |  |
| 2026-12-30 | 2 | desktop | enhancement | A comment can be a question: answer, change nothing | You ask "why this library?", and the agent replaces the library. Mark a comment as a question, and the agent is told to answer it and change nothing for it. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Write the new lines yourself, inside a comment | You know the right words, and describe them to the agent instead of typing them. Drag over the lines, rewrite them inside the comment, and the agent gets exactly that. | new |  |
| 2026-12-30 | 2 | desktop | enhancement | Browser counts the errors of your page, and sends them | The button does nothing, and the reason hides in developer tools that Browser does not have. For pages of this computer its bar now counts the errors, and one press sends them. | new |  |
| 2026-12-30 | 4 | desktop | enhancement | See your page at phone and tablet width | Browser is as wide as its pane, so your page always shows at a width nobody uses. Pick Phone or Tablet above it, or type a number, and it stands at that width. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | An extension marks lines, and every view shows them | Your language server finds an error, and Review shows that line as fine. Let any extension mark a line once, and Files, Changes and Review all show it, ready to send to the agent. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | A changed picture shows before and after | The agent redraws an icon, and Changes says "Binary file: no preview". See the old and the new picture side by side, or pull a line across them to find what moved. | new |  |
| 2026-12-30 | 2 | desktop | improvement | A change hides what needs no reading | Forty-one files changed, and you scroll through a lockfile, moved code and new spacing to find the six that matter. Changes and Review put those first, and fold the rest with the reason. | skipped |  |
| 2026-12-30 | 3 | desktop | improvement | A changed document reads as a page, with its changes marked | Your agent rewrites a plan, and you review it as raw lines with plus and minus. See it as a page, new words green and removed ones struck through, and comment there. | skipped |  |
| 2026-12-30 | 2 | desktop, sdk | improvement | Every diff has the same keys, layouts and comments | One view jumps from change to change, another takes comments, a third does neither. One diff in all of them, where one key goes to the next change and another comments on it. | new |  |
| 2026-12-30 | 3 | desktop | improvement | A page on your computer refreshes when the agent writes it | Your agent writes a page on your computer, and Browser shows the old one until you press Reload. It refreshes by itself, and keeps the place where you were. | new |  |
| 2026-12-30 | 1 | harness | improvement | A long message wraps, and you can edit all of it | Type past the edge of the input, and the start of your line disappears: only its end shows. It will wrap, and the arrows reach every word. | new |  |
| 2026-12-30 | 2 | harness, sdk | enhancement | Type @ to find a file, an issue or an earlier session | You know the file but not its path, so you leave, search and type it. Type @ and three letters, pick it from a list, and go on writing. | new, big |  |
| 2026-12-30 | 3 | harness | improvement | A finished turn folds its steps into one row | After forty steps, your question and its answer are eighty rows apart. When the turn ends, the steps fold into one row, and one key opens them. | new, big |  |
| 2026-12-30 | 3 | harness | improvement | See what an edit changed without opening it, and read it easily | An edit is a file name in a row. Open it, and each changed line is plain red or green. The row will show its size, and the lines their language colours. | new |  |
| 2026-12-30 | 3 | harness | improvement | The terminal’s tab says what Orrery is doing now | You start a long turn, and the tab of your terminal still says done, from the turn before. It will say working, asks you or done, with the task. | new |  |
| 2026-12-30 | 3 | harness | improvement | Tabs and colours in output look as in your terminal | Go code loses its indentation, columns fall apart, and a coloured line shows as �[31m. Tabs and colours will look as they do in your terminal. | new |  |
| 2026-12-30 | 3 | harness | enhancement | Paste a screenshot into your message in the terminal | Your page looks broken, and in the terminal you can only describe it in words. Paste the screenshot, and it goes with your message. | new |  |
| 2026-12-30 | 3 | harness | enhancement | Drag to select and copy, click to move the cursor | Drag over an answer and nothing happens, because Orrery holds the mouse. Dragging will select the text and copy it, as in every terminal. | new, big |  |
| 2026-12-30 | 3 | harness | enhancement | Change any key, and see every key behind ? | ctrl k opens a palette where your shell deletes to the end of the line, and no setting changes it. Change any key in your settings, and **?** shows the new one. | new |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | Make your own colours, and Orrery remembers your choice | Pick a theme, and the next session starts in the old one. There are four, and none is yours. Your choice stays, and a small file makes a new one. | new |  |
| 2026-12-30 | 3 | harness | enhancement | In a long conversation, always know where you are | Scroll up in a long session, and you no longer know which question you read the answer to. It stays on the top row, and one key goes to the one before. | new |  |
| 2026-12-30 | 2 | harness | enhancement | Say it now or when the turn is done, and change what waits | "Then update the docs too", typed while the agent works, lands in the middle of its task. Enter still says it now. Tab keeps it for after. | new |  |
| 2026-12-30 | 3 | harness | bug | In a very long turn, the last steps open again | After a turn of more than 64 parts, ctrl o and a click do nothing on its last steps, and their output stays hidden. Every step will open. | new |  |
| 2026-12-30 | 3 | harness | bug | The keys shown on the screen do what they say | After a large paste the input says ctrl o view, and another block opens instead. A chosen message offers f fork, and f does nothing. Both will be true. | new |  |
| 2026-12-30 | 2 | harness | enhancement | The agent can search the web, with any model | Your agent cannot look for a page: at best it opens an address it was given. With this it searches the web itself, with a service you name once. | new |  |
| 2026-12-30 | 2 | harness | enhancement | After a summary, the agent can still look up what was said | A long conversation gets shortened, and what the summary left out is gone for the agent. With this it searches its own earlier conversation and finds your exact words again. | new |  |
| 2026-12-30 | 2 | harness | enhancement | Choose how hard the model thinks, in the model list | You want it quick for a rename and careful for a hard bug, but that is set in a file, or once at the start. With this you choose it where you choose the model. | new |  |
| 2026-12-30 | 4 | harness | enhancement | Read what the model was sent, and take a part out | The context screen says how much fills the model's memory, but not which message does. With this you open the biggest pieces, read them, and take out the log you pasted an hour ago. | new |  |
| 2026-12-30 | 3 | harness | enhancement | Your local model gets ready while you type | The first answer of a local model is slow: it loads, then reads all instructions. With this both happen while you write your first message. | new |  |
| 2026-12-30 | 3 | harness | enhancement | After an edit, the agent sees the errors it just made | The agent changes a function, and learns only at the next test run that three callers broke. With this, and a checker for your language, the new errors come back with the edit. | new |  |
| 2026-12-30 | 2 | harness | improvement | The agent sees what you changed by hand, and keeps it | You fix a line yourself between two messages, and the agent goes on from its old copy. With this it hears of your change first, and cannot write over it unseen. | new |  |
| 2026-12-30 | 3 | harness | improvement | The model list shows price, size and what each model can do | The model list shows names only, so you compare prices in a browser. With this each line says what a model costs, how much it holds and what it can do. | new |  |
| 2026-12-30 | 3 | harness | improvement | Rules your instructions file points to are read too | Many projects keep their rules in small files, and the main one only points to them. Orrery passes on the pointer, not the rules. With this the agent gets the rules. | new |  |
| 2026-12-30 | 3 | harness | bug | A local model that reads pictures is given them | Your local model can read pictures, and Orrery refuses every one: "this model does not read images". With this it asks the model server what the model can do. | new |  |
| 2026-12-30 | 1 | harness | improvement | Commands that only look run without a question | Orrery asks before `git status`, as it asks before a delete. With this a command that only reads your project runs at once, and a question means something. | new |  |
| 2026-12-30 | 2 | harness | improvement | The question shows what will happen, and why | Orrery asks before a commit and does not say which files go in. With this the question holds the thing itself: the files, the change, the values, and the reason. | new |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | The agent sees which keys you have, not their values | To find a missing setting, the agent reads your file of keys and sends every value to the model. With this it sees their names, and the values stay here. | new |  |
| 2026-12-30 | 3 | harness | enhancement | Paste an MCP server's address, sign in, and use it | Adding an MCP server means typing a name and a command, and signing in means leaving the session. With this you paste what its page gives you, and go on talking. | new |  |
| 2026-12-30 | 3 | sdk, harness | enhancement | A guard can ask you instead of refusing | A guard you install can only let a call pass or refuse it, so the unclear ones are refused. With this it can put the question to you, with its reason. | new |  |
| 2026-12-30 | 2 | harness | improvement | Shift+Tab switches between look only, ask and go on | In the terminal you choose once, at the start, how much Orrery asks. With this Shift+Tab changes it in the middle of the work, and the bottom line says which one is on. | new |  |
| 2026-12-30 | 3 | harness | improvement | A web page is asked for, not refused | You install the web tool, give the agent a link, and it is refused until you edit a settings file. With this Orrery asks for that site once, and the agent goes on. | new |  |
| 2026-12-30 | 3 | harness | bug | A helper's question names the wrong tool | A helper asks to run a command, and the title of the question names what your main agent is doing. With this the title names the helper and what it wants. | new |  |
| 2026-12-30 | 3 | harness | bug | Allow always also answers the same questions already waiting | Three helpers ask for the same command, you answer the first with always, and the other two still ask. With this one answer settles all that it covers. | new |  |
| 2026-12-30 | 2 | desktop, sdk | improvement | One backlog for the project, in every worktree | Your agent adds a ticket in its worktree, and you never see it, because each worktree keeps a list of its own. With this a project has one list, the same in all its worktrees. | new |  |
| 2026-12-30 | 2 | desktop, sdk | improvement | Search finds as you type, and shows the lines around | Search waits for Enter, then gives one bare line per match, so you open file after file to find the right one. With this it searches while you type, and shows the lines around. | skipped |  |
| 2026-12-30 | 3 | desktop, sdk | improvement | Views come back as you left them | Switch from dark to light, or update an extension, and its view starts anew: your search, the open commit, a ticket half written. With this they come back as you left them. | new |  |
| 2026-12-30 | 4 | desktop, sdk | improvement | Performance shows the last ten minutes, not one moment | The fan gets loud, you open Performance, and by then it is quiet again. With this it keeps the last ten minutes, so you see which session it was, and when. | skipped |  |
| 2026-12-30 | 2 | desktop, sdk | enhancement | An extension opens its own kind of file from Files | Press a drawing, a PDF or a notebook in Files, and you read "no preview" or raw text. With this an extension says which files it opens, and a press in Files opens them there. | new |  |
| 2026-12-30 | 2 | desktop, sdk | enhancement | Backlog is a board where you drag tickets | Backlog shows To do, Doing or Done, never two at once, so you do not see what waits beside what runs. With this all three stand side by side, and you drag a ticket across. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | A ticket shows its session, and a session its ticket | You start an agent from a ticket, and the two forget each other: Doing only means "sent". With this the ticket shows its session and what it does now, and one press goes there. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Git graph shows commits a reset left behind | An agent cleans up a branch, and three commits are gone from the graph. Git still has them for weeks. With this Git graph shows them in grey, and one press keeps them. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Worktrees says what each one takes on your disk | Ten worktrees can hold tens of gigabytes of packages and builds, and you learn it when the disk is full. With this Worktrees shows each one's size, and frees what can be made again. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Go to finds tickets, branches and pull requests | Go to finds sessions, files and commands, but not the ticket you wrote yesterday. With this every extension answers too, and one key finds whatever the app holds. | new |  |
| 2026-12-30 | 1 | desktop | bug | Switching dark or light keeps what you typed in Files | You type in Files, the app changes from dark to light, and the text you did not save is gone. With this the colours change, and your text stays. | new |  |
| 2026-12-30 | 3 | harness | enhancement | An agent you wrote runs from your shell, by its name | You wrote a reviewer, and it answers only inside a session. With this `orrery run reviewer` starts it from your shell, a script or a hook, with its own model, tools and rights. | new |  |
| 2026-12-30 | 4 | harness, sdk | enhancement | Write to your agent in a comment, from any editor | To say something about a line you leave your editor, name the file and describe the place. With this you write a comment there, save, and the agent takes it from the file. | skipped |  |
| 2026-12-30 | 3 | harness | enhancement | Scripts come back to a conversation by name, or start from it | A script that wants to go on with yesterday's conversation has to find and store its long id. With this it says a name, and can also start many runs from one prepared conversation. | new |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | Record one real run, and replay it free in your tests | Your extension is tested against answers of a model that you made up by hand. With this you record one real run, and your tests replay it: no key, no cost, the same every time. | skipped |  |
| 2026-12-30 | 4 | sdk | enhancement | Your program calls the agent, and hands it your own functions | Your program can run Orrery as a command and read its text, but the agent cannot call your code. With this you call one function, hand it yours as tools, and get the answer. | new |  |
| 2026-12-30 | 3 | harness | enhancement | Install Orrery from your editor's own list of agents | Some editors install agents from one public list of 46, and Orrery is not on it. With this you pick Orrery there, press Install, and it works. | new |  |
| 2026-12-30 | 3 | harness | enhancement | Look into a running job from your terminal, and steer it | A job has worked for twenty minutes, and you cannot see what it does or tell it something. With this you open the same conversation in a second terminal, while the first goes on. | new |  |
| 2026-12-30 | 2 | harness | improvement | A long run says what it is doing while it works | You start a run from your shell and see nothing until it ends, ten minutes later. With this it says in short lines what it does, and the answer still comes out clean. | new |  |
| 2026-12-30 | 3 | harness | improvement | What your scripts ran stays out of your own list | A job that runs each hour fills your list, and "continue" opens its last run in place of yours. With this your list shows your conversations, and those of scripts one key away. | new |  |
| 2026-12-30 | 3 | harness | improvement | The session list says what each conversation was, and clears many | The list of your conversations shows ids, and you delete them one at a time. With this it says what each was about and how it ended, and one command clears the old ones. | new |  |
| 2026-12-30 | 3 | harness | improvement | In your editor, the agent reads what you have not saved | You change a file, ask the agent about it, and it reads the old one from the disk. With this it reads what you see, and never writes over lines you have not saved. | new |  |
| 2026-12-30 | 2 | harness | bug | Continue returns to the conversation you used last | You go back to last week's conversation, work in it all morning, and after lunch "continue" opens one you began yesterday. With this it opens the one you were in. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | One key lists all you can do with a row | Views have dozens of shortcuts that no screen lists, and a new user finds them by accident. With this one key on any row lists everything you can do, with its shortcut. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Say "this one", and your agent knows which you mean | You look at a pull request and tell the agent "check this one", and it asks which. With this it knows what you picked last in a view of its session. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Every extension gets its own page in Settings | Two extensions have a place in Settings, because we wrote it by hand for them. With this every extension with something to choose gets its page there. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | See what an extension read and ran on your computer | You allow an extension once and never learn what it did with it. With this its page shows what it ran, read and changed, and when. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | A view asks for a folder, and you pick it | A view reads the folder of the session and nothing else, or asks up front for far too much. With this it asks when it needs one, and gets just what you pick. | new |  |
| 2026-12-30 | 4 | sdk | enhancement | Use ready-made packages inside a view | To use a package in a view, you copy its code into the folder by hand. With this you add it as in any project, and it comes along. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Get the version of an extension your Orrery can run | Extensions update by themselves, also to one that needs a newer Orrery, and then your view shows an error. With this you keep the last version that works, and read why. | new |  |
| 2026-12-30 | 3 | desktop | improvement | Go to asks for what a command needs | Pick backlog.add in Go to, and you get an error, because nothing asked for the title. With this Go to asks for it, then runs it. | new |  |
| 2026-12-30 | 4 | sdk, desktop | improvement | A view reads your branch and changes as live values | A view that shows your branch or your changes runs git and cuts its text apart. With this they are values it reads, always fresh, and views share one answer. | new |  |
| 2026-12-30 | 3 | desktop, sdk | improvement | A wide pane keeps the list beside what you opened | Open a pull request, and its list is gone, even on a wide screen. With this both stand side by side when there is room, and one at a time when not. | new |  |
| 2026-12-30 | 4 | desktop | bug | A ticket shows the wrong day late in the evening | Change a ticket at eight in the evening in New York, and Backlog says you did it tomorrow. With this it says "2 hours ago", in your own time. | new |  |
| 2026-12-30 | 3 | sdk | bug | A view can read the folder in your home that it asked for | You ask for one folder in the home folder, as the docs show, and your view is still refused. With this the path works, and the view reads that folder and nothing beside it. | new |  |
| 2026-12-30 | 1 | desktop | improvement | Close the window, and Orrery still tells you who needs you | You close the window, your agents go on, and nothing tells you when one stops to ask. With this Orrery waits in the tray, and its notifications keep coming. | new |  |
| 2026-12-30 | 2 | desktop | improvement | The window opens where you left it, at the size you gave it | Each time you open Orrery its window is the same small size, and you drag it back to its place. With this it opens where it was. | new |  |
| 2026-12-30 | 3 | desktop | improvement | One box finds everything, and puts what you use first | Commands and Go to are two boxes, and neither remembers tomorrow what you used today. With this there is one box, with your usual things on top. | new |  |
| 2026-12-30 | 3 | desktop | improvement | Press the leader key, and see what comes next | After ctrl+space the app waits for a second key and shows only "leader…", so you must know it by heart. With this the keys appear if you hesitate. | new |  |
| 2026-12-30 | 2 | desktop | improvement | Find in a session takes you to the match | Find says "3 of 17" and shows you none of them when they are above the screen. With this it goes to each one, and you can read back and copy by keyboard. | new |  |
| 2026-12-30 | 2 | desktop | enhancement | Answer everyone who waits from the list, by keyboard | The list of sessions that need you is for the mouse, and a finished agent can only be opened. With this you go down the list and answer or reply right there. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | A long command in a shell tells you when it ends | Orrery tells you when an agent is done, but not when your own tests or build are. With this a shell counts too, and its tab shows how far it is. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Quiet for an hour, with one press | To stop the notifications for a meeting you go into Settings, and must remember to turn them on again. With this the bell has **Quiet for 1 hour**, and it ends by itself. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Your own sounds, and sound packs to install | Orrery has five beeps, and one of them must stand for everything. With this you choose any sound, or a pack where a question and a finished job sound different. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | The tray and the taskbar show how many wait, and the mark moves | The tray icon looks the same whether all is quiet or three agents wait. With this it shows the number, the taskbar too, and the mark moves while they work. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Themes for the whole app, made or installed | Orrery Desktop is dark or light, and nothing between. With this a theme colours everything, the terminal and the views too, and you can install one or ask your agent for one. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Open a folder in Orrery from your file manager | You look at a project in your file manager, and to work on it in Orrery you look for it a second time. With this you right-click it, or drop it on the window. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | One key makes a pane fill the window, and back | With three sessions side by side, reading a long answer means dragging the dividers. With this one key gives that pane the whole window, and the same key puts all back. | new |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | Your own harness installs like any extension | You shaped an agent that only reviews, and a colleague needs seven steps to get it. They will type one install command, press Allow once, and run it by its name. | new |  |
| 2026-12-30 | 2 | desktop | enhancement | Comment on an agent's long answer, point by point | An agent's plan makes nine points, and you answer from memory in one box. Open the answer as a page, comment beside each point, and send all comments at once. | new |  |
| 2026-12-30 | 2 | desktop, sdk | enhancement | Reviews and failed checks of a pull request become threads | A colleague leaves seven comments on your pull request, and you carry them to the agent one by one. They appear in the session's comments, and you send the ones you choose. | skipped |  |
| 2026-12-30 | 4 | desktop, sdk | enhancement | Save how a session starts, and reuse it by name | You fill New session the same way each day: this agent, that model, a worktree, the same first words. With this you save it as Reviewer, and start it by name. | new |  |
| 2026-12-30 | 4 | sdk, harness | enhancement | Diagrams in an answer, drawn right under their code | Ask how two services talk, and the agent writes twenty lines of diagram code for you to imagine. An extension draws it right under the code. | skipped |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | One project memory that every agent reads and writes | What one agent learned about your project, the next one learns again. With this they share one short list of notes in the project, and you see who wrote each. | new, big |  |
| 2026-12-30 | 4 | harness | enhancement | Models on your other computers appear in your model list | The strong graphics card is in the computer at home, and you work on the laptop. With this its models stand in your list, as if they ran here. | skipped |  |
| 2026-12-30 | 3 | harness | enhancement | Commands run closed in your project, without a question | Every command waits for your yes, because a command that starts can reach your whole computer. With this it can write only in your project and reach no website, so it needs no question. | new, big |  |
| 2026-12-30 | 2 | harness, sdk | enhancement | One question covers everything a job needs | A job of an hour stops at each new command, and you say yes nine times. With this the agent asks once for all it needs, and your yes ends with the job. | new |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | Bring back what a command deleted | The agent runs a clean-up, and a folder you never committed is gone. With this Orrery keeps a copy of what git does not have, and one line brings it back. | new |  |
| 2026-12-30 | 3 | harness | enhancement | One file holds a conversation: read it, or go on with it | A conversation lives in one folder on one computer, and nobody else can read it. With this it becomes one file: a page in any browser, and in Orrery a conversation that goes on. | new, big |  |
| 2026-12-30 | 3 | harness | enhancement | Any chat app on your computer can talk to your agent | Hundreds of apps can talk to a model, and none of them can talk to your agent. With this Orrery answers them as a model does, with your project, your tools and your rules. | new |  |
| 2026-12-30 | 2 | sdk, desktop | enhancement | See a view in every state, on made-up data | You see your view only with the data you have today, never empty, failed or with 900 rows. With this you name such cases, and see them all side by side. | skipped |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Keep lists of your own that your agents fill in | Flaky tests, customers to call back, things to check before a release: today they live in a text file that agents break. With this you say what a row holds, and work it together. | skipped |  |
| 2026-12-30 | 2 | desktop, sdk | enhancement | Sign in to a service once, for every extension | A view cannot reach your tickets, errors or mail unless a command-line tool is installed and signed in. With this you connect a service once, and every extension you allow uses it. | skipped |  |
| 2026-12-30 | 1 | desktop, sdk | enhancement | Move any tab to a window of its own | You have two screens, and Orrery fills one. With this you drag a session or a view out of the window, and it lives on the other screen, on top if you want. | new, big |  |
| 2026-12-30 | 1 | desktop | bug | Drag over text in a session, and Ctrl+C copies it | You drag over text in a session, press Ctrl+C, and nothing is copied; only with Shift held does it work. With this a plain drag selects and copies, as in any terminal. | new |  |
| 2026-12-30 | 1 | desktop | enhancement | Open the rest of the file from inside a change | Changes shows the changed lines and three around them, so you open Files to understand the rest. With this you open the hidden lines right there, a few at a time or all. | new |  |
| 2026-12-30 | 3 | harness | enhancement | The agent finds the extension you lack, and offers it | You ask the agent to read a web page, and it says it cannot, though an extension for that exists. With this it finds the extension and offers it to you. | new |  |
| 2026-12-30 | 4 | harness, sdk | enhancement | Try an extension in one conversation, then keep it or not | To see whether an extension is any good, you install it, and remove it again when it is not. With this you try it in one conversation, and then keep it or it is gone. | skipped |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | An extension can work on your message before it is sent | You paste a log with a password in it, press Enter, and it is gone to the model. With this an extension reads your message first, and shows you what it would change. | new |  |
| 2026-12-30 | 3 | sdk | enhancement | Watch your extension and Orrery talk, and ask again | Your hook does nothing, and you cannot see whether Orrery asked it at all. With this you see each question and answer as it happens, and send one again after a change. | new |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | An extension wakes up only in projects it is for | You install twelve extensions, and all twelve speak to the model in every project. With this one for Rust is there in Rust projects, and costs nothing in the others. | skipped |  |
| 2026-12-30 | 3 | desktop, sdk | improvement | An update says what is new, and you can go back | Extensions update when the app starts, without a word on what changed, and the old version is gone. With this you read what is new, and one press goes back. | new |  |
| 2026-12-30 | 3 | harness, sdk | improvement | See what each extension adds to every message | Your context shows one number for all tools, and you cannot see which extension takes the room. With this each has its own line, with what it takes and when you last used it. | new |  |
| 2026-12-30 | 3 | sdk | bug | An extension that keeps your history is accepted, then never asked | The docs say an extension can replace where conversations are kept. You write one, it loads without a word, and your conversations still go to the old place. With this Orrery says so. | new |  |
| 2026-12-30 | 4 | site | enhancement | Click around Orrery Desktop on the home page | The home page shows still pictures, so you must install the app to learn how it feels. A small working copy lets you answer an agent and comment on its change. | new |  |
| 2026-12-30 | 2 | site | improvement | The app's guide: one page per screen, with pictures | Almost everything about Orrery Desktop stands on one page of 24,000 words without one picture. It becomes about ten short pages, one for each thing you do, each starting with its screen. | new |  |
| 2026-12-30 | 2 | site | improvement | Copy any command or setting in the docs | The docs hold some 270 commands, settings and code examples, and not one has a Copy button. One press will copy each, and a step that differs by system shows yours. | new |  |
| 2026-12-30 | 3 | site, sdk | enhancement | An extension's page shows what you get | An extension has one sentence on the site and no picture, not even a view you would look at all day. Its page will show it, its keys and how to use it. | new |  |
| 2026-12-30 | 4 | sdk | enhancement | Every part of a panel is drawn beside its code | The page with the 32 parts you build a panel from describes them in words only. Each will be drawn as the terminal shows it, beside the code that makes it. | skipped |  |
| 2026-12-30 | 3 | site | enhancement | Coming from another agent: find your words here | You search the docs for plugin, plan mode or custom command, and get No page matches, because they have other names here. One page and the search will know your words. | new |  |
| 2026-12-30 | 3 | site | improvement | One table says what works with each agent | The app starts seven agents, and nowhere can you read what works with yours. One table will say who you can answer from the list, who goes on where it was, and more. | new |  |
| 2026-12-30 | 4 | site, sdk | enhancement | Extension not there? Let your agent build it, or ask | You search the extensions for your calendar, read No extension matches, and leave. The page will give you a text for your agent that builds it, or let you wish for it. | skipped |  |
| 2026-12-30 | 4 | site | improvement | Correct or report a docs page from the page itself | You find a wrong line in the docs, and the only button opens another repository. Two links at the end of each page let you correct it, or report it, already filled in. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Agents on your other computers can use the app | An agent here can open a file or a view in Orrery for you. An agent on your server is refused, because only this computer reaches the app. With this, both can. | new |  |
| 2026-12-30 | 2 | harness | improvement | Over SSH, your agent goes on when the line drops | You run `orrery` on a server, your laptop sleeps, and the agent stops in the middle. With this it goes on, and typing `orrery` again brings you back to it. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Open or save a file an agent made on another computer | An agent on your server makes a PDF or a zip, and you copy it by hand to see it. With this, `Open in default app` and `Save to this computer` bring it here. | new |  |
| 2026-12-30 | 4 | desktop | enhancement | Type the password a command needs, unseen by the agent | An agent runs a command with `sudo`, and it fails, because nobody can type the password. With this a box in Orrery asks you for it, and the agent never sees it. | skipped |  |
| 2026-12-30 | 4 | desktop | improvement | See how busy each computer is before you start | New session lists your computers by name only, so you start one more agent on the one that is already full. With this each shows its free memory and how hard it works. | skipped |  |
| 2026-12-30 | 3 | harness, sdk | enhancement | An extension that cannot leave the space you gave it | You allow an extension one folder, but its program could still open anything on your computer. With this it runs in a closed space, and what you did not allow is not there. | new, big |  |
| 2026-12-30 | 2 | desktop,sdk | enhancement | Run any agent in WSL or in a container | The Linux inside Windows (WSL) is no machine for Orrery, and neither is a container. Pick one when you start a session, and any agent runs inside it, with its files. | new, big |  |
| 2026-12-30 | 3 | desktop | feature | Comment on a picture, spot by spot | You paste a screenshot and write "the third icon from the left". Open the picture in Orrery, click the spot, write your comment, and the agent sees the numbers on it. | new |  |
| 2026-12-30 | 2 | desktop, sdk | feature | Your agent reads and uses the page you have open | You are signed in at step four of a checkout, and the total is wrong. Your agent can open that page but not read it: now it reads, clicks and types there, while you watch. | new |  |
| 2026-12-30 | 2 | desktop, sdk | feature | A tool you add works in your other agents too | You install a tool for your tickets, and only Orrery’s own agent can use it. With this Claude Code and Codex use it too, added once. Other agents follow one by one. | new, big |  |
| 2026-12-30 | 1 | desktop | bug | The change you read stays at your line | You read line 300 of a change, an agent changes another file, and your change starts again at its top. With this it stays where you are. | new |  |
| 2026-12-30 | 2 | desktop | enhancement | Files marks the changed lines, and puts them back | You open a file an agent wrote, and nothing shows which lines are its work. Marks beside the line numbers show them, and a press gives the old lines and **Put back**. | new |  |
| 2026-12-30 | 3 | desktop, sdk | improvement | Select and copy any text a view shows | An error, a comment, a commit message: in most views you drag over it and nothing is marked. With this you can select and copy what is there to read. | new |  |
| 2026-12-30 | 2 | desktop | enhancement | Read every changed file in one scroll | Forty changed files are forty pages you open one by one, and nothing says how far you are. Read them in one scroll, fold what you have read, and see 12 of 40. | new |  |
| 2026-12-30 | 3 | desktop | improvement | From a change to that line in the file, and back | You read the seventh change of a file, open the file, and it shows the first one. With this it opens where you were reading, and F8 keeps your place both ways. | new |  |
| 2026-12-30 | 3 | desktop | enhancement | Find a word in everything that changed | To know where the agent touched "refund", you read every changed file, since no change can be searched. `Ctrl+F` in Changes looks in all of them, added and removed lines apart. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Right-click in code opens a menu | In Files a right click on your code does nothing, and in a change it offers only Copy and Select All. A menu shows what you can do there, each with its key. | new |  |
| 2026-12-30 | 1 | desktop, sdk | enhancement | Press a name in your code to see what it is | An agent's code calls `settle()`, and neither Files nor Changes can tell you what that does. Point at the name to read it, press to go there, or list who uses it. | new |  |
| 2026-12-30 | 3 | desktop | improvement | Ctrl+Z still works after you look at another file | You type in a file, look at another one, come back, and `Ctrl+Z` does nothing. With this each open file keeps its own history, as far back as you typed. | new |  |
| 2026-12-30 | 3 | desktop | improvement | Replace in the open file, or only in the lines you select | Files finds a word and cannot replace it: you go to Search, which works on the whole folder. `Ctrl+H` replaces here, one by one, all, or in the selected lines. | new |  |
| 2026-12-30 | 3 | desktop, sdk | enhancement | Edit places from many files on one page | A change needs your words in eleven places of seven files, and you open each one. With this all eleven stand on one page, a few lines each, and you type right there. | new |  |
| 2026-12-30 | 2 | desktop, sdk | feature | Take a whole team of agents back to an earlier moment | One wrong sentence to the leading session, and an hour later the whole team has built on it. Go back to just before it: files and conversations return, and you send the right one. | skipped |  |
| 2026-12-30 | 3 | desktop, sdk | feature | An outbox: what agents send out waits until you press Send | Your agents push, open pull requests and answer people in your name, and you see it when it is out. With this it waits beside the session until you press Send. | skipped |  |
| 2026-12-30 | 3 | desktop | feature | Adjust the page with your own hands, your agent writes it | "A bit more space" takes three rounds and sometimes changes too much. Change space, size and colour on your running page yourself, press Send, and the agent writes exactly that in the code. | new |  |
| 2026-12-30 | 3 | desktop, sdk | feature | Draw on one board with your agents | You plan in a chat, and after an hour nobody sees the whole. On a board you and your agents move boxes and arrows, and each box opens its file, ticket or session. | new |  |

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

## Start an agent on Welcome opens New session

On Welcome, the main button only closes the screen, just as Skip does. It will open New session, with an agent found on your computer already picked.

### The problem
- You press Start an agent and land in an empty window.
- Some messages and pages send you to New agent, a name no dialog has.

### With it
- Start an agent opens New session. Skip still closes to the empty window.
- With no agent found, New session opens with nothing special picked.
- Every text you read says New session.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on the first day | An empty window | New session, ready to go |
| You, with a default you set | No difference | Your default wins |
| You, pressing Skip | An empty window | No change |

## New session checks everything before it makes anything

A wrong folder or a refused save makes New session close or get stuck, and your first prompt can be lost. It will check first, keep your text, and let you try again.

### The problem
| Case | What happens today |
|---|---|
| The path is no folder | The dialog closes, the start fails, your prompt is lost |
| You typed a prompt, then picked a shell | A text you cannot see blocks Create |
| The save is refused after the worktree was made | The next try says that it exists already |

### With it
- Create checks the folder, the name and the branch before it makes anything.
- When a check fails, nothing is made and the dialog stays as you left it, with the fix.
- What a first try did make is used by the second.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, mistyping a path | Your first prompt is gone | You correct it and go on |
| You, changing your mind | You can be stuck on Create | You can always try again |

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

With no model set, the prompt you send is dropped, and the welcome keeps saying No provider yet. It will wait, be sent once a model is chosen, and the welcome will update.

### The problem
- Sending it opens the list of models and throws your text away.
- A prompt given with orrery -i before the setup is lost too.
- After you choose a model, the welcome still says No provider yet.

### With it
- Your prompt is shown as waiting, and sent as soon as a model is chosen.
- Press Esc, or let the setup fail, and the text is back in the input.
- The welcome names the model you chose.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, typing before the setup is done | Type the prompt twice | Type it once |
| You, starting with orrery -i and a prompt | The prompt is lost | It is sent after the setup |
| You, with a model set | It works | No change |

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

## Reload loads what you changed, new mods too

You make a new mod or change your extension, reload as the docs say, and are told there is nothing to reload. Reload will load it, and name what changed.

### The problem
- The command that makes a mod ends with: type /extensions reload. The new mod does not show.
- An edit to the code of your linked extension is not seen either.
- Restarting only its program runs the new code, but keeps the old list of tools.

### With it
- /extensions reload adds new mods and restarts the linked extensions whose files changed.
- It says what happened, for example: ci-watch reloaded, 1 new tool.
- It waits until the agent has finished what it is doing.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, making a mod | Start a new session to see it | Reload, and it is there |
| You, writing an extension | Told there is nothing to reload | The new code and the new tools |
| Your agent, writing one for you | Follows the docs and sees no change | Sees its work in the same session |

## Try one tool of your extension without a model

The test command says ok although it only starts your extension. It will say what it checked, and run one of your tools with the input you give, so you see its answer.

### The problem
- orrery ext test promises to run the tests of an extension. It runs none.
- To see one answer of your tool you need an agent, a model and the right question.
- The number of calls it reports is always 0.

### With it
- orrery ext test ./my-ext --call lookup --input args.json prints what the tool answers.
- Whatever the tool asks from Orrery is listed as pretended, so ok means what it says.
- Without a call it says: starts, offers 2 tools, nothing was run.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a tool | Pay a model to learn that it answers | One command, no model |
| Your agent, writing one for you | Believes ok | Checks the answer before it says done |
| Your checks at each change | Only prove that it starts | Prove that a tool works |

## A failing extension tells you and your agent why

When an extension or a view fails, the reason is in a log nobody reads, or nowhere. One list for each extension will say what failed, when, and how to fix it.

### The problem
- A tool is missing, and the message sends you to a list of running programs. The reason is not there.
- A guard that crashes is skipped. The call goes on, and nobody is told.
- A panel can stop and stay on your screen as if it still worked.

### With it
- When a session starts, one line names what did not load and why.
- The panel says that it stopped, why, and shows Reload.
- Your agent asks for the same list, repairs the file, and checks that the error is gone.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, using an extension | A tool is gone, no word why | One line with the reason and the fix |
| You, writing one | Search through log files | orrery ext show, with the last errors |
| Your agent, building a panel for you | Asks you to copy the error | Reads it, fixes it, looks again |

## Pack, check and install agree, up to the list entry

Packing, checking and installing look for different files, so sharing an extension fails on Windows, and the last step names a page you do not have. They will agree, and print the entry to publish.

### The problem
- On Windows you must rename your program by hand before it packs.
- The release steps for a Node extension make a package that cannot start.
- You write the entry for the public list by hand, from what your extension already says.

### With it
- What checks and packs also installs and starts, on every system.
- After packing you see the entry of your extension, ready to paste, and the page that says where.
- The check stops you when the description is still the one of the starter.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, publishing on Windows | Packing fails on the program name | It packs |
| You, publishing a Node extension | Packs, then does not start | Told before you publish |
| Whoever installs it | Can get one that cannot start | Gets one that starts |

## A new extension builds, type-checks and packs as written

The starters need files only our own copy of the code has: red lines in the editor, no release steps, a pack that refuses the result. Every starter will work in an empty folder.

### The problem
- A new view shows red lines in your editor, since the types of its parts do not come with it.
- A new Rust extension does not pack before you edit its settings.
- The build step written for you breaks in the PowerShell that comes with Windows.

### With it
- orrery ext new, install, build, pack: each step works with nothing changed.
- Your editor knows every tag of a view.
- The steps that release it on GitHub are already in the folder.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on the first day | Fix the starter before you begin | Start with your own idea |
| Your agent, writing a view for you | Cannot check its types | One command tells it what is wrong |
| You, sharing it | Copy the release steps from a page | They are there |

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

## Continue opens the conversation of that session

With two sessions of one agent in one folder, Continue can open the folder's last conversation in both, and messages can go missing. Each will return to its own, or say that it cannot.

### The problem
- After an update or a restart, both sessions take the last conversation of the folder.
- An imported session opens the last conversation too, though the import promised its own.
- Nothing tells you that it is the wrong one.

### With it
- Each session returns to its own conversation, when its agent can do that.
- When it is not known, the button says "Continue the last one of this folder".
- An import promises only what that agent can do.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, two sessions in one folder | Both can write in one conversation | Each has its own |
| You, after an import | The wrong conversation can open | The one you picked |
| You, with an agent that cannot | The last one, without a word | The last one, and it says so |

## The model gets tool results as text and pictures

A screenshot from a tool reaches the model as a wall of text it cannot see, and you pay for it. It will see the picture, and plain text comes without extra marks.

### The problem
- You ask the agent to check a page, and it cannot look at its own screenshot.
- Each line break and quote of every result is written out as a mark, which costs tokens.

### With it
- The model describes the screenshot, and the tool card says image: png, 120 KB.
- A model that cannot see pictures is told that one was left out.
- Text reaches every model as it was written.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, checking pages with a browser server | Pay for a picture nobody sees | The model sees it |
| You, on a model without vision | The picture comes as text | One short line says it was left out |
| Anyone | Pay for the extra marks | Send fewer tokens |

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

## Your machines stay listed and reconnect by themselves

One network hiccup removes all your relayed machines, and after sleep a dead one still reads connected. Machines will stay listed, show their real state, and reconnect without you.

### The problem
- One failed look at the list removes every relayed machine and ends its live connections.
- After sleep a dead machine still reads connected, so there is no Reconnect to press.
- One that fails its first try is never tried again.

### With it
- Only a real sign-out clears the list. A hiccup changes nothing.
- A row turns to "Reconnecting" about a minute after the connection died, and comes back alone.
- While a machine is away, its tab says so and does not swallow what you type.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after sleep or another Wi-Fi | You restart the app | It is back by itself |
| You, on a train | Machines vanish from the list | They stay, with their state |
| Your agents over there | They go on working | No change |

## The limits in your profile really hold

A profile that names its extensions still loads them all, and a budget under a profile name with a dot is not read. Each limit will hold, or the start says it does nothing.

### The problem
- Of the extensions a profile names, only MCP servers are limited. All others load anyway.
- The tools listed for an agent in the config are read and never used.
- A budget under a profile called v1.2 is ignored.

### With it
- A budget holds, whatever the profile is called.
- The start says: profile review, extensions has no effect yet.
- Then the lists really limit, and the line goes away.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a review profile | Get every extension anyway | Get what you named |
| You, with a dot in a profile name | Spend without the limit you set | The limit holds |
| You, whose profile works today | All extensions load | Could lose some, and are told first |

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

- The session, after a test on both computers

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

## orrery eval refuses to compare two profiles

orrery eval with two profiles plays the same recorded answers for both, so their agreement means nothing. Until it can run the real agent, it will refuse and say why.

### The problem
- The table compares two names, not two profiles.
- The code knows it, and nothing on screen says so.

### With it
- orrery eval run --profile a,b stops and says: both would play the same recorded answers.
- Agents with a command line of their own still compare.
- With one profile, the output says that no tools are sent.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, choosing between two profiles | Trust a result that measured nothing | Are told at once |
| You, comparing agents by their command line | It works | No change |

## The site only promises what Orrery does today

The home page promises commits from the Changes window, and the harness page calls four extensions built in that a fresh install lacks. Both pages will say what is true.

### The problem
- The home page shows a commit box. The window it shows has none.
- Git, Anthropic, Ollama and sub-agents are said to come with Orrery, nothing to install.
- Two more cards are invented examples, with a price that was never filled in.

### With it
- Each card shows the one command that adds it.
- The picture of Changes is a picture of the real window.
- The invented cards are gone.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, installing it for the commits | They are not where the page says | You know before you install |
| You, choosing it for Claude or Ollama | A fresh install does not have them | The command is on the card |
| You, comparing products | Find invented cards | Find real ones |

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

## Allowed commands stay allowed when you chain them

You allowed cargo test and git, yet a line that chains them asks every time, and a script is refused. Each part will be checked on its own, and the strictest answer wins.

### The problem
- Only a rule that allows every command covers a chained line.
- So you answer the same question again and again, or you allow everything.
- A quoted semicolon in a commit message counts as chaining too.

### With it
- git add . && cargo test runs, when both commands are allowed.
- When one is not, the question names that command and no other.
- A line Orrery cannot split safely stays as strict as today.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with narrow allow rules | Are asked for each chained line | Your rules hold |
| You, running scripts | The line is refused | It runs when each part is allowed |
| Your safety | Strict | A splitting mistake is the risk |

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

## Files and Changes in a folder of several repositories

Start an agent in a folder that holds several repositories, and Files, Changes and Review are gone. Files stays in any folder, and Changes lists each repository, read only.

### The problem
- Your agent works on api and web, started in the folder above. You see none of its changes.
- A folder of notes, with no repository at all, has no Files button either.

### With it
- Files is there in every folder.
- Changes shows one group for each repository: "api, 4 files" and "web, 2 files".
- To commit or discard, you open a session in that repository.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with api and web side by side | No button, no changes | All changes in one place |
| You, in a folder of notes | No Files | Files |
| You, in one repository | Works | No change |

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

## A guard that can never match is reported

You write a guard for bash, but the tool is called builtin.bash. It never matches, and every call passes in silence. Loading will name the mistake and the right tool.

### The problem
- The full name of a tool always has two parts, such as builtin.bash.
- A guard for bash alone loads without a word and never stops anything.
- The page on mods teaches the short name, which works only there.

### With it
- When the extension loads you read: this guard matches no tool, write builtin.bash.
- Your own refuse rules in the settings get the same check.
- A guard that loads today keeps doing exactly what it did.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a guard | You think you are covered | Told at once, with the right name |
| You, using that guard | Nothing is stopped | You see that it does nothing |
| Your agent, writing one for you | Reports that it is done | Gets the mistake and corrects it |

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

## The docs match what Orrery does

Pages on permissions, launchers, views, settings and providers say things that are not so, or leave keys out. One pass corrects them, and a test keeps the tables right.

### The problem
- The table of permissions leaves out five of them, and the error message leaves out the same ones.
- One page says there is no folder picker, and another part of it describes the picker.
- An example tells agents to run a comment command that only extensions can call.

### With it
- Every sentence on the list below is corrected, the worst first.
- The tables of keys are compared with the program at each change, so they cannot drift again.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing an extension | A permission is missing in the page | All of them, with what each allows |
| You, setting something up | A step that does not work | A step that does |
| Your agent, reading the docs | Copies the mistake | Copies what works |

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

## Orrery knows how much text a local model holds

With a local server, Orrery assumes far more room than the model has, so the start of your talk is dropped silently. It will ask the server, and refuse a size it cannot use.

### The problem
- Orrery counts on 128,000 tokens, while the model often runs with 16,384.
- Past that, the server drops the oldest messages without a word, your request first.
- A size you set wrongly is replaced silently.

### With it
- The footer shows the real size of your model.
- A long talk is shortened in time, before anything is dropped.
- A wrong size stops with: contextLength must be a number from 512.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on a local model | Can lose your request and not know it | It is shortened in time |
| You, with a typo in the size | Run with another size | Read an error with the setting |
| You, on a hosted provider | The size is known | No change |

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

## Delete session can really remove its worktree

Also remove its worktree fails today, after your agent was already stopped. Delete will check first, say what you would lose, and stop nothing when it cannot work.

### The problem
- The app refuses its own first question to git, so the tick never works.
- Your agent is stopped before that, and the session stays behind.
- Nothing says that files git ignores, such as .env, would go too.

### With it
- The question says "4 files not committed, 2 commits not merged", before anything stops.
- Commits not merged? Delete, keep the branch.
- When it cannot work, nothing stops, and it says why.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after three attempts | Stopped agents and leftover folders | The two you do not want are gone |
| You, with work not committed | You learn it after the stop | You read it in the question |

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

## The extensions page tells the truth about each one

Nothing says that most extensions act only on Orrery's own agent, and the page misstates what each one asks for. Two headings will split them, and each page lists what is really asked.

### The problem
- You use Claude Code, install an extension, and it does nothing for you.
- The page says that you decide on each permission. You are asked once, for all of them.
- Every permission reads anything, also when the extension asks for two programs only.

### With it
- Two headings: Works with every agent, then Only for Orrery's own agent.
- Git shows what it asks: start git and gh, nothing else.
- Where the author said nothing, the page says so.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with Claude Code or Codex | Find out after you install | See it before you install |
| You, deciding if you trust one | Read anything on every line | Read what it really asks |
| You, publishing one | Sent to a place that is gone | Sent to the public list |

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
- Your phone stands in Machines beside your computers: scan to add, Remove to end, nothing to set.

### What changes on screen
- Your phone: the sessions, one that needs you, and the page an agent built

- Machines: your phone stands beside your computers

- Add a machine: scan, and the phone is in

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, away from the desk | Agents stand still | You answer in a minute |
| Users of Claude Code | – | Allow and Deny from the first day |
| Users of other agents | – | You see them; answers come later |
| Someone who finds your phone | – | Never gets a shell; Remove ends its key |

### Can a prompt do it?
No. An agent cannot show you its question on your phone, or take your answer from there.

### What it costs
Big. Five fixes to questions and marks come first.
- It opens a door on your computer: only while a phone is in the list, and never to the internet.
- You need a private network such as Tailscale.

## See the whole command before you press Allow

In Needs you, the row only says that the agent wants to use Bash, so you allow it blind. You will read the command itself, and get only Open when it does not fit.

### The problem
- The row says "needs your permission to use Bash", never which command.
- To know, you open the session, and then the list saved you nothing.

### With it
- The row shows the session, the tool and the whole command, then Deny and Allow.
- A command too long for the row says so and offers Open, never Allow.
- System notifications keep today's words, since a command can hold a secret.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, answering four sessions from the list | Allow blind, or open each | Read, then answer |
| You, with an agent that does not report it | The short sentence | No change |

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

## The Mac app has Mac keys and its own name

On a Mac, cmd T does nothing, cmd W can close the whole window, the menu says nsh, and banners come for agents you are watching. These four will work as you expect.

### The problem
- The keys you know from every other Mac app do nothing, or too much.
- The menu bar reads nsh and Quit nsh.
- A banner tells you about the agent in front of you.

### With it
- cmd T opens New session, cmd W closes the pane, shift cmd W the window.
- The menu reads Orrery and Quit Orrery.
- No banner while Orrery is in front.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, new on a Mac | The first keys go wrong | The keys you know |
| You, with a set of keys you chose | Your set | Your set, no change |
| You, on Windows or Linux | No difference | No change |

## Screen reader mode asks its questions as numbered lines

With screen reader mode on, the question to trust a folder and the model list never appear, so you cannot answer. They become numbered lines: type the number.

### The problem
- A folder with Orrery settings asks for your trust, and you get an empty box.
- /model, /resume and /extensions open lists that are never drawn.

### With it
- Trust this folder? 1 yes, 2 no. Type a number.
- Models and sessions come the same way, printed once and whole.
- /extensions names the commands that do the same.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Blind people who use a screen reader | Cannot open such a project | Answer with a number |
| Anyone on the normal screen | Lists as today | No change |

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

On a light terminal, the first screen and the line that resumes your session are near white and cannot be read. Orrery will start with a light look there.

### The problem
- Orrery picks its dark look without asking the terminal for its background.
- When you quit, the line that brings your session back is near white too.
- The way out, ORRERY_THEME=paper, is only in the docs.

### With it
- A light terminal gets the light look at the first start.
- The last lines use the own colour of your terminal.
- A look you chose yourself always wins.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, new, on a light terminal | Cannot read the first screen | Read it |
| You, quitting | Miss the line to come back | Read it on any background |
| You, who chose a look | Your look | No change |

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
- You install orrery, pick the provider, and it asks for a key you do not have.
- A key is a second bill beside the plan you pay for.

### With it
- /providers has "Sign in with ChatGPT". The browser opens, you approve.
- You pick a model and type. /model says "your ChatGPT plan".
- It says that this is a preview, and what to do when it ends.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, new, with a plan | Stop at the first screen | A first message in a minute |
| You, with a key | Works | No change |
| Your colleagues | – | Each with their own plan; it is never shared |

### Can a prompt do it?
No. Without a model there is nobody to ask.

### What it costs
Medium. The owner has to say yes to one test on a real plan.
- It is a preview. The company can change it or end it.
- Your sign-in stays on your computer. It never goes to Orrery Cloud.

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
- A model writes the summary freely, and nothing checks what it keeps.
- A rule given with /compact is gone at the next automatic shortening.

### With it
- Your messages stay as you wrote them, newest first, within a share of the room.
- A short reply such as yes keeps the end of the answer before it.
- The marker says: 14 of your messages kept.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in a long task | Repeat your rules | They stay |
| The model | Reads a summary of your words | Reads your words |
| You, in short talks | Nothing is shortened | No change |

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

## A new worktree is ready before the agent starts

Every new worktree lacks your packages and local settings files, so each agent begins by failing. Say once what to copy and what to run, and Orrery does it first.

### The problem
- A new worktree holds only what git knows: no .env, no installed packages.
- Four agents started side by side means four installs by hand, or four agents that find out.
- When an agent starts a helper, nobody is there to install.

### With it
- New session copies the files your project lists for it, and says how many.
- Then it runs one command of yours, such as pnpm install, where you can see it.
- When it fails: Try again, or Start anyway.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, starting four agents | Four installs by hand | One line, typed once |
| Your agent's helpers | Begin in a broken folder | Begin in one that works |
| Your colleagues | Each finds out alone | The list of files comes with the project |

### Can a prompt do it?
Partly. A line in the project's instructions makes the agent install. It costs tokens in every session, and no agent can invent the missing settings file.

### What it costs
Medium. Nothing has to come first.
- Orrery starts a command by itself, so only you can write it, never a project.
- Your secrets are then in more folders. They go when the worktree is removed.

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

## See which branches still fit, and agents can ask

After you merge one branch, nobody can say which others still fit. Worktrees shows how far behind each one is and what conflicts, and an agent gets the same answer in one call.

### The problem
- You merged the first of four. The other three may conflict now, and you learn it one by one.
- Worktrees says "no upstream" for each branch that New session made.
- Your main agent cannot tell its helpers who goes first.

### With it
- Each row says "3 behind main, fits" or "conflicts in 2 files".
- An agent asks once and gets the same for all branches, also between two of them.
- Orrery only answers. It merges nothing.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with four branches | Try each merge | Read four rows |
| Your main agent, with helpers | Guesses the order | Decides from facts |
| You, writing an extension | Write the git part yourself | One call |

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

## An empty or cut answer is not called success

A model that returns nothing counts as success, and one whose long write was cut is told its format is bad. You, your script and the model will hear the real reason.

### The problem
- With nothing to say, orrery run prints an empty line and reports success.
- An older piece of text can even be passed off as the answer.
- A write cut by the output limit is sent again, just as long.

### With it
- It says: the model answered nothing, ask it to continue or try another model.
- Your script gets a failure code.
- A cut write tells the model to write smaller parts, and names the setting to you.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, using orrery run in a script | See success with no answer | See a failure |
| You, asking for a large file | Watch the same failure again | It is written in parts |
| You, on a small model | An empty line | A clear message |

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

## Edit session shows only what it can change

Edit session lets you pick another model and effort, then ignores both. It will no longer show them; you pick them in New session.

### The problem
- You change the model, press Save, and the session goes on with the old one.
- Nothing says that your pick was ignored.

### With it
- Edit session shows the name, the folder and what else it can really change.
- Model and Effort stand in New session, where they work.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, changing a session's model | Ignored without a word | No field that does nothing |
| You, in New session | Model and effort apply | No change |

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

## Esc stops your helpers too

When only helpers are working, Esc does nothing, and the effort you ask for is only a sentence in their task. Esc will stop them, and the effort will be set.

### The problem
- The page on sessions promises that Esc stops every helper.
- The terminal sends it only while the main agent works.
- The answer says the effort applies, and nothing sets it.

### With it
- Esc stops every helper that still works.
- An open view closes first, the next Esc stops them.
- High effort for a helper is really used by its model.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with three helpers going the wrong way | Cannot stop them with Esc | One key stops them |
| You, asking for more or less effort | Get the normal one | Get what you asked for |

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

## The app asks each machine what it is

Your server may run another system or an older Orrery, but the app treats it like your own computer, so a shell fails to open. It will ask once and act on the answer.

### The problem
- From Windows, a shell on a Linux server looks for PowerShell there and fails.
- After an update here, a server can stay on another version, and things fail later without a reason.

### With it
- A shell opens with the shell of that machine.
- Its row says "Orrery 0.30.18 there, 0.30.21 here", with the command to run there.
- Extensions can ask which system a session runs on.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a server of another system | The shell fails to open | It opens |
| You, after an update | Odd errors days later | The row tells you |
| You, writing an extension | You guess the system | You read it |

## Workflow steps run as real agents, with their limits

A workflow step ignores the model, prompt and limit you gave it, and one failing command ends everything. Each step will run as its agent, within its limit, and a failure can be handled.

### The problem
- A step with a small limit can spend as much as the whole session.
- Two agents side by side: the second is refused as busy.
- Failing tests end the workflow, so they cannot be fixed and run again.

### With it
- Each step has the model, prompt and limit of the agent it names.
- Steps side by side work side by side.
- Build, test, fix until it passes can be written as a loop.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a workflow | Cannot write fix until it passes | Can |
| You, giving a step a small limit | It can spend far more | The limit holds |
| You, naming an agent that does not exist | It runs anyway | It is refused by name |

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

## Every folder and session says in one line what goes on

With nine sessions open you click each one to remember what it is for. A folder now says what the project is, and each session says in its header what it does.

### The problem
| Where | What you see today |
|---|---|
| A folder in the sidebar | A name and a number |
| A session | A name and a state |

### With it
- A folder in the sidebar shows your one line about the project, and nothing about its sessions.
- The session line, such as "Allow git push?", stands in its header, in Go to and Needs you.
- You can write both lines yourself, and nobody overwrites them.

### What changes on screen
- A line under each folder, and one in the header of the session

- Needs you: what it is about

- Go to finds a session by what it does

- Write the line yourself: the menu of a folder

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with many sessions | Open each to look | Read its line |
| You, with very many folders | See more at once | See fewer: each row is higher |
| Extensions with a part in the sidebar | Have more room | Get a little less |
| Someone with a screen reader | Name and number | One label that says it all |

### Can a prompt do it?
No. It is about what the app shows. It asks no model at all.

### What it costs
Medium. Nothing has to come first. Three drawings of the sidebar come before the code.
- A program can put anything in its title, so the line is plain, cut text.
- After a restart a session has only the line you wrote, until something happens.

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
- Your agent writes the line of the folder and of the session

- Needs you says what is done

- Before the first use

- Settings, Your agent

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with many sessions | Guess from titles | Read what happened |
| Your plan | – | Pays a little, and Settings, Cost shows how much |
| Your words | Stay with that agent | The last answer also goes to the one you picked |
| Extension authors | – | Use the same call, with no question and no limit |

### Can a prompt do it?
No. You would ask every session after every turn, and copy the answer into its name.

### What it costs
Big. The lines of folders and sessions come first.
- The terms of Claude do not clearly allow the app to use your plan by itself. You decide.
- An update of an agent can break the way we ask it.

## Cost panel in Settings

When the app asks your agent something, it uses up your plan, and you cannot see how much. Settings shows the tokens and the estimated price over time.

### The problem
- The app will ask your agent by itself, for the line of each session.
- Nothing says how often, for what, and what it would cost.

### With it
- Tiles on top: all tokens, input, output, read from the cache, questions, estimated price.
- A chart over a day, a week, a month or a year, split by model or by who asked.
- A list with one line for each question: who asked, for what, and how much.

### What changes on screen
- Settings, Cost

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on a plan | Do not know what the app used | See it, and what it would cost with a key |
| You, with a key | See it on the bill | See it before the bill |
| Extensions that ask your agent | – | Ask as often as they need, and stand in the list by name |

### Can a prompt do it?
No. Agents do not know what the app asked them, all together.

### What it costs
Medium. The app asking your agent comes first: before that there is nothing to count.
- The price is an estimate. A model without a known price shows none.
- It counts only what the app asked, not what your own sessions cost.

## Agents and extensions create and name sessions

An agent can open a file for you, but it cannot start a session. Now agents and extensions create one with its agent, model, effort and first prompt, at once and without a dialog.

### The problem
- You say "put this in a session of its own", and the agent cannot.
- Ten sessions carry names that say nothing, and you rename them by hand.

### With it
| It wants to | What happens |
|---|---|
| Create a session | At once: agent, model, effort, folder, worktree and first prompt are what it says |
| Rename one | At once, with Undo |
| Remove one that stopped | At once, with Undo, as when you do it |
- The new tab stands beside the others and starts to work. What you are looking at stays in front.
- A line below says who did it, with Open and Undo.

### What changes on screen
- An agent creates a session: it is there, named and at work. No dialog, no press

- The new session: what it was given stands in it from the start

- It renames one, and you can take it back

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Do it all by hand | Say it, and it is there |
| Your agent, of any maker | Knows only files and pages | Creates, names and lists sessions |
| Extension authors | Cannot reach sessions | The same commands |
| Your worktrees | – | Never removed with a session |

### Can a prompt do it?
No. An agent has no command for sessions today.

### What it costs
Medium. Nothing has to come first. Agents that work as a team build on it.
- An agent can spend your plan without a question. After five new sessions in ten minutes, Orrery asks.
- A session that still works is never removed without a question.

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
- A circle marks the place: its number counts the comments, its colour says who began the thread.
- The button at the top shows every session, newest first, with Send for each. A session shows only its own.
- Threads stay with their session through a restart, a new name or a merge.

### What changes on screen
- The button of the top bar: the comments of every session, the newest session first

- Changes, with a thread open under its line and the list of all of them

- The button of a session: only the comments of this session, from every view. Here one is open

- Send all: exactly what the agent gets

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

"The second table, no, the one below": the agent changes the wrong one. Turn on comment mode, click the thing on the page and write. Turn it off, and the page works as before.

### The problem
```mermaid
flowchart LR
  y(["You see a button under a menu"]) --> w["You describe it in words"] --> g["The agent looks for it"] --> x["It changes the wrong one"]:::bad
```

### With it
| Comment mode | A click on the page |
|---|---|
| On | Writes a comment there. The page gets nothing |
| Off | Works as always. Only a circle opens its thread |
- One button turns it on and off, and Esc turns it off. It stays on for several comments.
- A frame follows the mouse. Beside every part you may also click an empty place.
- The agent gets the address, the text and how to find it in the page.

### What changes on screen
- Comment mode is on: wherever you click, you write a comment

- Comment mode is off: the page works as always. The circles stay, and one press opens a thread

- What the agent gets, and a part that is gone from the page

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
- Turning the mode on may close an open menu. A key that works in the page has to help.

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
- Each writer has a face and a colour. An agent bears the name of its session.
- Resolve closes a thread, Open again brings it back, and the field to answer is always at the bottom.
- Orrery passes an agent's words to another only when you send them, so two never go on without you.

### What changes on screen
- An open thread: who said what, before and now, and a place to answer at the end

- The list of threads, and a resolved one that can be opened again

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
- Running, a panel beside your session, shows one app, its address and the agents that use it.
- A session says "waits for tests, second in the queue". Move the urgent one up.
- Add anything only one can use, such as a test phone or a database.

### What changes on screen
- What runs in the folder, beside a session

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
- One question, when the agent has opened a pull request

- The session waits, and says for what

- Next morning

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

## Two accounts of one agent, side by side

You have a Claude Code account from work and one of your own, and New session knows only one of them. It gets an Account field, so both run side by side.

### The problem
| Today | What happens |
|---|---|
| You want the other account | You sign out and in again, and every session changes with you |
| You start it in a plain shell | It works, but without Continue, Allow and Deny |
| You forget which one it is | Your own plan pays for the work, or the other way round |

### With it
| Agent | What keeps a second account apart |
|---|---|
| Claude Code, Codex, Pi | A folder of its own, with the sign-in in it |
| GitHub Copilot | One sign-in for all, so each session gets its own key |
| Gemini | The same, with an API key |
| Cursor | Not known yet, so it keeps one account |
- Pick the agent, then the account. The header of each session says which.
- A folder remembers its last account. Continue and a restart stay on it.
- Adding one tests that both stay apart, or refuses.

### What changes on screen
- New session, Claude Code picked: choose which of your accounts it uses

- Two sessions of one agent, each on its own account, and the header says which

- The first time: add an account

- An agent that keeps one sign-in for the whole computer: each session gets its own key

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with two accounts | Sign out, or a plain shell | One field, both at the same time |
| You, with one account | One tile for each agent | No change |
| Your agents | Cannot say which account a helper uses | Name it when they create a session |
| Your sign-ins | In the folder of each agent | They stay there. Orrery never reads them |

### Can a prompt do it?
Partly. An agent can write you a small extension that adds a second tile, with Continue, Allow and Deny. It has no name in the header, no sign-in, and no memory for each folder.

### What it costs
Medium. Nothing has to come first.
- A second account has its own settings and conversations, and Orrery's skill has to be put into it.
- Tried here: Claude Code and Pi. Codex, Copilot and Gemini are read in their code and pages, not run.

## An agent opens other sessions as its helpers, after your Allow

You start every helper by hand and look when it ends. Now one agent asks for the sessions it needs, you press Allow, and they work under its tab.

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
| The question shows, for each session | Example |
|---|---|
| Its name, agent and model | Write tests, Claude Code, haiku |
| What it does, in a line or two | Writes the tests for refunds with tax |
| Where it works | The folder payments-tests, branch tests/refunds |
- Allow or Deny, nothing to set. A later team asks again.
- The tab of your session shows how many helpers it has. Press it: they open beside it as one group.
- One press goes to any of them. Their results stay after a restart.

### What changes on screen
- A session with three helpers: closed, its tab says who they are and how many

- Press the number: they open beside it, as one group. One press goes to any of them

- Go to another helper without the mouse: the name in the header lists the team first

- The question, once: Allow or Deny

- The tab in every state

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Open, paste and check each session | One yes, then you stay in the first session |
| You, with one agent | One session | No change |
| Extension authors | Cannot start an agent | Can, and you get the same question |
| Your files | Agents work in your folder | The question says which folder each one uses |

### Can a prompt do it?
Partly. An agent can run another agent's program in its shell. But you do not see that helper, and cannot answer what it asks.

### What it costs
Big. Agents that create sessions come first, and sessions that wait. Then a trial whether Codex can reach Orrery without asking you each time.
- Several helpers use up your plan at once, and nothing limits it for now.
- A helper may do what its own agent allows. When it asks, its tab says that it needs you.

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
- Changes, sorted by who made them

- Two agents want the same file: one waits, and you see it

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
- The bar on top and the sidebar

- The menu of a folder

- The menu of a pinned folder: it has no ✕, so nothing closes it by accident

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

## An extension can have a folder of its own, and still open beside a session. Browser first

A page you need all day lives beside one session. An extension now brings a folder of its own, pinned and always there. Browser is the first, and it still opens beside a session.

### The problem
```mermaid
flowchart LR
  docs["A page you read all day"] --> pane["A pane beside one session"] --> other["You go to another session"]
  other --> q["Where is the page?"]:::bad
```
- An extension that is about all your work, such as a board, has no place of its own either.

### With it
| An extension has | For example | How you get it |
|---|---|---|
| A folder of its own | Browser, or a board of issues | It is there once installed, pinned. Nothing to add |
| More folders, if its author wants | Browser | The pin on a page beside a session |
| A pane in a session too | Browser | Beside any session, as today, at the same time |
- An author writes one view, and it works in both places.
- You may unpin or move the folder. It only goes when you turn off or remove the extension.
- The board of GitHub and Jira issues is only an example. Anybody can build it, or another one.

### What changes on screen
- Install an extension, and its folder is there: pinned, with nothing to add or set up

- Browser has its folder too: the whole width, and no session behind it

- At the same time, Browser stays a pane beside a session. The pin gives this page a folder too

- Only an example of what an extension can build: a board of GitHub and Jira, there once it is installed

- The same example: press a card, and the whole issue stands beside the board

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Open the same page again in each session | One press away, in a folder that stays |
| Extension authors | A view inside a session's folder | Also a folder for all sessions, for four lines |
| Agents | Open a page beside their session | Can give it a folder too. Only you close it |

### Can a prompt do it?
No. An agent can open a page beside its session. It cannot give the page a place that stays for all of them.

### What it costs
Medium. Pinned folders come first. The board is built later, and only if you want it.
- Each open folder keeps its page in memory, like a pane does today.
- Everybody who has Browser gets one more row in the sidebar. It loads when you open it.

## An extension runs once, for its folder and every session

Three open panes of one extension ask GitHub three times and show three ages. One file that runs once would ask once. Measured: it saves no memory, so it should wait for a second extension.

### The problem
```mermaid
flowchart LR
  p1["Pane in session 1"] --> gh["GitHub, asked three times"]:::bad
  p2["Pane in session 2"] --> gh
  p3["Its board in a tab"] --> gh
  gh --> you(["You see three ages of one list"]):::bad
```

### With it
| Ten panes, 500 issues | Today | Running once |
|---|---|---|
| Asks GitHub | 10 times | Once |
| Memory, after refreshes | 326 MB | 302 MB, about the same |
| Work for one refresh | 0.7 s | 0.5 to 0.8 s |
| Same, drawing only 10 rows | not measured | 39 MB |
- Better for one thing: one question, and one answer everywhere.
- Memory comes from the rows a pane draws. Drawing fewer helps, and needs nothing new.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Panes of one extension can disagree | One answer everywhere |
| Extension authors | A hidden popup, used as a trick | One file that runs once |
| Your computer | 3 to 17 MB for each open pane | The same, and one more copy |
| Extensions you have | Work as they are | No change |

### Can a prompt do it?
Partly. An agent can write an extension that hides this in a popup, as Browser does. That popup follows the session in front, and starts over when you switch light and dark.

### What it costs
Medium. The board of issues comes first: it is one copy already, and holds its list alone.
- Build it only when a second extension asks for the same thing from several panes.
- If the one file stops, all panes stop. Today nothing tells you, so that is repaired first.

## Changes, Review and Pull requests work from any folder

Open a session in a subfolder: Review finds no changes, Changes cannot discard, and a pull request never gets its own worktree. One shared git part will give every view the right answer.

### The problem
| Where | What happens today |
|---|---|
| Review, in a subfolder | Each file "has no changes now" |
| Changes, in a subfolder | The diff and Discard are refused |
| Pull requests, new worktree | A folder is made, and the branch is not in it |

### With it
- All three work, wherever in the repository your session was opened.
- A comment you write while the agent works is never dropped without a word.
- An extension you write asks git the same way, and gets the same answers.

### What changes on screen
- Your session was opened in packages/web, one part of the shop

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in one part of a large repository | Views that contradict each other | Views you can trust |
| You, writing an extension with git | You repeat our mistakes | Two calls |
| You, at the top of a repository | Works | No change |

## A view can read what each session last said

A view you write sees that a session runs, nothing more. It will also read the last answer, the open question, the conversation and the folder the agent works in now.

### The problem
- You build a board of tasks, and a card cannot say how its session ended.
- The agent tells Orrery all of it, and Orrery throws it away.
- An agent moves to another worktree, and Changes still shows the old folder.

### With it
- One call gives your view each session's last answer, question and folder.
- It hears of a change by itself, with no timer.
- Changes says "The agent works in login-fix now", with Show it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a view | You know only that it runs | You show how it went |
| You, reading Changes | An old or empty diff | It tells you where the work is |
| An agent that reports nothing | – | The fields stay empty |

## A test fails where the app would refuse

Your extension's tests pass, and then the app refuses the same command. The test kit will refuse it too, in the same words, so you see it before you publish.

### The problem
- All tests are green, and in the app your button says it may not run that program.
- It happened to our own extensions, and we shipped them.

### With it
- A test that runs an undeclared program, or runs it in a wrong folder, fails.
- It says why and what to do, with the words of the app.
- The agent that writes your extension repairs it before you press the button.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing an extension | You find it by hand, in the app | Your test finds it |
| People who install it | A button that is refused | A button that works |
| Your tests of today | Green | Unchanged until you pass your manifest |

## New session lists the models your agent has today

Our model lists are written by hand, so names stay after they are retired and new ones are missing. New session will ask the installed agent, and use our list when it cannot say.

### The problem
- You pick a model from the list, and the agent refuses it: it was retired weeks ago.
- A model that came out this week is not in the list until we release.

### With it
- Model shows what your agent, with your sign-in, offers now.
- Create never waits for it. Signed out or offline, you see our list, and it says so.
- Our own lists are corrected first, at once.

### What changes on screen
- Codex is picked, and Model is open

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, picking a model | Names that no longer work | Names that start |
| You, with an agent that cannot list them | Our list | Our list, corrected |
| You, bringing your own agent | You keep a list by hand | One line in its launcher |

## One question says what you would lose

Deleting a session, deleting a worktree and quitting each ask something else, and each leaves something out. One question will name what is unsaved, what is not merged and who still works there.

### The problem
| You | Today it says nothing about |
|---|---|
| Delete a worktree | The agent that still works in it |
| Delete a session | Commits that are not merged |
| Quit from the tray | Files you have not saved |

### With it
- Nothing to lose, no question. You are asked less often than today.
- Else one question names it: "1 file not saved, 2 commits not merged, api still works here".
- Two buttons: the action and Cancel.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, cleaning up on Friday | Each place asks something else | One question, only when it counts |
| Your agent, removing a session it made | It cannot know what is in it | It looks first |
| You, writing an extension that removes things | You write your own question | The same one |

## Your editor completes and checks Orrery's settings files

You write a settings file by hand and learn of a typo when Orrery starts. Your editor will offer each key with what it does, and underline a wrong one as you type.

### The problem
- You look each key up on a long page.
- That page leaves keys out, so a correct key can look wrong.
- One wrong name in an extension shows only when you load it.

### With it
- Your editor lists the keys that fit there, with one line on each.
- A wrong name or value is underlined before you save.
- Your agent reads the same list before it changes a setting.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, changing a setting by hand | Try, start, read the error | See it while you type |
| You, writing an extension | Search the page on permissions | Pick from the list |
| Your agent | Guesses a key | Reads which ones exist |

## Any agent knows how to build you an extension

You ask your agent for a panel with your open tickets, and it guesses, because it does not know how. It will get one short guide for your version, and build it with you.

### The problem
- Your agent knows how to use Orrery, but nothing tells it that it can add to it.
- Only Orrery's own agent has a guide, and only for small panels.
- The full page on panels is too long to read first, so it copies half of it wrong.

### With it
- You say: show my open tickets beside this session.
- Your agent reads the guide, makes the panel, and it appears when the first file is saved.
- You say what to change. It sees its own mistakes and repairs them.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with any agent | Get something that does not load | Get your panel, in the app |
| Your agent | Guesses, or searches the web | Reads two pages that fit your version |
| You, not a developer | Cannot add anything | Describe it, and press Allow |

## Start your extension from one that already works

A new extension starts as hello world, and the examples in the docs are to copy by hand. Pick a working one, such as a guard or a board, and change it.

### The problem
- The starter greets you. Your guard or your board begins on the next, empty page.
- Working examples exist, but you find them on the web and copy them file by file.
- Pieces copied from the docs do not always run.

### With it
- orrery ext new alone lists what there is: stop something, add a tool, a board, plan and act.
- orrery ext new my-guard --from guard gives you the working one under your name.
- Its test runs before you changed a line.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with an idea for a guard | Learn the parts first | Change one that works |
| Your agent, asked for a board | Puts pieces together | Starts from a board |
| You, reading the docs | Read pieces nobody ran | Read the files of a tested one |

## Install on the site opens the app at that extension

You find an extension on the site, copy a command, and look for a terminal to paste it in. One press will open Orrery Desktop at that extension, with what it asks for.

### The problem
- The page offers only a command, also when you have the app.
- In the app you open Add-ons and search for the same extension again.
- No link from outside can show you a place in the app.

### With it
- Open in Orrery Desktop stands above the command.
- The app comes to the front with that extension, what it may do, and its install button.
- Without the app nothing is lost: the command is still there.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on the extensions page | Copy, find a terminal, paste | Press, read, allow |
| You, sending a colleague a link | Explain where to look | They land on it |
| You, publishing an extension | Put a command in your readme | Put a button there |

## Try a guard on what your agents already did

You wrote a guard and cannot tell if it stops too much, or nothing at all. Run it on the calls of your past sessions, and read which ones it would have stopped.

### The problem
- You wait for the next time, or ask an agent to try the bad command.
- A guard with a wrong name lets everything pass without a word.
- One that stops too much annoys everybody on the first day.

### With it
- orrery ext test ./no-force-push --past looks at the last 500 calls in this project.
- It says: 3 of 412 would have been stopped, and shows them.
- When it is 0, it names the tools that were called, so you see the mistake.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a guard | Hope that it works | Read what it would have done |
| You, adding a rule to the settings | Find out at the next refusal | Find out now |
| Your agent, writing one for you | Says it is done | Shows you the 3 calls |

## At the start, Orrery says what it left out

An MCP server that fails, a second instructions file or a setting in the wrong file is left out silently. One line at the start will say what, why, and how to fix it.

### The problem
- A server that misses a program or a variable is only noted in a log nobody opens.
- With AGENTS.md and CLAUDE.md in one folder, only the first is read.
- Some settings count only in another file, and nothing says so.

### With it
- Above the input: 3 things were left out. Open it, and each has its reason and its fix.
- For example: tracker, TRACKER_TOKEN is not set.
- orrery run prints the same, beside its answer.

### What changes on screen
- A new session in the folder of your team

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, cloning the repository of your team | Cannot tell why tools are missing | Fix it at once |
| You, whose rules stand in CLAUDE.md | Do not know it was skipped | See it, and so does the model |
| You, with nothing left out | Nothing is shown | No change |

## Every run ends with one result scripts can trust

A script can read success when a run failed over attach, or when its main step was refused. Every run will end with one result: done, refused, cut or failed, and the cost.

### The problem
- orrery attach -p reports success after any ending, even a lost connection.
- orrery run looks at the last tool only: a refusal, then a harmless read, is success.
- Nothing is printed about the refusal.

### With it
- orrery attach gives the same codes as orrery run.
- You read: 2 calls refused, git push and cargo publish, with the rule to add.
- With --fail-on-denied, any refusal fails the run.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a job that runs at night | It is green and did nothing | It fails, and says why |
| You, sending prompts to a running server | Your script goes on after a failure | It stops |
| An agent that started the run | Has to guess from the text | Reads one result |

## Every MCP server works here, old or new

From a large MCP server the agent gets only the first page of tools, and a server that speaks only the newest version refuses us. Both will work, and Esc will really stop a call.

### The problem
- The tools after the first page are missing, and nothing says so.
- A server that speaks only the newest version does not connect, and the error can hide why.
- After Esc, a slow query goes on running on the server.

### With it
- All tools of a server are there.
- A server with a version we cannot speak is named, with its versions.
- Esc stops the call on the server too.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a large MCP server | Some tools are missing | All are there |
| You, adding a brand new server | It does not connect | It works |
| You, with small servers | All tools are there | No change |

### Can a prompt do it?
No. The agent cannot see that tools are missing, and it cannot change how Orrery talks to a server.

### What it costs
Medium. Every page of tools is small and ships first. The change underneath is larger.
- The official library may add to the size and the start time of Orrery. Measure it before the switch.
- A server that works today could behave differently, so old and new servers are tested side by side.

## The fix in an error works, and Enter runs it

Some errors name a command that does not exist, or the wrong file. Each will give a fix that works, and in the terminal Enter runs it.

### The problem
- Two errors send you to orrery config doctor, which does not exist.
- A provider you have not installed is called no provider at all.
- A model your provider refuses gives no word on which file set it.

### With it
- This provider is not installed. Enter installs it and sets it up. Esc closes.
- The command stands above. One press runs that one, never more.
- A settings error names the file and the line.

### What changes on screen
- You typed orrery --provider ollama:qwen3-coder, your first start

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on your first day | Guess what to do | Press Enter |
| You, on another provider than your team | Get an error about a model | See the file that set it, and the way out |
| A script or an agent | Reads a sentence | Gets the fix as data |

## After your comments, see everything the agent changed

You send five comments, and the agent also touches three files you did not mention. Review shows only what changed since you sent them, so nothing slips by.

### The problem
- The threads tell you what happened at your five places, not what else moved.
- Review compares with the last commit: old and new work are mixed.
- Once the agent commits, Review shows nothing at all.

### With it
- Review gets one more choice: "Since your comments, 14:10".
- The files you commented on come first, then "Also changed: 3 files".
- Nothing to tick: Send all sets the moment by itself.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after a round of comments | Read twelve files again, or trust it | Read what is new |
| You, with two agents in one folder | Mixed | Still mixed, and it says so |
| Your agent | – | Can ask for the same diff |

## A session on another machine keeps Changes and Review

Start an agent on your server, and its session has no Files, Changes or Review, and no choice of branch. It gets the same buttons and choices as on this computer.

### The problem
- The buttons are missing, and nothing says why. You read diffs in the terminal instead.
- New session offers no branch and no worktree there, so two agents share one checkout.
- Found by reading the code. Nobody has tried it yet, so the first step is to look.

### With it
- Files, Changes, Review, Pull requests, Worktrees and Git graph are there, as here.
- Next, New session lists the branches of that machine and makes the worktree there.
- An older Orrery on that machine says "update it there", with the command.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a server | An agent, and no way to see its work | The same views as here |
| You, with two agents there | One checkout for both | A worktree for each |
| You, with this computer only | Works | No change |

## When memory runs short, stop the finished agents

Ten finished sessions fill your laptop's memory, and you close one you still needed. Orrery asks when memory runs short, stops them on your yes, and Continue brings each back.

### The problem
- A finished agent keeps its memory as long as its session is open.
- Performance shows it when you open it, but not since when each is done, and has no Stop.
- So you close sessions you wanted to keep.

### With it
- The footer says "Memory is nearly full. 10 finished sessions hold 4.1 GB", with Stop them and Not now.
- Show opens the list: name, done since, memory, a tick for each.
- A stopped one keeps its place. Continue opens its conversation again.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with 16 GB and twelve sessions | A slow computer, and guessing | One press |
| Your agent at work, or waiting | – | Never on the list |
| Agents that never say they are done | – | Named, without a tick |

## New session runs any agent command you type

A new agent comes out, and New session has no card for it until somebody writes an extension. Type its command once, and it gets a card, a mark and Continue.

### The problem
- New coding agents come out all the time. You wait for us, or run it in a plain shell.
- In a shell the app gives it no mark, no first prompt and no Continue.
- Our docs promise "Other command…", and it is not there.

### With it
- The last card under Run is Another agent. It asks for a name and a command.
- If you know it, add the words that continue its last conversation.
- The card stays. Remove it in Add-ons, or share it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, trying an agent on its first day | A plain shell | A session like all others |
| You, with your own script around an agent | An alias the app does not know | A card with your name for it |
| Your agent | – | Can add the card for you |

## One list of what you allowed and forbade

An always or a never you answered holds until the session ends, and nothing shows it or takes it back. One list shows every rule and how long it holds, and changes it.

### The problem
- You press d on the wrong question. The agent is refused all session, and no key undoes it.
- You allow the same test command every morning.
- You type "no push", and an hour later the agent has forgotten it.

### With it
- /permissions lists each rule: what, from where, and this session or always.
- Enter takes an answer back, or keeps it for good in your own settings.
- The last row adds a limit for this session: write only in one folder, or no push.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after a wrong key | Restart orrery | Take it back |
| You, every morning | Allow it again | Keep it once |
| You, leaving the agent alone | Hope it remembers "no push" | It is refused, for helpers too |
| Your agent | – | Can read the list, never change it |

## New session starts in the project of its folder

You press + in your payments folder, and New session starts in your home folder. With this it starts where the other sessions of payments work.

### The problem
- You type or pick the same directory for every session of a project.
- Miss it once, and the agent opens in your home folder, without your code.
- **Shell in ~** starts at home too, whatever folder is in front.

### With it
- Press + in payments: **Directory** already says ~/code/payments, and **Branch** lists its branches.
- A folder whose sessions work in several projects offers each one. Yours is one press away.
- The caret says **Shell in payments**.

### What changes on screen
- You press + in payments

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, several times a day | Pick the directory each time | It is there |
| You, with an empty folder | Home | Home, as today |

## Say what you want first, and the agent starts with it

In New session, what you came to say is the last field, and after Create a second question asks whether to send it. With this you write it first, and the agent begins with it.

### The problem
- You press Create, wait up to ten seconds, then a dialog asks to send the words you just typed.
- Look away in between, and the agent sits there with nothing to do.

### With it
- New session opens on **What should it do?**, with the cursor in it.
- Press Create: the agent opens and is already working on it.
- Empty, or started again later: it opens as today, and nothing is sent twice.

### What changes on screen
- New session opens on what you want

- Right after Create

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Fill the form, Create, wait, Send | Write, Create |
| You, with an agent that takes no first words | The Send question | The Send question, as today |
| You, on a ticket | Start in a new session, Create, Send | One Create |

## A new session takes its name from your first prompt

Three sessions in one project are called payments, payments 2 and payments 3. With this a session is named after what you asked.

### The problem
- A tab, Needs you and a notification say "payments 3 is done". You open it to remember what it was.
- To tell them apart you type a name each time, or you do not.

### With it
- You write "Refunds are rounded wrong for tax". The name fills in as **refunds-rounded-tax**.
- With a branch template such as fix/{name}, the branch takes it too.
- Type your own name and Orrery leaves it alone. Without a first prompt, the directory's name stays.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several sessions in one project | payments, payments 2, payments 3 | Three names that say the work |
| You, starting a shell or without a prompt | The directory's name | The same, as today |

## Finished sessions you have read leave Needs you

Needs you keeps every finished agent in its list, also the ones you read an hour ago. With this only what you have not seen yet stays there.

### The problem
- Eight agents finished, you read six. The bell still lists eight.
- **Next session that needs you** takes you round all eight again.
- The two you missed look exactly like the others.

### With it
- Open a finished session, and its row leaves the list. The green tick on its tab becomes a plain dot.
- A question stays until it is answered, seen or not.
- Not now? **Keep in Needs you** in the tab's menu puts it back.

### What changes on screen
- Eight agents finished, and you have read six

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with four agents or more | A list that only grows | A list you can empty |
| You, with an agent that only rings | Says it needs you when it is done | The same: Orrery cannot tell them apart |
| You, away for lunch | All finished ones look alike | What happened meanwhile, and only that |

## A shell beside the agent, in its folder, in one press

To run a test yourself next to an agent in a worktree, you fill New session and find its long path. With this one press opens a shell beside it, in the same place.

### The problem
- The agent works in payments-worktrees/fix-refunds. **Shell in ~** opens at home.
- **Split right** offers the sessions you have, or New session with no path in it.

### With it
- In a pane's … menu: **Shell here** and **New session here…**
- **Shell here** opens at once, beside the agent, in its folder and branch, on its computer.
- **New session here…** opens with the same place filled in, for a second agent on the same work.

### What changes on screen
- The menu of the agent’s pane

- Shell here: one press later, you run its tests

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, checking an agent's work | Copy path, New session, paste, split | One press |
| You, with an agent on a server | Fill machine and path by hand | The same press |
| You, deleting that agent and its worktree | Nothing in the way | Orrery names the shell still open there, and stops it with it |

## Fork a conversation into a tab beside it

Your agent knows the problem after an hour, and you want to try a second way without losing the first. With this you fork it: same conversation, two tabs, each goes its own way.

### The problem
- A new session knows nothing. You explain the hour again, or paste a summary.
- Forking inside the agent's own screen moves you to the copy, and the first one is out of sight.

### With it
- In the tab's menu: **Fork conversation**. A second tab opens beside it, **fix-refunds fork**, with everything said so far.
- Tick **In a new worktree** and the copy works on files of its own.
- The copy asks again for what you had allowed in the first.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, unsure between two ways | Choose one, or explain twice | Both, side by side |
| You, with a side question | Ask it in the middle of the work | Ask the copy, close it |

## Your agent reads what another session shows

The error stands in the session where your server runs, and you copy it over to the agent. With this you say "look at the api session", and it reads it.

### The problem
- An agent cannot see any session but its own. You are the clipboard between them.
- You copy forty lines, and the cause stood in line forty-one.

### With it
- "The api session shows an error, fix it": Orrery asks **Let fix-refunds read api?** Allow, and it does.
- It works for a shell, a server and any agent in a terminal. Orrery's own agent here has none.
- A wrong name is answered with the sessions there are. The one that was read shows **read by fix-refunds**.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a server in one session | Select, copy, switch, paste | Say its name |
| Extension authors | Know that a session runs, not what it shows | Read its lines |
| You, with a secret on a screen | It stays there | It stays there until you press Allow; then it goes to that agent's model |

## Each session gets a port of its own

Two agents start the same app, and the second one tests the server of the first. With this each session has its own port, and its header opens it.

### The problem
- Every worktree starts on port 3000, so one server fails or answers for the wrong code.
- You look for which of 3000, 3001 and 3002 belongs to which agent.

### With it
- Each session has ten ports that stay its own, for example 4120 to 4129.
- Your script says `next dev -p $ORRERY_PORT`, once, for every worktree.
- When something answers there, the session's header shows **:4120**. Press it, and the page opens beside it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with agents in worktrees of a web app | Agree on ports in each prompt | One line in your script, once |
| You, with one session | Port 3000 | Port 3000: nothing changes until a script uses it |

## Clear away the sessions whose work is merged

Finished sessions leave their worktrees on your disk, and you delete them one by one, if at all. With this one list shows what is merged, and one press clears it.

### The problem
- Deleting a session keeps its worktree unless you tick a box, each time.
- Twenty old worktrees with their build output fill a disk, and **N more** with names you forgot.
- You cannot tell which ones are safe to delete.

### With it
- In a folder's menu: **Clear merged sessions…** lists them, each with its branch and its size.
- Merged and clean ones are ticked. The others say "2 files not committed" or "a shell is open there".
- Press **Clear 7, free 18 GB**. The conversations stay with your agent.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with worktrees | One question for each session | One list, one press |
| You, with unfinished work | Git refuses, after the session stopped | It is not ticked, and says why |

## Give a file, a ticket or a picture to any agent

You found the file, the commit or the ticket, and now you copy, switch tabs, paste and explain. With this its menu gives it to the session you name.

### The problem
| You right-click | The menu offers |
|---|---|
| A file in Files | Open, rename, delete, copy the path |
| A commit in Git graph | Copy, branch, cherry-pick, revert, reset |
| A changed file in Changes or Review | Its diff, open, copy the path |
| A ticket in Backlog | Send, only to the session beside it |

### With it
- **Give to…** lists your sessions, the one beside you first, then **New session**.
- Pick **fix-refunds**: its tab opens, and the file stands in its input. You add your words and press Enter.
- **Add to comments** keeps it for later, to go with the rest.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several sessions | Copy, find the tab, paste | Two presses and your words |
| You, on the keyboard | Type @ and the path | The same, or the menu key |
| Extension authors | Build a send button, for one session | Say what a row is, and have the menu |

## The session list of a pane hides what does not fit

Press a pane's name with twenty sessions, and the list ends after about fifteen, without a scrollbar. With this it scrolls, and starts at the folder you are in.

### The problem
- Sessions past the edge are there, but cut off, and the wheel does nothing.
- The arrow keys walk on to rows you cannot see, and Enter opens one of them.

### With it
- The list scrolls, and the row you are on is always in view.
- The folder in front comes first, then the others.

### What changes on screen
- You press the name of the pane, with twenty sessions

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with more than about fifteen sessions | Type a name you must remember | Scroll, or use the arrows |
| You, with a few | All in view | No change, but your folder is first |

## Read a colleague's pull request here, and send your review

Pull requests shows the title, the checks and the description, but not the change. Read it file by file in the app, comment on lines, and send your whole review in one go.

### The problem
- "Review requested" lists what waits for you. To read one, you leave for your browser.
- There you have no project beside it and no agent to ask what a line does.
- Checking the branch out only to read it changes your folder.

### With it
- Press Changes on a GitHub pull request: its files open as in Review, and your folder stays untouched.
- Comment on lines, then press Approve, Ask for changes or Only comment. Only your press sends it, as one review.
- Or press Ask an agent: it gets the change and your comments, and answers to you, not in public.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with reviews waiting | A list here, the work elsewhere | Read, ask, answer in one place |
| Your colleague | Waits | Gets one review with every comment at its line |
| Your agent | Told the number, looks it up | Gets the change and your comments |

## A comment can be a question: answer, change nothing

You ask "why this library?", and the agent replaces the library. Mark a comment as a question, and the agent is told to answer it and change nothing for it.

### The problem
- Review sends "Please address each comment", so a question reads as an order.
- People write "THIS IS JUST A QUESTION. DO NOT EDIT CODE." in front of each one.
- In a list of five comments, two are often questions, and one sentence cannot cover both.

### With it
- Each comment has Change or Question. End it with a question mark, and Question is chosen.
- Questions go in a part of their own: "Answer these, change nothing for them".
- A polite order ends in a question mark too: one press in the box turns it back.

### What changes on screen
- Review of the session checkout-fix

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reading code you did not write | Ask, and lose the code you asked about | Ask as often as you like |
| You, sending five comments | Fear that a doubt becomes a change | Mix both in one Send |
| Your agent, of any maker | Has to guess what you want | Is told for each comment |

## Write the new lines yourself, inside a comment

You know the right words, and describe them to the agent instead of typing them. Drag over the lines, rewrite them inside the comment, and the agent gets exactly that.

### The problem
- A better name or message is five words to type, and thirty to explain.
- Type it in the file yourself, and the agent does not know. It may write over it.

### With it
- Drag over lines 40 to 47 and press Comment. Press Write the lines, and they stand in the box.
- Change them. The comment shows old and new, and the agent gets both, word for word.
- Later an agent can offer lines the same way in its answer, and you press Apply.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, who know the right words | Explain them | Type them where they belong |
| Your agent | Reads a wish and guesses | Gets the exact lines, and why |

## Browser counts the errors of your page, and sends them

The button does nothing, and the reason hides in developer tools that Browser does not have. For pages of this computer its bar now counts the errors, and one press sends them.

### The problem
- To find the error you open the same page in another browser, and do every click again.
- Then you copy it into the chat, without the click that caused it.
- Often you never look, and tell the agent only "it does not work".

### With it
- "2 errors" stands beside the address. Press it: the message, the request that failed, what you had clicked.
- Press Send, or Add to comments. The agent gets the file and line when the page gives them.
- Later, a comment you write on that page takes its errors along by itself.

### What changes on screen
- Your page in Browser: the pay button does nothing

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, trying the page | See nothing happen | See "2 errors" at once |
| You, who never open developer tools | Cannot help the agent | One press |
| Your agent | Guesses from "it does not work" | Reads the message, the request, the click |

## See your page at phone and tablet width

Browser is as wide as its pane, so your page always shows at a width nobody uses. Pick Phone or Tablet above it, or type a number, and it stands at that width.

### The problem
- Beside a session your page gets half a window: neither the phone nor the screen of your users.
- You drag the edge of the pane and guess. That also squeezes the session.
- You could ask the agent to resize its own browser. That costs a turn, and you do not see it.

### With it
- Press Width: Fill, Phone, Tablet, or a number you type. The page stands in the middle of the pane.
- A width that does not fit is grey, and says how much room it needs: "Tablet needs 820".
- A comment keeps the width: "at phone width, the menu covers Pay".

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, building a page | Find the broken phone view after the release | Look at it after each change |
| Your agent | Reads "it looks wrong on my phone" | Gets the width with the comment |

## An extension marks lines, and every view shows them

Your language server finds an error, and Review shows that line as fine. Let any extension mark a line once, and Files, Changes and Review all show it, ready to send to the agent.

### The problem
| What knows about the line | Where you see it |
|---|---|
| Your language server | Only in its own editor, for the file open there |
| A test that failed | In the terminal, as text |
| A check of your pull request | On a page in your browser |

### With it
- A red mark stands at the line in every view. Point at it: what is wrong, and who says it.
- Above a change: "3 marks in what the agent changed". Press it to go from one to the next.
- Press Send on one mark, or on all three. They go to the agent with your comments.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reviewing a change | Hold three screens in your head | See it where you read |
| You, writing an extension | Draw a view of your own to show one line | One call: file, line, words, how bad |
| Your agent | Is told what failed | Can read the marks and put its own |

## A changed picture shows before and after

The agent redraws an icon, and Changes says "Binary file: no preview". See the old and the new picture side by side, or pull a line across them to find what moved.

### The problem
- A picture in a change is a name and nothing else, in Changes and in Review.
- An SVG is worse: three hundred changed numbers, and you cannot see the drawing.
- So you open the new one in Files, and try to remember the old one.

### With it
- Before and After stand side by side, with size and weight: "64 × 64, 3 KB → 128 × 128, 9 KB".
- Press Over: one lies on the other, and you pull the line across to see what moved.
- An SVG has Picture and Text. A new picture shows alone, a deleted one says so.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reviewing icons, logos, drawings | Accept them unseen | See both in one look |
| You, with pictures of screens as tests | Open two files elsewhere | Pull the line to the place that differs |

## Every diff has the same keys, layouts and comments

One view jumps from change to change, another takes comments, a third does neither. One diff in all of them, where one key goes to the next change and another comments on it.

### The problem
| View | Next change by key | Side by side | Comment on a line |
|---|---|---|---|
| Files | Yes | No | In the file, not in its changes |
| Changes | No | Yes | No |
| Review | No | Yes | Only with the mouse |
| Git graph | No | Yes | No |

### With it
- F7 goes to the next change, and at the end of a file into the next file. Shift+F7 goes back.
- C comments on the change you are at, Enter keeps it, Ctrl+Enter sends all. No mouse needed.
- A commit in Git graph takes comments too: agents commit, and you review afterwards.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reviewing from the keyboard | Arrows go by file, the rest needs the mouse | Read forty changes without leaving the keys |
| You, reading what was committed at night | Look, and describe it elsewhere | Comment on the commit itself |
| You, writing an extension | Set colours, keys and comments yourself | Hand over two texts, get all of it |

## A page on your computer refreshes when the agent writes it

Your agent writes a page on your computer, and Browser shows the old one until you press Reload. It refreshes by itself, and keeps the place where you were.

### The problem
- You judge the old version, and tell the agent that nothing changed.
- Agents now answer with pages: a report, a drawing, a mock-up. No server refreshes those.

### With it
- The agent saves the page or its style, and the pane shows the new one, at the same place.
- You are typing on the page? It waits, and the bar says "Newer version · Reload".
- It works for one file or a folder, with nothing to install or start.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, looking at a drawing the agent makes | Press Reload after each answer | Watch it change |
| Your agent | Has to remember to reload the page | Only saves the file |

## A long message wraps, and you can edit all of it

Type past the edge of the input, and the start of your line disappears: only its end shows. It will wrap, and the arrows reach every word.

### The problem
- At 80 columns you see the last 70 characters or so. You send the rest unread.
- With a large paste in it, or above the sixth line, the cursor on screen is not where you type.
- **ctrl u** clears the line in a shell. Here it clears the whole message.

### With it
- The box grows with your message, up to a third of the window, then scrolls with the cursor.
- **↑** and **↓** move between the rows you see. From the first row, **↑** still brings back earlier messages.
- **ctrl u** clears to the start of the line, and **ctrl y** puts it back.

### What changes on screen
- Your next message, four sentences long

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, who explain a task in five sentences | See the end of the last one | Reread it all before Enter |
| You, in a narrow split window | See thirty characters | See the message on more rows |

## Type @ to find a file, an issue or an earlier session

You know the file but not its path, so you leave, search and type it. Type @ and three letters, pick it from a list, and go on writing.

### The problem
- The input completes commands only. A path you half remember sends the agent searching, sometimes to the wrong file.
- An issue or a wiki page lives elsewhere. You open it, copy the text, and paste it here.
- The list of earlier sessions shows thirty and cannot be filtered.

### With it
- **@log** shows login.py, logs/ and other matches, the last touched on top. Enter puts the path in.
- An extension adds what it knows: the same list finds issues, pull requests or pages of your wiki.
- Sessions and models use the same list: type to filter, with a few lines of each beside it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, many times a day | Type paths from memory | Three letters and Enter |
| You, who make an extension | Cannot help while somebody types | Give a name, a search, and what a pick adds |
| Your agent | Guesses which file you meant | Gets the exact one |

### Can a prompt do it?
Partly. An agent finds a file from a rough name, after a search you wait for. It cannot complete what you are typing.

### What it costs
Medium. The list is already drawn and nothing fills it yet.
- A large repository needs an index that follows changes and respects ignored files. Its cost is not measured.
- What an extension returns is text from outside: it goes in as an attachment, never as your words.

## A finished turn folds its steps into one row

After forty steps, your question and its answer are eighty rows apart. When the turn ends, the steps fold into one row, and one key opens them.

### The problem
- Each step takes its row and an empty one. Pages of **read** and **grep** stand between you and the result.
- An edit looks like a read, so you search for what changed by eye. Only a failed step is marked.

### With it
- While the agent works, you see every step, as today.
- Then one row: **43 steps · 12 files read · 3 edited · 1 failed**. The answer stands under it.
- **ctrl o** or a click opens it. A step that failed or was refused stays outside.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, coming back after a long turn | Scroll through pages of steps | Question, one row, answer |
| You, who want every step | See them all | Keep them open with one setting |

### Can a prompt do it?
No. An agent decides what it writes, not how its steps are drawn.

### What it costs
Small. Every step can fold today. The total is counted already, how many were read or edited is not.
- What the agent wrote between two steps folds too. Its last text never does.

## See what an edit changed without opening it, and read it easily

An edit is a file name in a row. Open it, and each changed line is plain red or green. The row will show its size, and the lines their language colours.

### The problem
- You cannot tell an edit of one letter from one of ninety lines before you open it.
- When one word of a line changed, you compare two full lines to find it.
- On a window of 200 columns, old and new still stand one under the other.

### With it
- The row says **edit login.py +3 −1**.
- Opened, the code keeps the colours of its language, and the changed words stand out in each line.
- From about 140 columns, old and new stand side by side. Without colour, + and − stay.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, watching the agent work | Open each edit to judge it | See which ones deserve a look |
| You, reading a change | Hunt for the changed word | Find it marked |

## The terminal’s tab says what Orrery is doing now

You start a long turn, and the tab of your terminal still says done, from the turn before. It will say working, asks you or done, with the task.

### The problem
- The title changes only when a turn ends. The next one runs under the old word.
- With four terminals open, a bell says that one waits for you. You click through them to find which.

### With it
- The tab reads **fix the login · working**, then **? asks you**, then **✓ done**.
- Where the terminal can show it, a ring turns on the tab and in the taskbar while the agent works.
- When you quit, the title and the ring go away.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several terminals open | Click through them | See which one needs you |
| You, in another program | Come back to look | See it in the taskbar |

## Tabs and colours in output look as in your terminal

Go code loses its indentation, columns fall apart, and a coloured line shows as �[31m. Tabs and colours will look as they do in your terminal.

### The problem
- A tab is drawn as one space. Every Go file and Makefile looks nearly flat, in answers and in changes.
- A program that prints colours leaves their codes in the text you read.

### With it
- Code indents by four, and a table made with tabs keeps its columns.
- **!git log --color** shows its colours, in the ones of your theme. Without colour, the codes are gone.
- All other codes stay harmless marks, as today.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, who write Go or Makefiles | Read code without its shape | Read it as in your editor |
| You, running a command with ! | See codes between the words | See colours |

## Paste a screenshot into your message in the terminal

Your page looks broken, and in the terminal you can only describe it in words. Paste the screenshot, and it goes with your message.

### The problem
- The input takes text only. Naming the file does not help: the agent reads files as text.
- The way round is to quit and start a run with the picture named on the command line.

### With it
- **ctrl v**, on Windows **alt v**, puts **[image 1 · 240 KB]** in your message, where the cursor is.
- **←** steps onto it, **delete** takes it out.
- A picture you drop on the window works too. If the model cannot see, you know before you send.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, fixing how a page looks | Describe it | Show it |
| You, over ssh | Describe it | Give the path of a picture on that computer |

## Drag to select and copy, click to move the cursor

Drag over an answer and nothing happens, because Orrery holds the mouse. Dragging will select the text and copy it, as in every terminal.

### The problem
- Copying needs shift and a drag, which you must have read about.
- That selection takes everything on the row: borders, line marks, the panel beside it.
- To fix a word in your message, you walk there with the arrows.

### With it
- Drag, let go: **copied 3 lines**, the text only. A double click takes a word, a triple one the line.
- The view scrolls when you drag past its edge.
- A click in your message puts the cursor there. A setting returns the mouse to your terminal.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, copying an error | Get borders with it | Get the error |
| You, new to Orrery | Think copying is broken | Copy at once |

### Can a prompt do it?
No. An agent has no part in your mouse.

### What it costs
Medium. The mouse is read already, for the wheel and folding. A selection is new.
- Over ssh or in tmux some terminals refuse the clipboard, so the message must say how it copied.

## Change any key, and see every key behind ?

ctrl k opens a palette where your shell deletes to the end of the line, and no setting changes it. Change any key in your settings, and **?** shows the new one.

### The problem
- Settings change the keys of extensions, never those of the screen itself.
- The help behind **?** lists 13 keys. The docs list about twice as many.

### With it
- In your settings, one line gives the palette another key. The footer, **?** and the messages show it.
- **?** lists every key there is, since it is made from the same table.
- Two actions on one key: Orrery names both at the start.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with twenty years of shell habits | Open a palette by accident | Keep your keys |
| You, new here | Miss half of the keys | Find them all behind **?** |

## Make your own colours, and Orrery remembers your choice

Pick a theme, and the next session starts in the old one. There are four, and none is yours. Your choice stays, and a small file makes a new one.

### The problem
- The picker says **theme set to paper**, and tomorrow the dark one is back.
- Your editor and your shell share their colours. Orrery stands out beside them.

### With it
- What you pick is kept, in your settings, where you can also write it by hand.
- A theme is a file with the few colours you change. Save it, and the screen follows.
- An extension can bring themes. The picker lists them all, with a preview as you move.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on a light terminal | Pick it again each morning | Pick it once |
| You, who care about colours | Take one of four | Match your editor |
| You, who make themes | Have no way to share one | Publish it like an extension |

## In a long conversation, always know where you are

Scroll up in a long session, and you no longer know which question you read the answer to. It stays on the top row, and one key goes to the one before.

### The problem
- Going back three questions means paging and guessing.
- **shift ↑** picks your last question, but the screen does not move to it.
- After a coffee, nothing shows where you stopped reading.

### With it
- While you scroll, the top row says **› why does the login fail on Safari?** Click it to go there.
- **shift ↑** and **shift ↓** go from question to question, and the screen follows.
- A thin line, **new since 14:20**, stands where you left the window.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in the third hour of a session | Page up and look for the start | Go question by question |
| You, back from a meeting | Read again from the middle | Start at the line |

## Say it now or when the turn is done, and change what waits

"Then update the docs too", typed while the agent works, lands in the middle of its task. Enter still says it now. Tab keeps it for after.

### The problem
- What you type goes into the next step at once. The agent may leave what it was doing.
- So you keep the thought in your head, or in a note, until the turn ends.
- A command that waits can be seen, but not changed or taken back alone.

### With it
- **enter** now · **tab** after, says the line under the input while the agent works.
- What waits stands above the input: **after this: then update the docs**.
- **↑** from an empty input steps onto it: **e** changes it, **x** drops it.

### What changes on screen
- While the agent works

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, thinking ahead while it works | Interrupt, or wait | Line up the next two things |
| Your agent | Gets a new task in the middle | Finishes one, then starts the next |

## In a very long turn, the last steps open again

After a turn of more than 64 parts, ctrl o and a click do nothing on its last steps, and their output stays hidden. Every step will open.

### The problem
- The longest turns are the ones you check, and their last steps are the ones that matter.
- Nothing says why the key does nothing.

### With it
- **ctrl o** opens the last step, however many came before it.
- A click opens any step, and a second one folds it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after a long run | Press the key and see nothing | Read what the last command printed |

## The keys shown on the screen do what they say

After a large paste the input says ctrl o view, and another block opens instead. A chosen message offers f fork, and f does nothing. Both will be true.

### The problem
- You want to check what you pasted, and the old output of a command opens above.
- You press **f** to start again from an earlier message. Nothing happens, and nothing says why.

### With it
- With a paste in the message, **ctrl o** opens the pasted text, and closes it again.
- **f fork** is gone from the row until it works.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, pasting a log | Send it unseen | Look before you send |
| You, going back to a message | Press a dead key | See the keys that work |

## The agent can search the web, with any model

Your agent cannot look for a page: at best it opens an address it was given. With this it searches the web itself, with a service you name once.

### The problem
- You ask why the build broke after an update, and it guesses, or asks you for a link.
- Today you must find a search service and connect it yourself before the agent finds anything.

### With it
- You ask about the error, and read: searched "build error 4.2 windows" · 8 results · opened 2.
- The first time, Orrery names two services, one of them without a key, and keeps your choice.
- Each search asks for permission and is kept on record, like every other tool.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a problem newer than the model | You search in a browser and paste links | The agent finds the pages and shows which it read |
| You, with a model on your own computer | No search at all | The service you named once works with every model |

## After a summary, the agent can still look up what was said

A long conversation gets shortened, and what the summary left out is gone for the agent. With this it searches its own earlier conversation and finds your exact words again.

### The problem
- Early you say "never touch the old prices table". Three hours later the summary no longer has it.
- Every word is still saved on your computer, and you can read it. Only the agent cannot.

### With it
- It looks by itself, and you read: looked up "prices table" in this conversation · 2 places.
- The summary ends with what it left out, so the agent knows there is something to look for.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in a session of a whole day | You repeat your rules after each summary | The agent finds them when it needs them |
| You, coming back after a week | It answers from a page of summary | It opens the part you ask about |

## Choose how hard the model thinks, in the model list

You want it quick for a rename and careful for a hard bug, but that is set in a file, or once at the start. With this you choose it where you choose the model.

### The problem
- The setting counts for every message of the conversation, small or hard.
- The model list was drawn with a row for it, and the row never appears.

### With it
- Open the model list and press the arrows on the row: effort low · medium · high.
- It counts from your next message. If that makes the model read everything again, the row says so.
- A model without levels shows no row, instead of a setting that does nothing.

### What changes on screen
- The model list

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, changing between small and hard jobs | You edit a file, or leave it on one level all day | Two keys, in the middle of a conversation |
| You, with a model that ignores the setting | You set it, and nothing says it has no effect | The row is not there |

## Read what the model was sent, and take a part out

The context screen says how much fills the model's memory, but not which message does. With this you open the biggest pieces, read them, and take out the log you pasted an hour ago.

### The problem
- A long log you pasted is sent again with every message, until the conversation is shortened.
- When an answer is strange, no screen shows you the messages as the model got them.

### With it
- The biggest pieces stand under the chart: pasted log · 31k · 2 hours ago. Enter reads it, x takes it out.
- The model gets one line in its place: a log was here, removed by you. x again brings it back.
- The line says the price first: what follows is read again once, at full price.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, three hours into a session | You shorten everything to lose one log | One key removes just that |
| You, shaping your own agent | You leave the conversation and run a command to read them | You read them in place, as the model gets them |

## Your local model gets ready while you type

The first answer of a local model is slow: it loads, then reads all instructions. With this both happen while you write your first message.

### The problem
- You press Enter and look at a still screen, each morning and after each long break.
- Nothing is wrong, but it looks stuck, and no word says what it waits for.

### With it
- With your first letters the line under the input says: getting ready, then: ready.
- You press Enter, and only your own words are left to read.
- It happens only with a model on your own computer: it costs power and memory, no money.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a model on your own computer | The first answer starts late, every time it was asleep | It starts sooner, because the waiting began with your first letter |

## After an edit, the agent sees the errors it just made

The agent changes a function, and learns only at the next test run that three callers broke. With this, and a checker for your language, the new errors come back with the edit.

### The problem
- You can install a checker for your language, but the agent must think of asking it, file by file.
- You see the red lines in your editor before the agent knows about them.

### With it
- The card of an edit ends with: 2 new errors · cart page, line 40 · login, line 12.
- Only errors that this edit caused, never the forty that were there before.
- The checker still starts? The edit does not wait, and the errors come with the next step.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with the checker of your language installed | The agent says done, and the build fails | It repairs what it broke before it says done |

## The agent sees what you changed by hand, and keeps it

You fix a line yourself between two messages, and the agent goes on from its old copy. With this it hears of your change first, and cannot write over it unseen.

### The problem
- When it writes the whole file again, your line is gone.
- Nothing says so: the card of that change looks like any other.

### With it
- Your next message carries a line for the agent: you changed 2 files since: checkout.css, README.md.
- A write over text it has not seen is refused, with the reason. It reads again, then writes.
- You save nothing first and say nothing extra.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, fixing small things beside the agent | Your fix disappears, or you announce each one | The agent builds on it |
| You, with two of Orrery's agents in one folder | The second writes over the first | It stops, reads, and joins its change in |

## The model list shows price, size and what each model can do

The model list shows names only, so you compare prices in a browser. With this each line says what a model costs, how much it holds and what it can do.

### The problem
- The screen was drawn with these columns, and Orrery leaves most of them empty.
- Services with many models send price and size along. Orrery keeps only the name.
- Without a price, your spending limit does nothing.

### With it
- A line reads: the name · reads pictures · holds 200k · $3 in, $15 out.
- What nobody told Orrery shows a dash, never a guess.
- In a long session a line adds what changing now costs: reads 84k again, about $0.25.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, choosing among forty models | Forty names, and a price page in the browser | You see the cheap one that reads pictures |
| You, with a spending limit | It is silent for a model without a price | It holds, because the price came with the list |

## Rules your instructions file points to are read too

Many projects keep their rules in small files, and the main one only points to them. Orrery passes on the pointer, not the rules. With this the agent gets the rules.

### The problem
- The same project works in another agent. Here the agent breaks rules it was never shown.
- Your private notes for one project are not read either, so you repeat them.

### With it
- The context screen lists what was read: AGENTS.md · docs/style.md · api/rules.md.
- A pointer to a missing file is named there too, with the line it stands in.
- A pointer that leads out of the project is not followed, and is named as well.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in a project shared with other agents | You copy all rules into one long file | The files you have work as they are |

## A local model that reads pictures is given them

Your local model can read pictures, and Orrery refuses every one: "this model does not read images". With this it asks the model server what the model can do.

### The problem
- You attach a screenshot and are told to pick another model, though yours can see.
- The same answer comes for every model on your own computer, and for most servers you add by address.

### With it
- You attach it, and the model answers about the picture.
- A model that reads only text is refused as before.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a local model that sees | You describe the screenshot in words | You attach it |

## Commands that only look run without a question

Orrery asks before `git status`, as it asks before a delete. With this a command that only reads your project runs at once, and a question means something.

### The problem
- Agents look first, often with a command: a list, the status, the last changes. Each one is a question.
- Many harmless questions teach you to press yes.

### With it
- `git status`, `git diff`, `git log`, `ls` and `rg` run at once, in your project.
- A chain runs only when every part of it only looks.
- Outside the project, or when its git settings start a program, you are asked as today.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Everyone in the terminal, each session | Answers before the work starts | Answers when something changes |
| Who allows nothing on purpose | Asked for all | The same, with one line in the settings |
| A script with nobody there | Refused | Runs too, since nothing changes |
| Your organisation | Its list holds | No change |

## The question shows what will happen, and why

Orrery asks before a commit and does not say which files go in. With this the question holds the thing itself: the files, the change, the values, and the reason.

### The problem
| You are asked about | You see | You do not see |
|---|---|---|
| A commit | Its message | The files |
| A command | The line | Why the agent wants it |
| A tool of an MCP server, by a rule of yours | Its name | The values |
| Writing a file, by a rule of yours | The path | The change |

### With it
- `git commit -m "Fix rounding in totals"`, and under it `3 files: totals, tax and their test`.
- `tickets.save_comment: issue PAY-12, "Fixed, please check"`
- In the words of the agent: `why: the test needs a clean database`.

### What changes on screen
- It asks before a commit

- It asks before a tool of the ticket server

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, who must decide | Guess, or refuse and ask | Read two lines and know |
| A screen that draws questions | Has only words to draw | Draws the change it gets |
| Who allows everything | Not asked | No change |

## The agent sees which keys you have, not their values

To find a missing setting, the agent reads your file of keys and sends every value to the model. With this it sees their names, and the values stay here.

### The problem
- One look at a settings file puts your keys in the conversation, for good.
- Blocking the file is no answer: then the agent cannot see what is missing.

### With it
- It reads: `STRIPE_SECRET = (hidden, 32 characters)` and `DATABASE_URL is empty`.
- A program it starts still gets the real value.
- When a command prints a key as it is, the same words stand there instead.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with keys in the project | Trust the agent not to look | One look no longer sends them away |
| The agent | Reads all or nothing | Knows what is set and what is missing |
| Who writes an extension | Hides keys in its own code | Gets it for free |

## Paste an MCP server's address, sign in, and use it

Adding an MCP server means typing a name and a command, and signing in means leaving the session. With this you paste what its page gives you, and go on talking.

### The problem
- `/mcp add` takes a command. Most servers today give you a web address.
- When a server wants a sign-in, the agent’s call fails and names a command for another terminal.

### With it
- Paste an address, a command, or the block of settings from its page.
- `tickets wants you to sign in. Press Enter to open your browser.`
- The call that waited goes on by itself.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a server you just found | Edit a file by hand, open a terminal | Paste, sign in, go on |
| The agent, in the middle of work | Gets an error | Waits, then has its answer |
| A project that brings its servers | Works as today | No change |

## A guard can ask you instead of refusing

A guard you install can only let a call pass or refuse it, so the unclear ones are refused. With this it can put the question to you, with its reason.

### The problem
- A rule such as "no large changes on Friday" is right most of the time, not always.
- When it refuses, the agent looks for another way, and you learn of it later.

### With it
- `friday-guard: 42 files change, and it is Friday. Allow?`
- In code: `return { ask: "42 files change, and it is Friday" }`
- Where nobody can answer, it refuses with the same reason.

### Who it touches
| Who | Today | With it |
|---|---|---|
| Who writes a guard | Chooses too strict or too soft | Asks in the unclear case |
| You | Find work refused | Decide, and know who asks |
| Your refusals in the settings | Always hold | No change |

## Shift+Tab switches between look only, ask and go on

In the terminal you choose once, at the start, how much Orrery asks. With this Shift+Tab changes it in the middle of the work, and the bottom line says which one is on.

### The problem
- You trust the plan now and want it to go on. That takes a settings file or a new start.
- Shift+Tab answers today: `only default is wired in this harness`.
- In an editor the same choice is a menu, for the same agent.

### With it
- `look only`: it reads and plans, and changes nothing.
- `ask`: as today. `go on`: no questions. Refusals hold, and a list of commands you wrote stays closed.
- It counts from the next step, also while the agent works.

### What changes on screen
- Shift+Tab, while the agent works

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in the terminal | Edit a file or start again | Press two keys |
| Who works in an editor | Has the menu | Gets look only too |
| Helpers sent to study a project | Stop and ask | Can be look only, and never wait |
| Your organisation | Sets the most it allows | No change |

## A web page is asked for, not refused

You install the web tool, give the agent a link, and it is refused until you edit a settings file. With this Orrery asks for that site once, and the agent goes on.

### The problem
- The first page fails, and the message holds a line to copy into a file.
- To be asked at all, you must write a rule first.

### With it
- `web.fetch wants to read docs.example.com/timeouts. Allow?`
- Always means this site, in this project, for this session.
- Where nobody can answer, it is refused with the line for the file, as today.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a link in your prompt | Stop, edit a file, ask again | Press one key |
| Who installed no web tool | No question | No change |
| Your organisation | Its sites hold | No change |

## A helper's question names the wrong tool

A helper asks to run a command, and the title of the question names what your main agent is doing. With this the title names the helper and what it wants.

### The problem
- `Allow builtin.read?` stands over the command of a helper.
- When your main agent has finished, the title is only `Allow this?`.

### With it
- `reviewer-1 wants to run a command`, with that command under it.
- With several helpers, each question says whose it is.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with helpers at work | Read two things that do not fit | Know who asks for what |
| You, with one agent | Right title | No change |

## Allow always also answers the same questions already waiting

Three helpers ask for the same command, you answer the first with always, and the other two still ask. With this one answer settles all that it covers.

### The problem
- Always is only looked up before a question is asked, never for those that wait.
- The next question looks the same, so you wonder whether your answer was kept.

### With it
- You press `a` once, and the waiting ones close with it.
- `Allowed, also for 2 that waited.`
- Deny always works the same way.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several helpers | Answer the same thing three times | Answer once |
| A helper far back in the line | May be refused before you reach it | Goes on at once |
| Who works with one agent | One question at a time | No change |

## One backlog for the project, in every worktree

Your agent adds a ticket in its worktree, and you never see it, because each worktree keeps a list of its own. With this a project has one list, the same in all its worktrees.

### The problem
- Three agents in three worktrees of payments work from three different lists.
- A ticket you moved to Done in one still says Doing in the others.
- Where git ignores the list, deleting a worktree deletes its tickets without a word.

### With it
- Open Backlog from any session of payments, in any worktree: the same tickets.
- A ticket an agent adds in its worktree shows in yours within a moment.
- Lists that differ today are joined once, and every ticket stays.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with agents in worktrees | One list per worktree | One list per project |
| Your agents | Do not see each other's tickets | Read and add to the same list |
| You, writing an extension | Work out the project by yourself | Ask the app for it |

## Views come back as you left them

Switch from dark to light, or update an extension, and its view starts anew: your search, the open commit, a ticket half written. With this they come back as you left them.

### The problem
- An update does this to the view of its extension. A new theme does it to all of them.
- Only Browser remembers its page. Search, Git graph and Worktrees remember nothing.
- A ticket or a comment you were writing is gone, and nothing says so.

### With it
- After a change of theme, Search still holds its words, and Git graph its open commit.
- The ticket you were writing is still in its field.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in the middle of a search | Type and scroll again | Go on where you were |
| You, writing a ticket or a comment | Start over | Go on with the next word |
| You, writing an extension | Save and restore each value yourself | Name a value as kept, and it is |

## An extension opens its own kind of file from Files

Press a drawing, a PDF or a notebook in Files, and you read "no preview" or raw text. With this an extension says which files it opens, and a press in Files opens them there.

### The problem
- Files knows two special cases, pictures and Markdown. Everything else is text, or nothing.
- Someone who builds a viewer has no way into Files. You open their view and pick the file again.

### With it
- Install an extension for tables, press a price list in Files, and read rows and columns.
- A menu above the file changes between "Table" and "Text", and remembers what you chose.
- A viewer that is slow or fails never stands in the way: Text is one press away.

### What changes on screen
- A price list, pressed in Files

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with more than code in a project | Another app for each kind of file | All of them in one tab |
| You, writing an extension | A view apart, with its own way to pick files | One line: which files it opens |
| Your agent | Opens a file, and you see raw text | Opens it as you would |

## Backlog is a board where you drag tickets

Backlog shows To do, Doing or Done, never two at once, so you do not see what waits beside what runs. With this all three stand side by side, and you drag a ticket across.

### The problem
- A tab says "Doing 4", but to see which four you leave To do.
- Moving a ticket is a menu or a key, one ticket at a time.
- What comes next is only the order in a file. You cannot change it by hand.

### With it
- In a wide window Backlog has three columns. In a narrow one it stays as it is today.
- Drag a ticket to Doing, or up: the top one is next, for you and for your agents.
- When an agent moves a ticket, you see it slide to its new column.

### What changes on screen
- Backlog of the folder payments

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, planning the day | Three lists, one at a time | The whole board at a glance |
| Your agent | Moves a ticket nobody sees move | Moves it before your eyes |
| You, writing an extension | No columns, no dragging | A board from your own things |

## A ticket shows its session, and a session its ticket

You start an agent from a ticket, and the two forget each other: Doing only means "sent". With this the ticket shows its session and what it does now, and one press goes there.

### The problem
- Six tickets are in Doing. Which agent has which, and which has none any more?
- Five tabs are open, and you no longer know what each was for.

### With it
- The ticket reads "payments 2 · working", then "needs you". Press it, and that session opens.
- The session's header has the ticket's title. Press it, and the ticket opens.
- When the session is gone, the ticket says "nobody works on this" and offers Start.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several agents | Remember who does what | Read it on the ticket |
| Your agent | Got a text once | Knows its ticket, and can close it |
| You, writing an extension | Start a session and lose sight of it | Your thing and its session stay tied |

## Git graph shows commits a reset left behind

An agent cleans up a branch, and three commits are gone from the graph. Git still has them for weeks. With this Git graph shows them in grey, and one press keeps them.

### The problem
- Nothing tells you that commits left a branch. You find out when you miss them.
- To get them back you look up a command, and read codes to find the right one.

### With it
- A grey row reads "left behind by a reset, 14:02, in payments-fix".
- Press Keep as a branch: a new branch holds those commits, and nothing else moves.
- Work that was never committed is not there, and Git graph says so.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, after an agent tidied up | Commits are gone without a word | See them, and keep them |
| You, after a reset of your own | Search the web for the way back | One press |
| Your agent | Has to know that git kept them | Asks Git graph what was left behind |

## Worktrees says what each one takes on your disk

Ten worktrees can hold tens of gigabytes of packages and builds, and you learn it when the disk is full. With this Worktrees shows each one's size, and frees what can be made again.

### The problem
- The code itself is small. Installed packages and build output are the weight, once per worktree.
- You find them with a command, in folders you forgot you had.
- Deleting the whole worktree is too much while you still work on its branch.

### With it
- Each row reads "payments-fix · 4.1 GB · 3.8 GB can be made again · last commit 12 days ago".
- Press Free 3.8 GB: those folders go, and your code, branch and changes stay.
- It is not offered while a session works there.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with many worktrees | A full disk, then an hour of cleaning | One look, one press |
| Your agent, starting there again | Everything is ready | Installs and builds once more |
| You, writing an extension | Walk through folders yourself | Ask the app how large a folder is |

## Go to finds tickets, branches and pull requests

Go to finds sessions, files and commands, but not the ticket you wrote yesterday. With this every extension answers too, and one key finds whatever the app holds.

### The problem
- For a ticket you open Backlog, for a branch Git graph, for a pull request a third view.
- An extension you install adds a view, and nothing it holds can be found.

### With it
- Type "refund": the session, the ticket "Refund fails twice", the branch and the pull request, in groups.
- Enter opens each where it lives.
- Agents ask the same question, and get the same answers.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, looking for something by name | Remember which view has it | One key, some letters |
| Your agent | Asks each extension in its own way | Asks once |
| You, writing an extension | Your things are hidden in your view | They turn up in Go to |

## Switching dark or light keeps what you typed in Files

You type in Files, the app changes from dark to light, and the text you did not save is gone. With this the colours change, and your text stays.

### The problem
- Press the sun or the moon on top, and every view loads again. Files forgets what you typed.
- Let the app follow your computer's theme, and it happens by itself every evening.
- All you read is "Unsaved edits dropped", when it is too late.

### With it
- Change the theme in the middle of a word: your text is there, and the tab still says unsaved.
- An update of Files keeps your text too, since it loads the view in the same way.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, typing in Files | Lose all you did not save | Go on typing |
| You, with a theme that follows the day | Lose it without touching a thing | See only the colours change |

## An agent you wrote runs from your shell, by its name

You wrote a reviewer, and it answers only inside a session. With this `orrery run reviewer` starts it from your shell, a script or a hook, with its own model, tools and rights.

### The problem
- In a session you type `/reviewer`. In a script the same words go to the model as text.
- So the reviewer in CI is a copy of the text plus its options, and the copy gets old.

### With it
- `orrery run reviewer -p "Look at what I am about to commit"` prints its answer.
- A name it does not know: the error lists the agents of the project and yours.
- It never gets more rights than the file says, nor more than your own rules.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, before a commit | Open Orrery and type `/reviewer` | One line, also as a git hook |
| CI | A copied prompt and five options | The agent of the project |
| Another maker's agent | Cannot start it by name | Runs it as a command |

## Scripts come back to a conversation by name, or start from it

A script that wants to go on with yesterday's conversation has to find and store its long id. With this it says a name, and can also start many runs from one prepared conversation.

### The problem
- The second push to a pull request starts from nothing, and the agent reads the project again.
- To go on, your script cuts the id out of a printed sentence and keeps it somewhere.
- Ten questions about one project mean that the project is studied ten times.

### With it
- `orrery run --in pr-412 -p "What changed since?"` goes on there, or begins it the first time.
- `orrery run --from studied -p "…"` starts from that point and leaves it as it was.
- The list and the editor show the name in place of the id.

### Who it touches
| Who | Today | With it |
|---|---|---|
| A job for each pull request | Forgets the last one | Remembers what it said |
| You, with ten questions | Ten times the reading | Read once, asked ten times |
| You, looking back | `01a0df68` | `pr-412` |

## Your program calls the agent, and hands it your own functions

Your program can run Orrery as a command and read its text, but the agent cannot call your code. With this you call one function, hand it yours as tools, and get the answer.

### The problem
- To let the agent call a function of your program, you write an extension or a server first.
- Our package only talks to an Orrery that is already running.
- So you keep the process, its address and the end of the run in your own code.

### With it
- `const { text } = await run("Sort these mails", { tools: { label } })` and nothing else.
- It finds `orrery` on the computer, starts it, and stops it when your program ends.
- No Orrery there: the error says how to install it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a small web app | Start a command, read its text | One import, with types |
| You, writing a bot | Your data has to leave your program | The agent calls your function |
| The agent | Only its own tools | Yours too, asked like any other |

## Install Orrery from your editor's own list of agents

Some editors install agents from one public list of 46, and Orrery is not on it. With this you pick Orrery there, press Install, and it works.

### The problem
- You paste a block into a settings file, after a page of ours told you how.
- Somebody who looks for an agent in the editor never learns that Orrery exists.
- Your colleague gets the same page, and makes the same typing mistake.

### With it
- Orrery stands in the list, with its icon and one sentence.
- Install, then "Set up Orrery" opens a terminal: choose a model, done.
- You had Orrery already: your models, rules and add-ons are the same ones.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, new to Orrery | Never see it | Find it where you look |
| You, setting it up | Edit a file | Press Install |
| You, a month later | Update by hand | The list has the new version |

## Look into a running job from your terminal, and steer it

A job has worked for twenty minutes, and you cannot see what it does or tell it something. With this you open the same conversation in a second terminal, while the first goes on.

### The problem
- You open it and read: "is open in another orrery (pid 4312, run): close it there".
- Closing it there ends the work you wanted to look at.
- You began at the office, and over SSH you can only start again.

### With it
- `orrery attach` opens what runs here. With several, it lists them: "nightly, 22 min, running the tests".
- You see the whole conversation, live. What you type reaches it.
- You close your window, and the job goes on as if you had never been there.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a job from a schedule | Wait for the end | Look, and correct it early |
| You, over SSH from home | Start again | Join what runs |
| Two people at one problem | One reads over a shoulder | Both see it live |

## A long run says what it is doing while it works

You start a run from your shell and see nothing until it ends, ten minutes later. With this it says in short lines what it does, and the answer still comes out clean.

### The problem
- A run that works and a run that hangs look the same: an empty line.
- In CI the log has a hole of ten minutes, and then a result.
- The other choice is every event as JSON, made for programs.

### With it
- In your terminal one line changes: "running cargo test · 3 min · 14 steps".
- In a log each step is a line: "read the cart", "ran cargo test: 2 failed".
- `> answer.txt` holds the answer only, as today. `--quiet` brings back the silence.

### What changes on screen
- In your shell, after three minutes

- The log of the same run in CI

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, at the shell | Wonder if it hangs | See the step it is at |
| You, reading a CI log | A result without a way | The way, line by line |
| A script that reads the answer | Gets the answer | Gets the answer |

## What your scripts ran stays out of your own list

A job that runs each hour fills your list, and "continue" opens its last run in place of yours. With this your list shows your conversations, and those of scripts one key away.

### The problem
- After two days of that, the thirty newest rows are all from the job.
- `orrery --continue` in the morning opens what the job said at seven.
- Your editor shows the same rows among your threads.

### With it
- `/resume` shows what you had with the agent, and at the bottom "24 runs from scripts".
- `orrery --continue` returns to your own conversation.
- `orrery --continue run -p "…"` still goes on with the newest of all, as today.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a nightly job | Search your own work | It is on top |
| You, after a run you typed by hand | It is in the list | One key away, with the scripts |
| Your scripts | As today | As today |

## The session list says what each conversation was, and clears many

The list of your conversations shows ids, and you delete them one at a time. With this it says what each was about and how it ended, and one command clears the old ones.

### The problem
- Forty rows of ids: which one was about the refund?
- The list does not say if a run failed, nor what it cost.
- To throw away last month you type one command for each row.

### With it
- `orrery session list` shows "Fix the refund rounding · 2 h ago · done · 14 turns · $0.31".
- `orrery session rm --older-than 30d` lists what would go. With `--yes` it is gone.
- The same facts come as JSON, for a script or an extension.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, looking for one | Open them one by one | Read the list |
| You, after a month of jobs | One command for each | Two commands for all |
| A script | Four facts | The ones it needs |

## In your editor, the agent reads what you have not saved

You change a file, ask the agent about it, and it reads the old one from the disk. With this it reads what you see, and never writes over lines you have not saved.

### The problem
- It explains code you have just deleted.
- It edits the old file, and your editor asks which of the two to keep.
- You learn to press save before every question.

### With it
- It reads the file as it stands in your editor, saved or not.
- Before it changes such a file it says "save this one first". Later it writes into your editor.
- Commands such as the tests still see the disk, and the agent is told which files differ.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in the middle of a change | Save first, or lose lines | Ask. Save only when it says so |
| The agent | A file from five minutes ago | The one you look at |
| You, in the terminal | As today | As today |

## Continue returns to the conversation you used last

You go back to last week's conversation, work in it all morning, and after lunch "continue" opens one you began yesterday. With this it opens the one you were in.

### The problem
- "Latest" means the conversation that was begun last, not the one used last.
- The list to resume from says "2 h ago", and puts it below ones from yesterday.
- Beyond thirty rows, the one you use every day is not in the list at all.

### With it
- `orrery --continue` opens the one you wrote in last.
- The list is in the order of the ages it shows.
- In your editor the date of a thread is that of the last message.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with one long conversation | Look for its id each time | Continue, and it is there |
| You, choosing from the list | Ages in no order | The last one on top |
| You, in an editor | The date it began | The date you used it |

## One key lists all you can do with a row

Views have dozens of shortcuts that no screen lists, and a new user finds them by accident. With this one key on any row lists everything you can do, with its shortcut.

### The problem
- Worktrees, Backlog, Pull requests: each has keys of its own, told at most in a tooltip.
- The Keys screen lists only the keys of the app, none of a view.
- Four views have a menu on a row. The others have only buttons, or only keys.

### With it
- Right-click a pull request, or press shift+F10: "Open on GitHub", "Check out…", each with its key. Type to filter.
- The same in every view, and ? lists the keys of the whole view.
- An author writes an act once; button, key, menu and the agent’s action come with it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in any view | Guess, or hunt for the button | One key, everywhere the same |
| Your agent | Can do nothing in three of ten views | Can do what the list shows |
| You, writing a view | The same act written up to five times | Once |

## Say "this one", and your agent knows which you mean

You look at a pull request and tell the agent "check this one", and it asks which. With this it knows what you picked last in a view of its session.

### The problem
- To speak of a ticket, a commit or a line you copy its name, its number or its path.
- The agent knows its files, and nothing of what stands on your screen.
- A wrong guess costs a round: it reads another commit and explains that.

### With it
- Pick a commit in Git graph, and type "why was this done?" to the agent. It knows which.
- It gets the view, the thing and its number, not a picture of your screen.
- A view shares what is picked, never more. Settings turns it off.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, talking to an agent | Copy a number, paste it, explain | Point, and say "this" |
| Your agent, of any maker | Asks which one | Reads: Pull requests, number 41, its title |
| You, writing a view | Nothing to offer | One line, and "this" works in yours |

## Every extension gets its own page in Settings

Two extensions have a place in Settings, because we wrote it by hand for them. With this every extension with something to choose gets its page there.

### The problem
- Files and Changes have a row. Git graph and Review have a choice too, and no row.
- An extension by somebody else sends you to a settings file, to type a word you must know.
- It can offer a choice of words only. A number, a folder or a key has no field.

### With it
- Settings has "Extensions". Each one shows its fields: a switch, a number, a folder, a key, with a sentence.
- A wrong value is refused under the field, before the extension sees it.
- One that cannot work without a value opens on that field, not on an error.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, using an extension | Read its page, edit a file | Change it where you change the rest |
| You, writing one | Draw your own settings, or have none | Name the fields, and have a page |

## See what an extension read and ran on your computer

You allow an extension once and never learn what it did with it. With this its page shows what it ran, read and changed, and when.

### The problem
- "It may run git" is a promise about the future. Nothing says what happened.
- An update can let it run one more program, and nobody tells you.
- If you write one, you cannot see which call makes it slow.

### With it
- Add-ons shows for the last 7 days: "git, 412 times. Read 2 folders. Wrote 3 files itself."
- Open a line for each call: what, when, how long, and the ones that were refused.
- A line stands out when it is new: "Runs curl since the update on Monday."

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, who installed it | Trust, and hope | Look, and turn off what surprises you |
| You, writing it | Guess where the time goes | The slow call is on top |
| Your company | No answer to "what does it touch?" | A list |

## A view asks for a folder, and you pick it

A view reads the folder of the session and nothing else, or asks up front for far too much. With this it asks when it needs one, and gets just what you pick.

### The problem
- Notes in Documents, screenshots on the desktop, a log elsewhere: no view can show them.
- An author can ask for the session's folder or for your whole computer. Nothing lies between.
- Nothing can be saved where you want it, such as an export or a report.

### With it
- Press "Choose a folder": your computer’s own window opens. What you pick is what it may read.
- It stays until you take it back: "Notes may read Documents/notes · Remove".
- "Save as…" works the same for one file.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with notes and pictures elsewhere | Move them into the project | Pick the folder once |
| You, writing a view | Ask for everything, or do without | Ask for one folder, when it is needed |
| Your agent, writing one for you | Asks for every file, or gives up | One call, right for everyone |

## Use ready-made packages inside a view

To use a package in a view, you copy its code into the folder by hand. With this you add it as in any project, and it comes along.

### The problem
- The docs say it: "copy what you need into the folder."
- So each author writes dates, fuzzy search, a parser for logs or spreadsheets again.
- An agent that writes your view reaches for a package, and the view does not load.

### With it
- Add a package, import it, save. The view reloads with it.
- Packing puts it inside, so who installs your view needs nothing.
- One that needs files or the network is refused, with its name and the reason.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a view | Copy files, and lose their updates | Import |
| Your agent | Fails on the first import | Works as in any project |

## Get the version of an extension your Orrery can run

Extensions update by themselves, also to one that needs a newer Orrery, and then your view shows an error. With this you keep the last version that works, and read why.

### The problem
- A view that uses a new part of Orrery does not load in an older app.
- Its author cannot say which Orrery it needs. There is no such line.
- So an author leaves out what is new, or breaks the view of whoever has not updated.

### With it
- The author writes nothing: packing sees what is used and notes the oldest Orrery that has it.
- Your app takes the newest version it can run, and leaves the rest.
- Add-ons says "1.4 needs Orrery 0.33. You have 0.31 · Update Orrery".

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, who update later | A view that worked yesterday is an error | It goes on working |
| You, writing a view | Fear every new component | Use it the day it is out |

## Go to asks for what a command needs

Pick backlog.add in Go to, and you get an error, because nothing asked for the title. With this Go to asks for it, then runs it.

### The problem
- Our views bring 55 commands. 30 of them need something from you, and fail when picked here.
- They stand there as "backlog.add" and "changes.commit", not by their name.
- What a command answers is thrown away, so "list" seems to do nothing.

### With it
- Type "ticket", see "Add a ticket · Backlog", press Enter, and write the title where you typed.
- It says what came back: "Added", or the list to pick from.
- A command of a view that is closed is listed too.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on the keyboard | Leave for the view, find the button | Write a ticket from anywhere |
| You, writing an extension | Draw a small dialog for each | Described once, asked by the app |

## A view reads your branch and changes as live values

A view that shows your branch or your changes runs git and cuts its text apart. With this they are values it reads, always fresh, and views share one answer.

### The problem
- To show the branch, an author must run git and cut its text apart.
- Seven of our ten views do it, and each reads the answer in its own way.
- Worktrees counts again only when a branch changes, or when you press r.

### With it
- In a view, the branch, the changes and the commits are data, always fresh.
- Views that need the same answer share one question to git.
- An agent edits a file while you look at Worktrees, and its number moves.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a view | Run git, cut its text apart | Read a value |
| Your agent, writing one | Guesses flags and formats | Reads the same value |
| You, with Worktrees open | Press r after an edit | It counts by itself |

## A wide pane keeps the list beside what you opened

Open a pull request, and its list is gone, even on a wide screen. With this both stand side by side when there is room, and one at a time when not.

### The problem
- Read five pull requests, and you go back to the list four times.
- Changes keeps its list beside the diff. Pull requests, Backlog and Add-ons do not.
- In a wide window the text of a pull request runs across the whole screen.

### With it
- Wide: the list on the left, the pull request on the right. Up and down moves through them.
- Narrow: as today, with Back. Drag the edge, and it changes by itself.
- Pull requests first, then Backlog and Add-ons, all the same way.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, going through a list | Open, back, open, back | Down, down, down |
| You, writing a view | One layout for all widths | Say what is the list and what is the page |

## A ticket shows the wrong day late in the evening

Change a ticket at eight in the evening in New York, and Backlog says you did it tomorrow. With this it says "2 hours ago", in your own time.

### The problem
- The day is that of London’s winter clock, wherever you are.
- East of it, a change just after midnight shows yesterday.

### With it
- The row says "2 hours ago" or "yesterday"; the ticket’s page gives the full date.
- Backlog, Browser, Files and Needs you say it with the same words.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, away from London | A day that is off by one | Your day |
| You, writing a view | Write "how long ago" again | Take the one that is there |

## A view can read the folder in your home that it asked for

You ask for one folder in the home folder, as the docs show, and your view is still refused. With this the path works, and the view reads that folder and nothing beside it.

### The problem
- The docs name three starts for a path: the workspace, the home folder and the state folder.
- The checks before publishing accept all three. A running view knows only the workspace.
- What an author can do today is ask for every file, which is far more than needed.

### With it
- A path in the home folder opens in the view, on Windows and on a Mac.
- The state folder works the same way, or the docs and the checks stop offering it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing a view | A refusal that names the path you did list | It works as the docs say |
| You, installing one | Asked to allow every file | Asked to allow one folder |

## Close the window, and Orrery still tells you who needs you

You close the window, your agents go on, and nothing tells you when one stops to ask. With this Orrery waits in the tray, and its notifications keep coming.

### The problem
- The tray icon goes with the window. An agent can wait for hours before you open Orrery and see it.
- While sessions run, every close stops at a dialog that says the same thing again.

### With it
- Close, and the window is gone at once. The first time, one notification says **Orrery is in the tray**.
- **checkout-fix needs you** still comes. Press it, and the window opens on that session.
- Open it later: **While it was closed: 2 done, 1 needs you**.

### What changes on screen
- You close the window, and three agents go on

- You open it an hour later

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with agents at work | Keep the window open, or miss them | Close it, and hear from them |
| You, done for the day | Stop all and quit in a dialog | Quit Orrery in the tray offers it |
| You, with nothing running | Closing ends the app | The same, as today |

## The window opens where you left it, at the size you gave it

Each time you open Orrery its window is the same small size, and you drag it back to its place. With this it opens where it was.

### The problem
- Every start opens a window of 1280 by 800, whatever your screen is.
- You maximize it or move it to your second screen each morning, and after each update.

### With it
- It opens on the same screen, in the same place and size, maximized if it was.
- That screen is gone? It opens whole on the one you have.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a large or a second screen | Move and resize at each start | Nothing to do |
| You, with a laptop you unplug | The same small window | It fits the screen that is there |

## One box finds everything, and puts what you use first

Commands and Go to are two boxes, and neither remembers tomorrow what you used today. With this there is one box, with your usual things on top.

### The problem
- Commands finds only letters in an unbroken row: leave one out, **setings**, and it finds nothing.
- What you picked in Go to leads its list until you close Orrery, then it starts anew.
- The docs promise a key for any command, but a command of an extension cannot have one.

### With it
- One key opens it. Empty, it shows the sessions and commands you used last.
- Type a few letters, even with one missing: sessions, files, commands, and settings such as **Sound**.
- On any row, **Change key** and your keys: next time you do not need the box.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, by keyboard | Two boxes, two ways to search | One, that learns |
| You, with extensions | Their commands have no key | Any row can have one |
| You, looking for one switch | Open page after page of Settings | Type its name |
| You, used to both keys | ctrl+p and ctrl+shift+p | Both work: the second starts on commands |

## Press the leader key, and see what comes next

After ctrl+space the app waits for a second key and shows only "leader…", so you must know it by heart. With this the keys appear if you hesitate.

### The problem
- Some twenty keys follow the leader. The only list is behind ?, and you close it before you press one.
- Until you know them, you reach for the mouse.

### With it
- Wait half a second, and a small list rises at the bottom: **t New session · f Go to · s Split**.
- Press a key and it runs. Press fast, and the list never shows.
- Keys that do nothing right now are left out.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in your first week | Open the list, read, close, try | Read and press, in one go |
| You, who know them | Nothing in the way | Nothing in the way |

## Find in a session takes you to the match

Find says "3 of 17" and shows you none of them when they are above the screen. With this it goes to each one, and you can read back and copy by keyboard.

### The problem
- The error came by twenty minutes ago. Find counts it, and you scroll up by hand to see it.
- Links you press while scrolled back can open the wrong line.
- Copying old output means dragging with the mouse from one end to the other.

### With it
- Press Enter in Find: the session shows that place, the match marked. **Back to the end** returns.
- In there arrows and page keys move, shift picks text, ctrl+c copies.
- What the program prints meanwhile waits below: **40 new lines**.

### What changes on screen
- You look for the error of twenty minutes ago, and press Enter

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, looking for an error or an address | A count, then scroll and hope | Enter, and it is there |
| You, without a mouse | No way to pick old output | Arrows and shift |
| You, in a program that fills the screen | Its own scrolling | The same, as today |

## Answer everyone who waits from the list, by keyboard

The list of sessions that need you is for the mouse, and a finished agent can only be opened. With this you go down the list and answer or reply right there.

### The problem
- Five agents wait. One key takes you to the next, but each time you leave where you were.
- No key works in the list except the one that closes it.
- An agent that is done waits for its next words, and the list has no place to write them.

### With it
- Open the list: the first row is picked, with the whole question under it.
- Arrows move. **a** allows, **d** denies, **Enter** opens the session.
- On a finished one press **r** and write **now add the test**. It goes on, and you move down.

### What changes on screen
- You open the list: the first one is picked, with the whole question

- Two answers later, a finished one: r, and you write what comes next

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, back from lunch | Go to each one, answer, find your way back | One list, a minute |
| You, with an agent that has no Allow button | Open it | Enter opens it, as today |
| You, without a mouse | No way in | All of it |

## A long command in a shell tells you when it ends

Orrery tells you when an agent is done, but not when your own tests or build are. With this a shell counts too, and its tab shows how far it is.

### The problem
- You start a build, go to another session, and come back to look every minute.
- A build that failed after ten seconds waits for you as quietly as one that runs.

### With it
- You are elsewhere and it took more than ten seconds: **pnpm test finished in 4 min**, or **pnpm build failed**.
- The tab gets a tick or a cross, and **63%** while a program says how far it is.
- You were looking at it? Nothing is said.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a build or a deploy | Look again and again | Hear it end |
| You, with a server that never ends | It shows as running | The same, and no notification |
| You, in a shell inside another shell | Nothing | Nothing: Orrery cannot see it |

## Quiet for an hour, with one press

To stop the notifications for a meeting you go into Settings, and must remember to turn them on again. With this the bell has **Quiet for 1 hour**, and it ends by itself.

### The problem
- On do not disturb the banner stays away, but a sound you picked in Orrery still plays.
- One talkative session cannot be silenced without silencing all.

### With it
- Right-click the bell: **Quiet for 1 hour**, or **Until tomorrow**. The bell shows a small moon and still counts.
- On Windows 11, do not disturb silences Orrery's sounds as well, without asking.
- A session's menu has **Mute**: it still shows in the list, and says nothing.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in a call or sharing your screen | A sound, or a trip to Settings | One press, and quiet |
| You, with one chatty agent | All or none | Mute that one |
| You, alone at your desk | As today | As today |

## Your own sounds, and sound packs to install

Orrery has five beeps, and one of them must stand for everything. With this you choose any sound, or a pack where a question and a finished job sound different.

### The problem
- By ear you cannot tell "I need you" from "I am done".
- You cannot use a sound of your own. People build separate tools for this, one agent at a time.

### With it
- In **Settings, Notifications, Sound**, pick a pack, or **A file of yours…** for **Needs you** and for **Done**.
- A pack is an extension: a folder of sounds and one small file. **Play** lets you hear it first.
- It works for every agent, also one on another computer.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, away from the screen | One beep for all | You know before you look |
| You, who like a voice or a tune | Not possible | Install one, or make one |
| You, who like it quiet | As today | As today |

## The tray and the taskbar show how many wait, and the mark moves

The tray icon looks the same whether all is quiet or three agents wait. With this it shows the number, the taskbar too, and the mark moves while they work.

### The problem
- A banner tells you once. Miss it, and nothing on the taskbar says that somebody waits.
- You point at the tray icon and read a tooltip to find out.

### With it
- Two wait: the tray icon and the taskbar button carry a **2**. You answer, and it goes.
- An agent works: the planet goes slowly round the mark. All done: it comes to rest.
- One needs you: the planet stops at the top and takes the colour of **Needs you**.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, in another app | Point at the tray and read | A number, at a glance |
| You, with motion turned off | A still mark | A still mark, with its colour, and the number |

## Themes for the whole app, made or installed

Orrery Desktop is dark or light, and nothing between. With this a theme colours everything, the terminal and the views too, and you can install one or ask your agent for one.

### The problem
- The terminal version already has four themes. The app has two.
- Your colours in the shell and in the app never match.

### With it
- Move through **Settings, Appearance, Theme**: the window shows each at once, and views follow when you pick.
- Say to your agent **make me a warm brown theme**: it writes one small file, and the app shows it.
- Text too faint to read is corrected, and the app says so.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, eight hours in front of it | Dark or light | Your colours |
| You, who make a theme | Not possible | One file that others can install |
| Views from extensions | Follow dark or light | Follow your theme, unchanged |

## Open a folder in Orrery from your file manager

You look at a project in your file manager, and to work on it in Orrery you look for it a second time. With this you right-click it, or drop it on the window.

### The problem
- You press New session, then find by hand the folder you were just looking at.
- Dropping a folder on the window does nothing, except on a terminal, where it types the path.

### With it
- Right-click a folder: **Open with Orrery**. The window comes forward, New session open, the directory filled in.
- Or drop the folder on the sidebar: the same.
- Sessions work there already? They are listed first: go to one, or start another.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a project you just downloaded | Copy the path, New session, paste | One press |
| You, whose sessions work there | Look for them in the sidebar | They are offered |

## One key makes a pane fill the window, and back

With three sessions side by side, reading a long answer means dragging the dividers. With this one key gives that pane the whole window, and the same key puts all back.

### The problem
- Each pane of three is too narrow for a diff or a table, so lines break.
- To get room you move the pane to a new tab, and then put it back by hand.

### With it
- Press the leader, then **z**: the pane fills the window, and its header says **1 of 3**.
- Press it again, and every pane is where it was, at its size.
- Moving to another pane by key keeps it large: you read them one after another.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with split tabs | Drag dividers, twice | One key, twice |
| You, on a laptop screen | Avoid splits | Split, and look closer when needed |
| The programs in the other panes | Run on | Run on, their size unchanged |

## Your own harness installs like any extension

You shaped an agent that only reviews, and a colleague needs seven steps to get it. They will type one install command, press Allow once, and run it by its name.

### The problem
- It is a table in your settings file. Sending it does not bring the extensions and skills it needs.
- Your colleague copies the text and installs each part by hand. One gets forgotten, and the agent behaves differently.
- You improve it, and nobody else has the new one.

### With it
- orrery install, with its address, shows in one list what comes and what it may do. Allow or Deny.
- orrery --profile review runs it, in any project.
- An update brings your improvements. Removing it takes all of it away.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, who shaped it | Write down seven steps | Send one address |
| A colleague | Has nearly the same agent | Has the same one, and its updates |
| Your agent | Cannot tell which ones exist | Lists them, and starts one for a task |
| You, new to Orrery | Begin with an empty file | Begin with a reviewer that works |

## Comment on an agent's long answer, point by point

An agent's plan makes nine points, and you answer from memory in one box. Open the answer as a page, comment beside each point, and send all comments at once.

### The problem
```mermaid
flowchart LR
  p["A plan with nine points"] --> r(["You read, scroll up, scroll down"]) --> b["One box for all of it"]:::bad --> g["The agent guesses which point you mean"]:::bad
```

### With it
- "Read as a page" opens the last answer beside the session, easy to read.
- Select a passage and comment, as in Files. Send all gives the agent each passage with your words.
- The page stays, so an hour later you hold the plan against Changes.

### What changes on screen
- The session checkout-fix, after a long answer

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, agreeing with six points of nine | Type which three, from memory | Comment on three |
| Your agent | One long message, points mixed | Each passage with its answer |
| Users of agents that do not hand over their answer | – | No button; it says why |

## Save how a session starts, and reuse it by name

You fill New session the same way each day: this agent, that model, a worktree, the same first words. With this you save it as Reviewer, and start it by name.

### The problem
- Orrery remembers one default for all sessions, and you have three ways of working.
- Changing a model means remembering where you use it.

### With it
- In New session: **Save as…**, "Reviewer".
- The arrow beside + lists **Reviewer**, **Bug fixer**, **Tests**. One press starts it in this project.
- Later, once agents can open sessions, you say "open a Reviewer on this branch".

### Who it touches
| Who | Today | With it |
|---|---|---|
| You | Up to eleven fields | One press |
| Your agents, once they can open sessions | Nothing | Say a name instead of every setting |
| Extension authors | Can bring an agent, not a way to use it | Bring one: "Release notes writer" |
| Your team | Tell each other how | One file in the repository |

## One project memory that every agent reads and writes

What one agent learned about your project, the next one learns again. With this they share one short list of notes in the project, and you see who wrote each.

### The problem
- On Monday an agent finds that the tests need the database. On Tuesday another loses twenty minutes on it.
- Each maker's agent keeps its own notes, in its own hidden folder, for itself.
- No note says that it stopped being true.

### With it
- An agent writes: tests need the database running · by payments · today. Orrery's next agent starts with it.
- Other makers' agents read and add notes with one command, which Orrery's skill teaches them.
- The list shows who wrote what and when, and marks notes about something gone. x removes one.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with agents of two makers | You tell both the same things | One finds out, the other can look it up |
| Your colleague, in the same project | Starts from nothing | Gets the notes, when you commit their file |
| You, making an extension | You keep a file of your own | You read and write the same notes with one call |

### Can a prompt do it?
Partly. An agent can add a line to your instructions file. That line has no author and no day, goes with every message, and nobody takes it out.

### What it costs
Big. Orrery has the place for a memory and nothing in it. New are the notes, the list, and the way in for other makers' agents.
- A wrong note misleads every agent, so each carries its author and its day.
- Agents write too much. The list holds fifty, and the least used one leaves.

## Commands run closed in your project, without a question

Every command waits for your yes, because a command that starts can reach your whole computer. With this it can write only in your project and reach no website, so it needs no question.

### The problem
- Tests, builds and small scripts each stop and wait for you.
- After many questions you press yes without reading, and that yes opens everything.
- The other choice today is to allow all commands, everywhere.

### With it
- A command writes in your project and a temporary folder, and reaches no website. Your sign-ins are hidden from it.
- `pnpm install wants registry.npmjs.org. Allow this site in this project?`
- The line of a command says `closed in` or `free`, so you always know.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, beside the agent | Answer for each command | Answer when one wants out |
| You, away for an hour | Work stops at the first question | Most of it goes on |
| A project whose tests start containers | Asked | Still asked, no gain |

### Can a prompt do it?
No. A prompt asks the model to stay in the folder. Only the system can hold a command there.

### What it costs
Big. It works differently on each system, and is a decision of its own.
- Some programs fail inside, and the reason must be said, or the agent guesses.
- It can still read your other files, and the time it adds is not measured.

## One question covers everything a job needs

A job of an hour stops at each new command, and you say yes nine times. With this the agent asks once for all it needs, and your yes ends with the job.

### The problem
- You ask for an upgrade: install, tests, commit. Each one waits for you, minutes apart.
- Allow always is the other way, and it outlives the job.

### With it
- `For this job: pnpm install, pnpm test, git commit. Allow until it is done?` One key: yes or no.
- A command you did not see in the list is asked as today.
- When the agent is done and hands back to you, the yes is gone. Its helpers share it.

### What changes on screen
- An upgrade that needs four commands

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with work beside it | Come back for each question | Answer once at the start |
| A tool someone wrote | Asks for each call | Asks once for its whole work |
| Your organisation | Its refusals hold | No change |

## Bring back what a command deleted

The agent runs a clean-up, and a folder you never committed is gone. With this Orrery keeps a copy of what git does not have, and one line brings it back.

### The problem
- A file git never saw has no way back after a delete.
- A hard reset throws away your own changes with those of the agent.
- You only see the command line, not what stands behind it.

### With it
- Under the command: `Removed 14 files, 3 were not in git. Kept for 7 days.`
- `/restore` lists them by command. Pick one, and the files are back.
- The agent can bring them back itself, when it notices or you tell it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with work not committed | Lose it | Have it back in a moment |
| The agent that made the mistake | Writes the file again from memory | Restores the real one |
| Who deletes with a script | Lose it | No change: a script is not seen |

## One file holds a conversation: read it, or go on with it

A conversation lives in one folder on one computer, and nobody else can read it. With this it becomes one file: a page in any browser, and in Orrery a conversation that goes on.

### The problem
- You want to show how a bug was found, and all you have is a scrollback to copy.
- A job on a server did half of the work, and you cannot take it over at your desk.
- What was said is in one place, the files it changed and never committed are in another.

### With it
- `orrery session save 01a0 refund.html` writes one file, and says what it left out.
- A colleague opens it in a browser: questions, answers, and each change as a diff.
- `orrery --resume refund.html` goes on where it stopped, with the changes not yet committed.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, showing your work | Copy text, lose the changes | Send one file |
| A colleague without Orrery | Sees nothing | Reads it in a browser |
| You, after a job in CI | Read a log | Take the job over at your desk |

### Can a prompt do it?
No. An agent can write a summary, but not the conversation itself, nor open one that another computer wrote.

### What it costs
Medium. The page to read comes first and is useful alone, going on from it second.
- Such a file can hold a password a tool printed: known shapes go out, and you see what went.
- A file from a stranger runs nothing when opened, and going on asks for trust first.

## Any chat app on your computer can talk to your agent

Hundreds of apps can talk to a model, and none of them can talk to your agent. With this Orrery answers them as a model does, with your project, your tools and your rules.

### The problem
- Your chat app, the helper in your notes, a voice assistant: they take only the address of a model.
- Orrery has a door for programs, but it speaks a language few apps know.
- So your agent stays in the terminal, and the rest of your apps get a model that knows nothing.

### With it
- `orrery node doors chat` prints an address and a key; you paste both into the app.
- In its list of models you see `orrery-shop` and `orrery-notes`: one for each folder you opened.
- What the agent does is shown as short lines in the answer: "read 4 files, ran the tests".

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a chat app | It knows nothing of your project | It talks to your agent there |
| You, writing a small tool | Learn our door first | Use the library you know |
| A colleague on your network | No way in | Still none: the key is yours |

## Move any tab to a window of its own

You have two screens, and Orrery fills one. With this you drag a session or a view out of the window, and it lives on the other screen, on top if you want.

### The problem
- Your agent writes a page on one screen, and the page itself is behind it in another tab.
- To see both you make the window as wide as two screens, or keep switching tabs.

### With it
- Drag a tab out, or press **Move to a new window**. It is the same session, still running.
- A pin in its bar keeps it above other apps: watch the tests while you write a mail.
- Close that window, and the tab is back where it was. Tomorrow both open in their places.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with two screens | One big window | The page there, the agent here |
| You, on a small screen | Switch tabs | A small session in the corner, on top |
| Authors of extensions | A pane in the window | The same pane, in its own window too |

### Can a prompt do it?
No. An agent cannot give the app a second window.

### What it costs
Big.
- Each window takes memory of its own. Nobody has measured how much.
- Dialogs, keys and the bell must know which window you are in.

## Drag over text in a session, and Ctrl+C copies it

You drag over text in a session, press Ctrl+C, and nothing is copied; only with Shift held does it work. With this a plain drag selects and copies, as in any terminal.

### The problem
- With Claude Code and other programs that use the mouse, a plain drag stops marking after about one letter.
- Shift hands the mouse back to the terminal, and that selection is the one that works.
- Copying when you let go fails for the same reason.

### With it
- Drag: the text is marked under the pointer until you let go, and it is copied then.
- Ctrl+C or a right click copies it again. With nothing marked, Ctrl+C still stops the program.
- A click still goes to the agent, and Alt held still gives it the drag.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, copying an answer or an error | Drag again, with Shift | Drag, and it is copied |

## Open the rest of the file from inside a change

Changes shows the changed lines and three around them, so you open Files to understand the rest. With this you open the hidden lines right there, a few at a time or all.

### The problem
- Between two changes stands one grey row, "⋯ 42". It does not look like something you can press.
- Pressed, it opens all of them at once, also when that is 900 lines, and nothing closes them again.
- The function around a change, or who calls it, is in the part you do not see.

### With it
- The row says what it hides: "42 lines", with a plus above and below, for 20 more from that side.
- "All" opens the whole gap, a minus closes it again. "Whole file" on top opens every gap.
- What you opened stays open while the agent goes on writing.

### What changes on screen
- Changes of the session checkout-fix

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reading a change | Open the file in a tab, find the line again | Open the lines around it |
| You, commenting | Only on lines you can see | Also on a line that did not change |

## The agent finds the extension you lack, and offers it

You ask the agent to read a web page, and it says it cannot, though an extension for that exists. With this it finds the extension and offers it to you.

### The problem
- You do not know what extensions exist, so you do not look.
- The agent looks for a tool, finds nothing, and works around it with ten commands.
- You learn months later that it was one install away.

### With it
- A card says **Web can fetch a page as text. It asks for: any website.** Press **Install** or **Not now**.
- After Install the agent has it from its next turn, in the same conversation.
- After Not now it does not come back.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a question | Get a work-around | Get the tool, if you want it |
| You, new to Orrery | Read a list of names | Meet an extension when you need it |
| You, who write extensions | Hope that somebody searches | Are found by what you solve |

## An extension can work on your message before it is sent

You paste a log with a password in it, press Enter, and it is gone to the model. With this an extension reads your message first, and shows you what it would change.

### The problem
- An extension can check what the agent does, never what you are about to send.
- A password in a pasted text is out before anybody looks.
- You write “see 212”, and the agent has to find out what 212 is.

### With it
- Above your message: **1 password hidden by Keep secrets. Enter sends it.** One key shows the change.
- Others can add the ticket behind a number, translate, or shorten a long log.
- What you sent is what you see in the conversation, with a mark where it was changed.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, pasting a log | Notice too late | Are stopped before it leaves |
| You, writing in your own language | Translate elsewhere | Write, and see it translated |
| You, who write extensions | Have no door for it | Have one, like the other five |

## Watch your extension and Orrery talk, and ask again

Your hook does nothing, and you cannot see whether Orrery asked it at all. With this you see each question and answer as it happens, and send one again after a change.

### The problem
- You print lines to a file and guess what Orrery sent.
- To see a case again you bring the agent back to the same place, and pay for it.
- A guard that never fires looks the same as one that said yes.

### With it
- **orrery ext watch my-guard** prints a line each: **tool.before · shell.run · answered “continue” · 4 ms**.
- Enter opens one: what came in, what went out, and what Orrery made of it.
- **r** asks the same again, after you changed the code.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing your first one | Guess why nothing happens | See that it was never asked, and why |
| You, with one that is slow | Measure by hand | See the time on each line |
| Your agent, writing it for you | Asks you what happened | Reads the same lines |

## An update says what is new, and you can go back

Extensions update when the app starts, without a word on what changed, and the old version is gone. With this you read what is new, and one press goes back.

### The problem
- On Monday a view looks different. The start named the update for a moment, and never what changed.
- The new version fails, and the old one is gone.
- An author has no place to say what is new, so nobody knows.

### With it
- Extensions shows **Updated today: Git graph 1.4. Branches can be folded.**
- Its page has **Go back to 1.3**. It stays there until you let go.
- The author writes the lines once, with the version.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, using an extension | Wonder what is different | Read one line |
| You, when it breaks at a bad moment | Remove it, or wait | Go back, and work on |
| You, who write extensions | Bring something new, unseen | Tell the people who have it |

## See what each extension adds to every message

Your context shows one number for all tools, and you cannot see which extension takes the room. With this each has its own line, with what it takes and when you last used it.

### The problem
- **tools 14k** stands there, and nothing says who put it there.
- You keep extensions you have not used for a month, and they take room in every message.
- An author never learns that a long description costs everybody.

### With it
- Enter on **tools** opens it: **Sub-agents 1.4k · not used here · Git 0.6k · 12 times this week**.
- One key turns it off, here or everywhere.
- The check before publishing tells the author: **3 tools, 1.9k in every message**.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, near the end of the context | Shorten your own messages | Remove what you do not use |
| You, with a small local model | Wonder why it is full | See it at once |
| You, who write extensions | Do not know what you cost | Know before anybody else does |

## An extension that keeps your history is accepted, then never asked

The docs say an extension can replace where conversations are kept. You write one, it loads without a word, and your conversations still go to the old place. With this Orrery says so.

### The problem
- You follow the reference, name your store, and everything looks fine.
- Nothing is ever written to it, and nothing tells you.
- The part for permissions is silent too, though another way to check permissions exists and works.

### With it
- The check says: **A session store cannot come from an extension yet. Remove this line.**
- The reference lists only what is really asked, and says what replaces the others.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, writing one | Look for a bug in your own code | Read the reason in the first minute |
| You, installing one | Believe your history is kept elsewhere | Are told that it is not |
| You, choosing a harness to build on | Find a promise that does not hold | Find a list you can trust |

## Click around Orrery Desktop on the home page

The home page shows still pictures, so you must install the app to learn how it feels. A small working copy lets you answer an agent and comment on its change.

### The problem
- You read a list and look at pictures, and still ask what this does that your terminal does not.
- To find out, you install an app that your Mac refuses to open the first time.

### With it
- Press **Try it here** on the first picture. Three demo sessions wake up.
- One needs you: press **Allow**. Open **Review**, comment on a line, send it, and the agent answers.
- A line above it says: Demo, nothing runs on your computer. Download stands beside it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, hearing of Orrery for the first time | Look at a picture, or leave | Use it for a minute, then decide |
| You, telling a colleague about it | Explain it in a message | Send the link |
| You, on a phone | The picture | The same picture, and nothing more to load |

## The app's guide: one page per screen, with pictures

Almost everything about Orrery Desktop stands on one page of 24,000 words without one picture. It becomes about ten short pages, one for each thing you do, each starting with its screen.

### The problem
- You want to know how Needs you works, and land in a page with 50 headings.
- The text speaks of a rail, a strip and a chip, and nothing shows them.
- Pages about Orrery's own agent stand in between, and do not say that Claude Code ignores them.

### With it
- The docs open with three doors: **The desktop app**, **In the terminal**, **Write extensions**.
- The app has a page for sessions and folders, Needs you, machines, add-ons, settings, updates.
- Each page starts with a picture of that screen, and ends with its limits, as today.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, using Claude Code in the app | Search one long page | Open the page of the screen you look at |
| You, using only the terminal | Read past the app | See only your part |
| Your agent, asked about the app | Loads the whole page | Loads one short page |

## Copy any command or setting in the docs

The docs hold some 270 commands, settings and code examples, and not one has a Copy button. One press will copy each, and a step that differs by system shows yours.

### The problem
- You drag over the text, and take a line too few or a space too many.
- The home page and the extensions page have Copy. The docs, where you need it most, do not.
- A step written for Mac and Linux fails in PowerShell, and the page does not say so.

### With it
- **Copy** stands on every block, for the mouse and the keyboard, and says Copied.
- Where a step differs, two tabs stand there: **Windows**, **Mac and Linux**. Yours is open already.
- Pick the other one, and every page keeps your choice.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, setting Orrery up | Select by hand, page after page | Press, paste |
| You, on Windows | Translate the command yourself | Read the one that works |
| You, writing an extension | Select 30 lines of code | Take the whole example |

## An extension's page shows what you get

An extension has one sentence on the site and no picture, not even a view you would look at all day. Its page will show it, its keys and how to use it.

### The problem
- 36 extensions are listed, and not one has a picture.
- For more, the page sends you to a repository. It holds the downloads and no word about that extension.
- An author can already name a picture for the list. Nothing shows it.

### With it
- Git graph opens with two pictures, dark and light. Its card in the list has one too.
- Below: what it adds, such as a view, its keys and its actions, and how to use it.
- Install stays at the side, with what it may do.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, choosing a view | Install it to see it | See it, then install it |
| You, publishing one | One sentence to convince | Pictures and your own words |
| A colleague who gets your link | A name and a command | The thing itself |

## Coming from another agent: find your words here

You search the docs for plugin, plan mode or custom command, and get No page matches, because they have other names here. One page and the search will know your words.

### The problem
- Each agent has its own words. You know yours, and the docs only know theirs.
- You cannot tell which of your files are read as they are, and which need a move.
- With the desktop app you change nothing at all, and no page says so first.

### With it
- Search for plugin, and Extensions comes first, with: called extensions here.
- One table: what you have there, what it is here, and Read as it is, Move it, or Not here.
- A text to copy for your agent: move my skills and my rules, and tell me what is left.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with Claude Code in the desktop app | Wonder what to convert | Read: nothing |
| You, trying Orrery's own agent | Learn new words first | Start from the ones you know |
| Your agent, moving your setup | Guesses the folders | Follows the table |

## One table says what works with each agent

The app starts seven agents, and nowhere can you read what works with yours. One table will say who you can answer from the list, who goes on where it was, and more.

### The problem
- Allow and Deny in Needs you work with Claude Code only. You learn it after you installed.
- GitHub Copilot and Gemini CLI also start from the app. The home page never names them.
- The guide says that Codex offers no list of models. It does.

### With it
- One row for each agent: says it needs you, answer from the list, goes on, model and effort.
- A cell says yes, no, or what happens instead, such as: the last conversation in the folder.
- The table is made from what the app reads to start each agent. What nobody tried says so.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, choosing an app for your agent | Install it to find out | Look at your row |
| You, with two agents | Wonder why one behaves differently | See the difference |
| You, adding an agent of your own | Read how in the long guide | See which lines fill a cell |

## Correct or report a docs page from the page itself

You find a wrong line in the docs, and the only button opens another repository. Two links at the end of each page let you correct it, or report it, already filled in.

### The problem
- The button on every page says GitHub, and does not lead to the page's source.
- To report one line you first explain on which page it stands.
- The person who meets the mistake first has no way to say so on the page.

### With it
- **Edit on GitHub** opens the source of this page, when you want to repair it yourself.
- **Report a problem with this page** opens a report with the page and its heading in it.
- You add a sentence and send it. It needs an account there, and the page says so.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, following a step that fails | Give up, or search for a contact | One press and a sentence |
| You, who knows the right answer | Cannot send it | Edit the page |
| Whoever keeps the docs right | Finds mistakes by reading | Gets the page that is wrong |

## Agents on your other computers can use the app

An agent here can open a file or a view in Orrery for you. An agent on your server is refused, because only this computer reaches the app. With this, both can.

### The problem
- On your server, `orrery command` tells the agent to open Orrery, while Orrery is open in front of you.
- So everything the app learns to do for agents works for only some of your agents.
- What teaches an agent about the app is also installed on this computer only.

### With it
- An agent on your server runs `orrery command`, and your window answers, whichever session you look at.
- The first time, Orrery asks once: `Agents on devbox want to use the app`, with `Allow` and `Not now`.
- They get the same actions as agents here, for their own sessions and files only.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with agents on a server | They can only write text | They open and show things, as agents do here |
| You, who write extensions | Your actions serve the agents of one computer | They serve every agent |

## Over SSH, your agent goes on when the line drops

You run `orrery` on a server, your laptop sleeps, and the agent stops in the middle. With this it goes on, and typing `orrery` again brings you back to it.

### The problem
- Orrery ends with the line. What it was doing is cut, and waits until you continue it by hand.
- The way out is a second program that keeps terminals alive, and you must start it before the agent.

### With it
- Type `orrery` as always. Over SSH, the bottom line says `goes on if the line drops`.
- After a drop, `orrery` shows `Still working here: fix the login test` first. Enter opens it.
- Quitting ends it, as today. Only a lost line does not.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a long task on a server | It stops when your laptop sleeps | It is done when you come back |
| You, on a train | Each tunnel cuts the turn | Connect again and read on |

## Open or save a file an agent made on another computer

An agent on your server makes a PDF or a zip, and you copy it by hand to see it. With this, `Open in default app` and `Save to this computer` bring it here.

### The problem
- `Show in file manager` does not work for a file on another machine, and nothing else brings it here.
- So you type `scp` with the whole path, for each file and each new version.

### With it
- Right-click a file in Files or Changes: `Open in default app` fetches a copy and opens it.
- `Save to this computer` puts it in your downloads folder and shows it there.
- A large file shows how far it is, and you can cancel it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, whose agent writes reports on a server | Copy each one by hand | Press `Open in default app` |
| You, who build there and install here | Find the path, then copy | Press `Save to this computer` |

## An extension that cannot leave the space you gave it

You allow an extension one folder, but its program could still open anything on your computer. With this it runs in a closed space, and what you did not allow is not there.

### The problem
- The question at an install says what an extension asks for, not what it can do.
- You either trust a stranger, or go without the extension.
- An author has no way to show that an extension is harmless.

### With it
- The install says **Runs closed. It can read this project, and reach api.github.com. Nothing else.**
- One that does not run closed says so in the same place.
- It tries something else: the call fails, and you see what it tried.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, installing from a stranger | Read the code, or hope | Read two lines |
| You, who write extensions | Ask for trust | Show that none is needed |
| You, at a company | Forbid extensions | Allow the closed ones |

### Can a prompt do it?
No. An agent can read the code and find it fine. It cannot stop the code from doing something else tomorrow.

### What it costs
Big. The closed space is built and tested, but no extension of the agent can be started in it.
- Not everything can run closed: an extension that starts other programs still needs your trust.
- It can still send your project to a site you allowed. What it adds to the start is not measured.

## Run any agent in WSL or in a container

The Linux inside Windows (WSL) is no machine for Orrery, and neither is a container. Pick one when you start a session, and any agent runs inside it, with its files.

### The problem
- To add the Linux inside Windows, or a container, you set up an SSH server in it.
- From the Windows side, an agent works on those files slowly, and with the wrong shell and tools.
- In a `wsl` shell you can start an agent by hand, but Orrery sees only a shell.

### With it
- **Machine** in New session also lists `Ubuntu (WSL)` and your running containers. Pick one, then your agent.
- Its terminal, folder and tools are the ones inside. Orrery installs itself there the first time, after your yes.
- An extension can add another kind of place, such as a virtual machine or a computer you rent.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, on Windows with your project in Linux | An SSH server, slow files, or a plain shell | Pick `Ubuntu (WSL)` |
| You, who let an agent work without questions | It can reach your whole computer | It reaches what the container holds, and the folders you gave it |
| You, who write extensions | Two ways to reach a machine, both ours | Describe a new one in a few lines |

### Can a prompt do it?
No. Where an agent runs is settled before it reads its first word, and the app can neither list nor reach these places.

### What it costs
Big. It adds a third way to reach a machine, and extensions can use it.
- Windows stops its Linux when it thinks nobody uses it. Whether an agent survives that is not tried.
- Orrery takes space inside every place you use it in. How much is not measured.

## Comment on a picture, spot by spot

You paste a screenshot and write "the third icon from the left". Open the picture in Orrery, click the spot, write your comment, and the agent sees the numbers on it.

### The problem
- A design, a photo of your phone, a screenshot from a customer: none is a page you can click.
- You describe each place in words, and the agent changes the wrong icon.

### With it
- After a paste the footer says "Picture pasted", with Comment on it. In Files the button is there too.
- Click, and a number stands there. Write, click the next spot.
- Send all gives the agent your words and the picture with its numbers.

### What changes on screen
- A customer’s screenshot in Files, with three things wrong

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, testing on your phone | Words for a place | A click |
| You, looking at your agent's screenshot | Mark it up in another program | Comment on it where it is |
| An agent that can see pictures | Guesses the spot | Sees the number on it |
| An agent that cannot | A path it cannot use | Your words, and where in percent |

### Can a prompt do it?
No. You would have to say in words where it is, and that is how the wrong thing gets changed.

### What it costs
Small. The one list of comment threads comes first.
- Points only: no arrows, no drawing.
- When the picture is replaced, the numbers stay where they were, and the thread says so.

## Your agent reads and uses the page you have open

You are signed in at step four of a checkout, and the total is wrong. Your agent can open that page but not read it: now it reads, clicks and types there, while you watch.

### The problem
- An agent can open, reload and close a page in Browser. It cannot read one word of it.
- So it starts a browser of its own: empty, signed out, back at step one.
- You end up describing the screen, or pasting what it says.

### With it
- Say "the total is wrong here". The agent reads the page beside your session: its text, fields and errors.
- It clicks and types there. A ring shows each place first, and a click of yours takes over.
- Pages of this computer work at once. For any other site the app asks first: Allow or Deny.

### What changes on screen
- You are at step four of the checkout, and the total is wrong

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, testing what was built | Repeat the steps for the agent, or describe them | Say what is wrong, on the page you are at |
| Your agent, of any maker | A browser of its own, signed out | The same page, at the same moment |
| You, writing an extension | Can open a page, and no more | Can read a page and act on it |

### Can a prompt do it?
Partly. An agent can drive a browser of its own, but never the page you are on, with your sign-in and what you typed.

### What it costs
Medium. Reading comes first, clicks and typing follow.
- A page can try to trick the agent, and a click can buy something: so other sites ask first.
- On Windows its clicks are simulated: a button that opens a file or a new window may not react.

## A tool you add works in your other agents too

You install a tool for your tickets, and only Orrery’s own agent can use it. With this Claude Code and Codex use it too, added once. Other agents follow one by one.

### The problem
- You run three agents, and set up the same tool in three places, each in its own way.
- An extension’s tool reaches one of them. The others never hear of it.
- Change its key or address, and you change it three times.

### With it
- The page of an extension says **Works in: Orrery, Claude Code, Codex**, with a switch for each agent.
- Tell any of them **show me ticket 212**, and it uses the same tool.
- Remove the extension, and it is gone from all of them.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with several agents | Set up a tool once for each | Add it once |
| You, who write extensions | Reach the people of one agent | Reach people with other agents too |
| You, starting with a new agent | Begin with empty hands | Bring what you have |

### Can a prompt do it?
No. An agent can write the set-up of another one, but then you have three copies that grow apart, each with its own key.

### What it costs
Big. The part that offers the tools is written and tested, and nothing uses it yet.
- Each agent takes tools in its own way, so it begins with two.
- More text in every message, and a copy of each extension’s program in every session. Not measured.

## The change you read stays at your line

You read line 300 of a change, an agent changes another file, and your change starts again at its top. With this it stays where you are.

### The problem
- Changes draws your diff anew when the count of any file moves, also when your file did not change.
- Review does it each time it reads git again, so all the while agents write.
- The lines you had marked, and the hidden lines you had opened, go too.

### With it
- Agents write, the counts in the list move, and your lines stay under your eyes.
- Did the file you read change? The new lines come in, and the line you were on keeps its place.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reading while agents work | Scroll back to your line each time | Read to the end |
| You, with lines marked or opened | Mark and open them again | They stay |

## Files marks the changed lines, and puts them back

You open a file an agent wrote, and nothing shows which lines are its work. Marks beside the line numbers show them, and a press gives the old lines and **Put back**.

### The problem
- Changes shows the changed parts and hides the file. Files shows the file and hides the changes.
- One wrong change in a good file: discard the whole file, or type the old lines again.
- An older version of a file comes back whole, or not at all.

### With it
- One colour beside new lines, another beside changed ones, a short red line where lines went.
- Press the number beside a mark: the old lines open in a box, with **Put back**, **Copy** and **Comment**.
- It is an edit like yours: `Ctrl+Z` takes it back. In History, each change has it too.

### What changes on screen
- pay.ts in Files, after checkout-fix changed it

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reading what an agent wrote | Switch between two forms with F8 | See the changes in the file itself |
| You, with one wrong change | Discard the file, or retype | One press puts those lines back |
| You, who deleted too much | Restore the whole older version | Take back those lines |

## Select and copy any text a view shows

An error, a comment, a commit message: in most views you drag over it and nothing is marked. With this you can select and copy what is there to read.

### The problem
- Review says "Copy what you need, then discard them", over comments you cannot select.
- An error names a file and a fix, and you type it again for your agent.
- In Changes you drag over line numbers, the lines are marked, and `Ctrl+C` copies nothing.

### With it
- Drag over an error, a comment or a path, press `Ctrl+C`, and paste it into a session.
- A double click takes a word.
- Lines you mark by their numbers are copied too, without the numbers and signs.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with an error to pass on | Type it again, or take a picture | Drag, copy, paste |
| You, writing an extension | Only documents can be selected | Notices and errors too, by themselves |

## Read every changed file in one scroll

Forty changed files are forty pages you open one by one, and nothing says how far you are. Read them in one scroll, fold what you have read, and see 12 of 40.

### The problem
- The list does not know what you have read. After a pause you start at the top again.
- Most files have one small change, and each is a page of its own: press, look, press.

### With it
- Press the file’s name, or one key, when you are done: it folds, and the next is there.
- The list greys what you read: **12 of 40 read**. A file that changes again counts as unread.
- Each file follows the one before. The name of the one you read stays on top.

### What changes on screen
- Changes, with forty files to read

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reading forty files | Press, read, press, read | Scroll, and stop where it matters |
| You, back after a call | Guess where you were | Go on at file 13 |

## From a change to that line in the file, and back

You read the seventh change of a file, open the file, and it shows the first one. With this it opens where you were reading, and F8 keeps your place both ways.

### The problem
- **Open in a tab** passes the file and not the line, so you look for your place again.
- F8 in Files does the same: from line 812 of the text to the first change, and you scroll.
- In Review, **Open file** is in the menu of a row only, and goes to the first change too.

### With it
- **Open in a tab** lands on the change you are at, or on the line you marked.
- F8 shows the change you are in, or the nearest one, and goes back to the same line.
- A comment in Review gets **Open file**, which lands on its line.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, checking what is around a change | Open, and search for the line | Look, and go back |
| You, with a comment to check | Find the file, then the line | One press |

## Find a word in everything that changed

To know where the agent touched "refund", you read every changed file, since no change can be searched. `Ctrl+F` in Changes looks in all of them, added and removed lines apart.

### The problem
- `Ctrl+F` does nothing in Changes, in Review, or in the changes of a file.
- Search looks in the whole folder: 300 matches, and nothing says which 4 are new.
- Did a `console.log` or a password stay behind? You look at every file to know.

### With it
- Type `console.log`: the list keeps the files that have it, with **2 added, 1 removed**.
- Enter goes to the next one, from file to file.
- `Esc` empties the field, and all files are back.

### What changes on screen
- Changes, before you commit: did a console.log stay behind?

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, before a commit | Read it all again for one word | Type it, see four lines |
| You, with a name that was replaced | Search the folder and sort by eye | See where the old one went |

## Right-click in code opens a menu

In Files a right click on your code does nothing, and in a change it offers only Copy and Select All. A menu shows what you can do there, each with its key.

### The problem
- Comment, blame and go to a line exist, behind keys you have to know.
- To quote lines to a colleague, you add the file and the numbers by hand.
- Pick the next same word, move a line, comment it out: these keys work today, and no screen says so.

### With it
- Cut, Copy, Paste, then **Copy with file and lines**, **Comment**, **Who wrote this**, **Pick the next one like it**.
- Then the same menu in Changes, Review and Git graph. What cannot be done there is left out.
- An extension adds its own line, such as **Run this test**.

### What changes on screen
- refund.test.ts in Files: a right click on four lines

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, new to a key | Search the docs | Read it beside the words |
| You, writing an extension | Six menus of the app, none of them in code | One more: the lines you point at |

## Press a name in your code to see what it is

An agent's code calls `settle()`, and neither Files nor Changes can tell you what that does. Point at the name to read it, press to go there, or list who uses it.

### The problem
- Only Editor, a separate view, knows names. You open the file there and find the line again.
- An agent changed what a function takes. Who calls it? You search the word and sort by eye.

### With it
- Rest on a name in Files: a card says what it is. `Ctrl` and a press goes there.
- **Who uses it** lists the callers and marks those that changed: **5 uses, 2 changed**.
- In a change, select the name first. Without a language server, it searches the word, and says so.

### What changes on screen
- bank.ts in Files: checkout-fix calls settle(), and you do not know it

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, reading an agent’s code | Leave the file, search, come back | Point at it |
| Your agent, without a language server | Searches words and reads files | Can ask who uses a name |
| You, writing an extension | Start a language server yourself | Ask the one that runs |

## Ctrl+Z still works after you look at another file

You type in a file, look at another one, come back, and `Ctrl+Z` does nothing. With this each open file keeps its own history, as far back as you typed.

### The problem
- Pressing F8 to see the changes, and F8 again, loses the history too.
- So does a reload, after an agent or a formatter wrote the file.

### With it
- Go to another tab, look at the changes, come back: `Ctrl+Z` goes on where you stopped.
- After a reload, one `Ctrl+Z` brings back the text you had before it.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, trying something in two files | Repair the first one by hand | Go back in each |
| You, after the agent wrote over a line of yours | Look for it in Local history | One key |

## Replace in the open file, or only in the lines you select

Files finds a word and cannot replace it: you go to Search, which works on the whole folder. `Ctrl+H` replaces here, one by one, all, or in the selected lines.

### The problem
- A new name for a variable inside one function: four edits by hand.
- You select a word and press `Ctrl+F`. The field does not take it, and you type it again.

### With it
- Select a word, press `Ctrl+H`: it stands in the field, and you type the new one beside it.
- **Replace**, **Replace all (12)**, and **In selection (4)** when lines are selected.
- All of it is one edit: one `Ctrl+Z` takes it back.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, changing a name in one function | Four edits, or a search in the folder | Select the function, replace |

## Edit places from many files on one page

A change needs your words in eleven places of seven files, and you open each one. With this all eleven stand on one page, a few lines each, and you type right there.

### The problem
- Search replaces one text by another. Places that each need their own words, you open by hand.
- After the fourth file you no longer know which ones are done.
- An agent that lists five places for you gives you text, and you do the walking.

### With it
- In Search, press **Open as one page**: every match with the lines around it, under its file’s name.
- Type in any of them. **Save all (7 files)** writes them back, and what you did is ticked.
- Your agent opens such a page: "these five prices are yours to fill in". You type, save and close.

### What changes on screen
- Eleven places of seven files, on one page

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with one thing in many files | Eleven openings, seven tabs | One page, one save |
| Your agent, of any maker | Lists files and lines | Hands you the places, ready to type in |
| You, writing an extension | Open one file at one line | Open any list of places as a page |

## Adjust the page with your own hands, your agent writes it

"A bit more space" takes three rounds and sometimes changes too much. Change space, size and colour on your running page yourself, press Send, and the agent writes exactly that in the code.

### The problem
- You see what is wrong, but words are a poor ruler: how much is "a bit"?
- The agent cannot judge by eye. It guesses a number, you wait, you look, you ask again.

### With it
- Press Adjust above the page and click a part: handles for space and size, colours from your own theme.
- Only the page changes. A list keeps each one through a reload: "Save button: space 8 → 14".
- Send 4 adjustments. The agent finds the code and writes them. It can also hand you a slider to try.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, with a feeling for how it should look | Describe it, wait, repeat | Move it until it is right, once |
| You, no designer | Take what the agent made | Try values, and nothing can break |
| Your agent, of any maker | Guesses a number | Gets the part, the old value and the new one |

### Can a prompt do it?
No. A prompt carries your words. Here you see the result while you move it, and the agent gets exact values.

### What it costs
Medium. It needs the same way into the page as comments on a page.
- Only space, size, colour and text at first. Putting a part elsewhere stays a comment.
- A value can come from a shared style: the agent has to say what else changes with it.

## Draw on one board with your agents

You plan in a chat, and after an hour nobody sees the whole. On a board you and your agents move boxes and arrows, and each box opens its file, ticket or session.

### The problem
- An agent explains five parts and how they talk to each other in sixty lines of text.
- You draw it on paper. The agent never sees the drawing, and builds from its own picture.
- A board in a browser tab knows nothing of your files and sessions.

### With it
- Board is a folder in the sidebar. Press Add to put a file, a ticket or a session on it.
- Say "draw how login works". The agent adds boxes while you move them.
- Comment on a box and press Send: the agent changes the drawing or the code.

### Who it touches
| Who | Today | With it |
|---|---|---|
| You, planning something big | Long answers, and a sketch the agent cannot see | One picture you both change |
| Your agent, of any maker | Writes a diagram as text | Adds, moves and reads the same boxes |
| You, writing an extension | No surface to move things on | A map or a database plan on the same surface |

### Can a prompt do it?
Partly. An agent can write a diagram as text, but you cannot move its boxes, and it never learns what you moved.

### What it costs
Medium.
- Agents place boxes badly, so the board has to lay out what they add.
- Other boards let agents draw. Ours is worth it only because each box opens your real work.
