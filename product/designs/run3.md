# run3: Orrery's own agent works in the folder you pick

One item: `Fmy4tw6uvbb` (bug, priority 1).

## 1. Problem

- **Who:** anyone who starts Orrery's own agent from New session, on this computer.
- **Today:** the dialog says the agent runs in the directory (or new worktree) picked. The choice never leaves the
  screen: `OrreryTab` asks for session `new`, and the node opens it in its own workspace. The desktop starts its node in
  Orrery's home (`node.rs` `start`), so the agent works in `~/.orrery`: wrong files, wrong git, wrong instructions, wrong
  rules, wrong trust in the banner. Since run2 that folder is closed to its file tools, so it can do nothing useful.
  **run2 and run3 ship together.**
- **Limits:** other clients and older nodes keep working; nothing is typed into or created in the folder; an untrusted
  folder's settings never load.
- **Done:** the agent's file tools, shell, `!`, git, instructions, skills, rules, provider, banner and trust are those of
  the picked folder. Stop and Delete really end it. A folder that cannot be used is said in the tab, with the fix.

## 2. Patterns found

- **Reuse: Orrery's ACP server** (`orrery-cli-core/src/cmd/acp.rs`, `open` and `build`): an editor names `cwd`, absolute; the
  node's setup is cloned, `Hosting::refresh` reads that folder's settings, `host_in` hosts it. In use today.
