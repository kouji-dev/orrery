# run2: Orrery's home folder and agent tools

## Fmy4tw6ynzd: keep the agent's file tools out of Orrery's own folder

### 1. Problem

- **Who:** anyone whose session has Orrery's home inside its working folder: started in the home folder of the person,
  above it, or in `~/.orrery`.
- **What:** the floor allows `read(./**)` and `write(./**)`, so the file tools reach the config, the trust answers and the stored
  sign-ins without a question. Seen on the real program, with a throwaway home, on 2026-12-26.
- **Limits:** decided in core; no new question to the person; a node's sessions work in `~/.orrery/node/workspaces` and must keep
  working; the `.orrery` of a project stays open; a check gets no slower.
- **Done:** the same try gets no key and changes no file, the refusal says why and what to do, and a session in a project or in a
  node's workspace works as before.

### 2. Patterns found (checked 2026-12-26)

| Candidate | Fits | Does not |
|---|---|---|
| **Protected paths**, [Claude Code](https://code.claude.com/docs/en/permission-modes#protected-paths): its own settings folder, worktrees excepted, decided before allow rules | The whole problem | Asks or denies by mode, and covers writes only |
| **Protected paths**, [Codex](https://developers.openai.com/codex/agent-approvals-security): `.codex` and `.git` read-only inside writable folders | Proves the default | Writes only |
| What we have: the network path refusal in `outcome` (`engine.rs`), the views' `guarded` (`view.rs`) | The place and the form | Views only, and matches the path as written |

Choice: protected paths, where the network path refusal is. Reads too: our folder holds the stored sign-ins.

### 3. Impact

- **Code:** `orrery-policy` (`engine.rs`, `match.rs`, one small new `home.rs`), `orrery-harness` (`broker.rs`, `mods.rs`).
- **Reaches by itself**, since all ask the engine: read, write, edit, grep, glob, ACP agents' file work, skills' scripts, mods' feeds,
  sub-agents, `permissions explain`.
- **Not touched:** what Orrery reads for itself (config, skills, agents, `AGENTS.md`), extensions' own processes (`agents.write`, their data
  folder), the shell.
- **Users:** no rule opens Orrery's folder to the file tools any more, except the open parts in 6. Who keeps `~/.orrery` as a link into a
  dotfiles repository changes those files with `orrery`, an editor or a command they allow. In a session started in `~/.orrery` itself almost every file is refused, with the reason.
- **Data, wire, manifest:** none. Works the same on Windows, macOS and Linux.
- **Invariants:** 1 and 2 hold, more strictly. Decision 0132 (the floor) stands: its text is unchanged.

### 4. Options (1 to 5)

| | Solves | Fits | Speed | Security | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| **A. The engine refuses, whatever the rules, except a short list of open parts** | 5 | 5 | 5 | 5 | 5 | 5 | 30 |
| B. The engine refuses, unless a rule names the folder | 5 | 4 | 5 | 4 | 3 | 5 | 26 |
| C. A `deny` in the floor | 3 | 4 | 5 | 3 | 5 | 5 | 25 |
| D. A check in the broker's `read` and `write` | 3 | 2 | 5 | 3 | 4 | 5 | 22 |
| E. Ask the person | 3 | 3 | 5 | 2 | 3 | 4 | 20 |

- B was the first choice. The review showed its cost: a rule for one path takes the floor's `read(./**)` away, so following the refusal locks the person
  out of their project; a Windows path as printed is not valid TOML; a linked home never matches a written pattern.
- C: a layer that names `read` replaces the floor, and a deny cannot let a node's workspace in.
- D: `permissions explain` and scripts would say something else.
- E: "allow always" is kept per rule, so one yes opens all.

### 5. Decision

A, the same form as the refusal of network paths. We give up: nobody can open the folder to the file tools with a rule.

### 6. Design

- **`home.rs`** (new, in `orrery-policy`): `Homes`, Orrery's folders as `normalise_path` gives them (links, `..`, short names and case settled).
  - `Homes::current()`: `ORRERY_HOME` when set, against the folder of the process when relative, and always `~/.orrery`, since a dev run must not
    reach the installed one's keys. An unknown or empty home is skipped, never "everything".
  - `closed(&self, aspect, normalised) -> bool`: the path is a home or below it, and not in an open part.
  - Open to read and write: `node/workspaces/`, where a node's sessions work. Open to read: `AGENTS.md`, `agents`, `extensions`, `mods`, `skills`,
    and `output`, `tasks`, `tmp/paste`, which a session started in the home folder is told to read. "Open" means the rules decide, as today.
- **`ResolvedRules`** holds the `Homes`, set in `PolicyBuilder::new`; `PolicyBuilder::homes(paths)` replaces them in tests.
- **`outcome`** (`engine.rs`): right after the network path check. It resolves the path once and hands it to every `first_match`, which took it anew
  for each subject. Refusal: `` `read(<path>)` is inside Orrery's own folder, which holds the settings, the sign-ins and what is trusted: no rule opens
  it to an agent's file tools. Change settings with `orrery` itself ``.
- **`check_granted`** turns "no rule" into allow: a refusal by `outcome` for a path must stay one.
- **`refused_without_rule`** (`broker.rs`): also true for such a path, so an agent over ACP is told no and the person is not asked. `mods.rs` shows
  the engine's reason.
- **`resolve_existing_prefix`** (`match.rs`): a `..` after a part that does not exist made it give up on links, so `link/nope/../x` was judged as inside
  the workspace and written where the link points. On Linux and macOS this leaves any workspace, not only for this folder. Fix: a `..` removes the
  missing part before it, and resolving goes on.
- **`grant_with`** (`gate.rs`, found while testing): a session started in Orrery's folder, which is where the desktop app starts its node, lost the
  `read` and `write` of every extension at load, the session store included. Such a target now counts as granted at load when the
  session itself is in that folder, unless a deny names it, and each call is refused with its reason.
- **After the review:** `resolve` replaces `resolve_existing_prefix`: it follows a path part by part, so `missing/../link/x`, a link to a file that is not
  there yet, and a `\` in a name (Linux, macOS) no longer hide where a path leads. `LocalBroker` refuses a name that is not valid text.
- **After the second review:** what is opened is what was checked. `real_path` gives the file with its links followed, and `LocalBroker` and mods' feeds open
  that one. So a write through a link changes the file it leads to and leaves the link (before, an atomic write replaced the link), a relative path is
  below the workspace, and a path too long to follow opens nothing. A deny or an ask also holds for the name as written and for the link itself (`Names`). Windows streams (`file:name`) and new names
  Windows would change (a last space or dot) are refused. `Os::plain` is for comparing only (`key`): the opened path keeps its `\\?\`.
- **`view.rs`** keeps `guarded`, which matches the path as written: a view has no open parts to write.
- **Failure paths:** home made after the start: settled from its nearest existing parent. Two sessions: no shared state. A huge tree: one text
  comparison an entry.
- **Trust:** trusted: the person and `orrery`. Not trusted: the model, a repo's config and links, the path as written. They meet in `outcome`.

### 7. Shared patterns

"Orrery's own folder is closed to file tools": `Homes` in `orrery-policy`, asked in `outcome` only. Goes into `product/patterns.md`.

### 8. Tasks

One change, in order: `resolve_existing_prefix`; `home.rs` and `engine.rs`; `broker.rs` and `mods.rs`; docs.

- Docs: `docs-site/use/permissions.md` (the floor, and Limits), `docs-site/work-safely/trust.md` (running from the home folder).
- No mockup and no clip: no screen changes, a refusal is drawn as today.

### 9. Targets

- **Tests** in `orrery-policy/tests/home.rs`: read and write refused with the floor, with `read(*)` and with a rule naming the folder; the open parts,
  read and write; a project's `.orrery` open; a neighbour such as `.orrery-dev` open; a link, `..` and another case refused; a sub-agent the same;
  `check` and `explain` agree. A test for `link/nope/../x`. One in `orrery-harness` for `check` answering deny.
- **Real program:** started in the home folder and in `~/.orrery`, no key reaches the model and no file changes; a project works as before.
- **Speed:** a grep over 20,000 files within 5% of today.
- **Security:** a fresh agent finds no way round through the file tools.

### 10. Way back

Remove the check in `outcome`. No data changes, so nothing to convert.

### Limits to document

- The shell is not covered: a command the person allows can read the folder. That is why it is asked.
- A file in the folder that is a link counts as being where it points. Hard links are not seen.
- `node.workspaces` set to another place inside `~/.orrery` is closed too: put it outside, or leave the default.
- In a session started in `~/.orrery` almost every file is refused. Orrery's own agent in the desktop app works there until Fmy4tw6uvbb is built.

### Files

- `harness/core/crates/orrery-policy/src/`: `home.rs` (new), `match.rs`, `engine.rs`, `lib.rs`; tests `home.rs` (new), `network_paths.rs`
- `harness/core/crates/orrery-broker/src/`: `lib.rs`, `gate.rs`; tests `names.rs` (new), `degrade.rs`
- `harness/core/crates/orrery-harness/src/`: `broker.rs`, `mods.rs`; test `ext_broker.rs`
- `docs-site/use/permissions.md`, `docs-site/work-safely/trust.md`, `product/patterns.md`
- `scripts/loops.test.mjs`: not part of the item. Its throwaway repo converted line endings on Windows and failed.
