# Run 6: an allowed command covers only that command, not another folder or a file read with `<`

Item: `Fmy5jpsxx7v` (security, holds `Fmy5jpt114y`).

## 1. Problem

- A person allows one command, `allow = ["spawn(git *)"]`. The agent chooses the folder it runs in (`cwd` of `bash` and
  `tasks.start`), and no rule and no question ever sees that folder.
- Reproduced with the real program: `git hi` with `cwd` set to another repository ran the program that repository's config names.
- `git hash-object --stdin < file` is covered by the same rule: any file is read into an allowed command. `>` is caught, `<` is not.
- Asked at a terminal, the question shows the command and not the folder. `a` (always) then covers every folder.
- **Done:** a rule that names a command holds in the workspace. Elsewhere the command is refused or asked like any other, with
  the folder shown, unless a rule names the folder or allows every command.

## 2. Patterns found (2026-12-27)

- OpenCode has a permission of its own for it, `external_directory`, asked by default: https://opencode.ai/docs/permissions
- Codex ties approval to the workspace: https://developers.openai.com/codex/agent-approvals-security
- Why the folder matters: a repository's git config names programs git runs (2026 advisories on several agents):
  https://labs.cloudsecurityalliance.org/research/csa-research-note-gitspawn-ai-coding-agent-rce-20260903-cs/
- Ours: views refuse a folder outside the workspace (`check_exec_cwd`); a sub-agent's allow list does too
  (`allowlist.rs`); the rule grammar already has `param:key=glob` for one named input.

## 3. Impact

- `orrery-policy`: `call.rs`, `match.rs`, `engine.rs`. `orrery-harness/src/broker.rs`, both starts. `orrery-cli-core/src/cmd/permissions.rs`
  (`explain`). `orrery-ext-acp/src/client.rs`. Docs: `use/permissions.md`.
- No wire change, no config key: `param:cwd=` is the existing rule form on a new input.
- People: a narrow allow no longer covers another folder, nor a line with `<`. No screen changes; the question's text names the folder.
- Decisions: 0132 §2 (`allow = ["spawn(git *)"]` allows `git`) becomes "in the workspace". 0041's Always is kept per rule, now also
  per folder. Written as decision 0198, proposed.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| A. A second check, `read(<folder>)`, before the command | 3 | 3 | 4 | 3 | 4 | 5 | 22 |
| B. The folder is an input of the call, matched with `param:cwd=` | 5 | 5 | 5 | 5 | 4 | 5 | 29 |
| C. Refuse any folder outside the workspace | 4 | 4 | 5 | 5 | 5 | 2 | 25 |

## 5. Decision

**B.** One question, not two; the grammar is there. A gives a right to read files, which says nothing about running programs there.
C takes away a use people have (`git log` in a second project).

## 6. Design

- `PendingCall::in_folder(folder, roots)`: the input `cwd` is the folder's real path, and `elsewhere` says whether it is in none of
  `roots`. Set for a folder in the workspace too, so a deny can name one. The pattern is a path, as in a read rule.
- `PolicyBroker`, one function for both starts: a folder the call names is resolved with `real_path` against the workspace,
  a network or device path is refused before it is touched, and the command starts in the resolved folder, the one that was checked.
  `roots` are the rules' root and the workspace of this broker. No folder named: the workspace, no check.
- `Compiled::matches_in`: an **allow** on `spawn` does not match a call with `cwd`, unless it allows every command (`spawn(*)`) or has a
  `param:cwd=` that matches. A `re:` allow too. Denies and asks match as before, wherever the command runs.
- The question and the refusal start with the folder, so a narrow bar never cuts it. The audit line names it. The suggested rule is
  `spawn(git *, param:cwd=<folder>)`; none when the folder's name holds a character of the grammar.
- An "always" is remembered for the rule and the folder: `a` in the workspace covers every command there, and another folder asks
  again. "Deny always" holds everywhere.
- `chained`: `<` makes a line chained, as `>` does.
- ACP: every text in the input of a step, beside its command, is read as a path, links followed. One that may be outside the
  session's folder is never allowed by a rule alone: the person decides, and the question names it. Its terminals go through the broker and get the check.
- `orrery permissions explain "spawn(git status, param:cwd=../other)"` answers what a run does.

## 7. Shared patterns

`patterns.md`: "A command is checked with its folder".

## 8. Tasks

1. Tests: the real program (written, fails), matching, always, explain, tasks, a link, ACP.
2. Policy, then the broker, then explain and ACP.
3. Docs, decision 0198, `patterns.md`.

One person's work: the parts share one interface.

## 9. Targets

- Each new test fails before and passes after.
- With `spawn(git *)`: another folder refused, the workspace and its subfolders run, a link in the workspace that leads out refused,
  `<` refused. With `param:cwd=` or `spawn(*)`: runs.
- No cost for a command that names no folder; one path resolved for one that does.

## 10. Way back

Undo the commit. Nothing is stored.

## Limits

- The text of a command can name another folder itself (`git -C /other status`, `make -f /other/Makefile`): a narrow allow covers it. A rule
  matches text; allow narrower lines for tools that can.
- A program the workspace itself plants (its own `.git/config`, its scripts) is run by an allowed command: trust covers that.
- `<` inside quotes counts as a redirect, as `>` does.
- An extension's own start passes the default ask in any folder (0132 §8): the grant at install stands behind it.
- Graders run in their case's folder, below `.orrery` of the workspace: inside. A `cwd` a case sets elsewhere is refused.
- Between the check and the start, someone else on the machine can replace a folder on the path. The same as for files.
- A skill's script starts in the skill's folder, chosen by Orrery, and is not asked about its folder.

## Attacked before building

A fresh agent read this design. Taken: a deny names a folder of the workspace too; the folder is matched as a path; a folder that
leads nowhere is refused; an ACP step that names any outside path is asked. Not taken: a tool answered "always" while `spawn(*)` is
allowed (that rule allows every folder), and `re:` allows on chained lines (`re:` rules are off by default).

## Changed by the review (B7)

- ACP read only top-level texts, by their form: a link, `~/other`, a nested folder passed. The question did not name the folder.
- A link or a mapped drive could lead a command to a network path: refused outside the workspace; in a workspace on such a drive the
  command starts under the drive's letter, since `cmd` starts in no network path.
- A folder whose real name is not valid Unicode is refused. No rule is suggested for a name a rule cannot hold.
- The refusal starts with the folder too, and `explain` refuses a folder that leads nowhere.
- Not changed: resolving the folder on the async thread. A file's check has always done so, and it takes under 0.1 ms.
- The one-row question can still cut the end of a long line: `Fmy5oi31zmt`.