- **Open standard:** ACP `session/new`, `cwd`: "The working directory for this session. Must be an absolute path."
  (agent-client-protocol-schema 1.15.1, checked 2026-12-27;
  https://agentclientprotocol.com/protocol/v1/session-setup). Zed is a client that uses it.
- **`sessions.new { repo }`:** needs the top of a git repository and makes a worktree by default. New session already made
  the worktree, and a plain folder is allowed, so `repo` does not fit.

Choice: a `folder` on `sessions.new`, served the way ACP's `cwd` is.

## 3. Impact

- **Wire:** `sessions.new` gains an optional `folder`; its answer gains `folder`. Additive.
- **Kept on disk:** `HostRecord.prepared` gains an optional `cwd`. Old rows read as none; an older node ignores
  it. No migration.
- **Code:** `orrery-transport/src/node.rs`, `orrery-node/src/cmd/{repo,node}.rs`, `orrery-cli-core/src/cmd/mod.rs`,
  `clients/app/src/session.rs`, `clients/app/ui/catalog/index.tsx`, `clients/app/ui/panels.tsx`,
  `clients/desktop/ui/{main.tsx,lifecycle.ts,screens/new-agent.tsx}`.
- **Users:** desktop only. The TUI, phone and Cloud do not send `folder`.
- **Decisions:** 0046 §2 (`sessions.new`) is extended, none reversed. 0116 §1 (relative paths start in the session's folder) and
  0164 (sessions in folders) become true for this agent.

## 4. Options

| | solves | fits | speed | security | simple | undo | total |
|---|---|---|---|---|---|---|---|
| A. `folder` on `sessions.new`, app attaches to the id returned | 5 | 5 | 4 | 5 | 4 | 5 | 28 |
| B. `folder` in `Hello` (one round trip) | 5 | 2 | 5 | 3 | 3 | 3 | 21 |
| C. A node per folder | 5 | 1 | 1 | 4 | 2 | 3 | 16 |
| D. `repo` with `session.worktree = false` | 2 | 4 | 4 | 5 | 4 | 5 | 24 |

B puts a start request in every client's handshake. D refuses plain folders and folders inside a repository.

## 5. Decision

A. We give up one extra local round trip when a tab opens.

## 6. Design

A fresh agent attacked the first draft. What it found, checked in the code, is in this version.

**Node**
1. `NewSession.folder: Option<String>`.
2. `repo::prepare_folder(folder, spec)`: refused, each with its fix, when it is not absolute, does not exist, is not a
   directory, or comes with `repo` or `branch`. The rest is what the CLI does in a folder (`layer::locate`, decision 0116 §1):
   `workspace` is the project root found walking up, `cwd` is the folder, both canonical. In place: `made: false`, `source: None`,
   `repo: None`. `Prepared` gains `cwd: Option<PathBuf>`; set means a folder session.
3. `NewSessions::create_with`: a container node refuses `folder` ("it runs in containers: name a `repo`"). The session store stays the
   node's (`state_dir`): nothing is created in the folder.
4. **That folder's settings.** `refresh` already reads provider, rules, skills, instructions and extensions. One new function in
   `cli-core`, `apply_layers(&mut Setup, &ResolvedConfig)`, which cannot exit, ask or print, sets the rest: consent, named parts,
   driver, router, routes, tree, timing, extension parameters, deferred groups, placements, MCP servers. `setup_from` and folder
   sessions both use it. `orrery.toml` is read only when the folder's own layer loads (`loads_workspace_layer`).
   The node's `--consent` still wins, held to the managed ceiling (`clamp_consent`).
5. A folder whose settings do not resolve is **refused** with the file and line, when starting and when resuming: a session in a
   folder never runs on other rules than that folder's. The kept row stays, so the session resumes once the file is fixed.
6. `Hosting::host_in_as`: the session's `ConfigSource` takes the session's own `workspace` and `cwd`, and the banner's `trusted` is asked for
   that workspace. The node's default session keeps the folder the node was started from. Fixes `!`, `/model`, the file picker and trust for ACP and
   worktree sessions too; their banner may now say untrusted, which is the truth.
7. `started_value` answers `folder`, what the node really used. An older node leaves it out.
8. **Ending a session stops its agent.** Today `sessions.end` only takes it off the table: a running turn goes on. `on_end` now closes
   what runs (`close_all`), waits for it (`settle`, at most `SETTLE`, 2 s), lets the kernel go (`evict`, no longer Cloud only), then removes
   what the node made. `sessions.end` answers after that, off the runtime's own threads.

**App (`session.rs`)**
9. `orrery.session.open { key, session?, folder? }`. With `folder` and session `new`: the app picks the id (`NewSession.session`), asks
   `sessions.new { session, folder }` on the same node it attaches to, then attaches to that id.
10. No `folder` in the answer: the node is older. End that session and say so, naming the app's own way to restart the node.
11. `orrery.session.close { key, end? }`: `end` also ends the session on the node and answers when it is over. A tab closed while it
    opens, an attach that fails and a start that timed out end that id too, so nothing runs unseen.
    The node answers "no session" while it still builds one, so the end is sent after the start's answer; after a timeout it is
    tried again for up to a minute.

**Screen**
12. `OrreryTab` takes `folder`; `main.tsx` passes the tab's `cwd`. The tab's present failed state shows a refusal. No new screen, no mockup.
13. `closeTab` ends an `orrery` tab's session (`end: true`), as it closes a terminal, and returns a promise. Stop, Delete session and Edit
    session go through it (closing a pane closes the view only, decision 0167); `lifecycle.close` waits for it, so the worktree is free before git removes it.
    Quitting the app ends nothing.
14. **Stop asks first while the agent works or waits for you**, as for every other agent. The tab's `status` follows its session's
    state (`working`, `needs-you`, `idle`) instead of always counting as running, so the question, the rail and Stop agree.

**Trust boundary:** the client (this computer, or the same account through the relay) names a folder; the node checks it. It gives
no new power: the same client can open a terminal in any folder. The folder's files count only once it is trusted. Nothing prompts
on a node.

**From the code review:** an ended session refuses new work from a client that is still attached; Delete keeps the session and its
worktree when the agent did not end; every end has a time limit; rules follow whether a profile was named, at start and at
resume; a network path is refused before the disk is touched; trust is stored for the project root.

**Failures:** folder deleted between picking and opening: refused. Two tabs on one folder: two sessions, as two terminals. Folder
deleted later: tools fail with the path. Node stops halfway: the tab says it is not attached. End not answered: the tab closes
and says so.

**Not in this change:** a reopened desktop session, or one open when the node is restarted, starts a new conversation, as today, and the
earlier one stays on the node, idle (own item); the node's `--system-prompt`,
`--append-system-prompt` and `--reasoning` do not reach sessions started later, as today (own item).

## 7. Shared patterns

"A session's settings come from its own folder": `apply_layers`, used by `setup_from` and folder sessions. Worktree and ACP sessions move to it
in an item of their own.

## 8. Tasks

- **T1 (node):** 1 to 8, with tests. Files under `harness/core/crates`.
- **T2 (app and screen):** 9 to 14, with tests. Files under `harness/clients`. Shares no file with T1; built at the same time.
- **T3:** `docs-site/use/desktop.md` (with Limits), the `sessions.new` reference if there is one, `product/patterns.md`.

## 9. Targets

Tests:
- node: a session on a plain folder has it in the banner and the answer; the shell or a file tool works there by relative name; ending it
  leaves the folder as it was and nothing new in it.
- node: a subfolder of a repository: root is the repository, relative names start in the subfolder.
- node: refused for relative, missing, a file, with `repo`, on a container node, and for settings that do not resolve.
- node: a trusted folder's settings apply and the banner says trusted; an untrusted folder's do not and it says untrusted.
- node: after a restart the session resumes in the folder with its settings; with a broken file it is refused, and works once fixed.
- node: ending a session while a command runs stops the command, and the folder can then be removed on Windows.
- app: opens in the folder; an older node's answer ends the session and says so; a refusal reaches the tab; a tab closed while opening
  leaves no session.
- screen: Stop, Delete and Edit end the session before going on; Stop asks first while the agent works, not when it is idle.

Speed: opening takes at most 50 ms more than today's `new`, measured here. Ending an idle session answers within 200 ms.
Security: a `folder` is checked before it is used; an untrusted folder's settings are not read.

## 10. Way back

Stop passing `folder` from `main.tsx`: the app is as before. The field is optional everywhere.

## 11. What changed

One item (`Fmy4tw6uvbb`). **Stop all and quit** ends Orrery's own agent too, one whose start failed included; the question before closing the window counts it while it runs.

- `docs-site/automate/wire.md`
- `docs-site/use/desktop.md`
- `docs-site/work-safely/trust.md`
- `harness/clients/app/src/node.rs`
- `harness/clients/app/src/session.rs`
- `harness/clients/app/src/sessions.rs`
- `harness/clients/app/tests/orrery_session.rs`
- `harness/clients/app/ui/catalog/desktop.tsx`
- `harness/clients/app/ui/catalog/index.tsx`
- `harness/clients/app/ui/panels.tsx`
- `harness/clients/app/ui/state.ts`
- `harness/clients/app/ui/wiring.ts`
- `harness/clients/desktop/tests/orrery_session.rs`
- `harness/clients/desktop/ui/bits.tsx`
- `harness/clients/desktop/ui/lifecycle.ts`
- `harness/clients/desktop/ui/main.tsx`
- `harness/clients/desktop/ui/menus.test.ts`
- `harness/clients/desktop/ui/menus.ts`
- `harness/clients/desktop/ui/screens/confirm.tsx`
- `harness/clients/desktop/ui/screens/new-agent.tsx`
- `harness/clients/desktop/ui/shell.ts`
- `harness/core/crates/orrery-cli-core/src/cmd/mod.rs`
- `harness/core/crates/orrery-cli-core/src/control.rs`
- `harness/core/crates/orrery-cli-core/src/flows.rs`
- `harness/core/crates/orrery-cli/tests/handoff_two_nodes.rs`
- `harness/core/crates/orrery-cli/tests/node_sessions.rs`
- `harness/core/crates/orrery-harness/src/build.rs`
- `harness/core/crates/orrery-harness/src/lib.rs`
- `harness/core/crates/orrery-mcp/src/health.rs`
- `harness/core/crates/orrery-node/src/cmd/cloud.rs`
- `harness/core/crates/orrery-node/src/cmd/containers.rs`
- `harness/core/crates/orrery-node/src/cmd/handoff.rs`
- `harness/core/crates/orrery-node/src/cmd/handoff/tests.rs`
- `harness/core/crates/orrery-node/src/cmd/node.rs`
- `harness/core/crates/orrery-node/src/cmd/node_sessions.rs`
- `harness/core/crates/orrery-node/src/cmd/repo.rs`
- `harness/core/crates/orrery-runner/src/watch.rs`
- `harness/core/crates/orrery-transport/src/node.rs`
- `harness/core/crates/orrery-harness/tests/ended.rs`
- `harness/core/crates/orrery-cli/tests/workflow.rs`
- `design/desktop/desktop.dc.html` and the two copies of `components/bundle.js`: the board "closing, an agent did not stop"
