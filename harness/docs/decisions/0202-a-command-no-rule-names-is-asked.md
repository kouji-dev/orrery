# 0202 · A command no rule names is asked, and "always" is that command

**Status.** proposed · 2026-12-28
**Date.** 2026-12-28
**Amends.** [0132](0132-a-shell-command-is-asked.md) §2 and §8; [0198](0198-an-allowed-command-is-allowed-in-the-workspace.md) §5

## Context

By 0132 §2 a list of commands replaces the built-in ask. Someone who allows `git`, as the docs and our own refusal advise, sees every other command refused
from then on. Trusting one command made the agent less able. Writing `ask = ["spawn(*)"]` beside it does not help: an ask is read before an allow, so `git` is
asked again. And "allow always" on one command allowed every command, because an answer was kept for the rule and the rule was all of them. Claude Code and
OpenCode ask for a command no rule names.

## Decision

1. **The built-in ask before a command is read last**, after every allow. A command a rule allows runs, one it does not name is asked. Every other rule keeps its
   place: a deny first, then an ask somebody wrote, and the built-in asks of the git tools before `tool(*)`.
2. **A managed or an organisation's list stays closed.** When such a layer allows or asks about commands, what the lists leave out is refused. A closer layer
   can still add an `allow`, as before.
3. **`shell = "listed"`**, in any layer, says the same for one's own list: only the commands the rules name, nothing asked.
4. **With nobody to ask, nothing changes.** `run -p` refuses, and names the rule. `--consent always` answers what is asked, and does not add a command to a list:
   what the list leaves out is refused, also when a sub-agent's or an extension's own rule asks before it, or a rule asks before one part of a chained line.
5. **"Allow always" on a command is that line in that folder**, for the session, also when the rule that asks covers more. "Deny always" is that line in every
   folder on the built-in ask, and the whole rule when somebody wrote it. A command that runs in a folder below the workspace says so.
6. **An extension's own program beside a list is asked.** Without a list it starts as before (0132 §8). Before this it was refused, and it still is
   where the list is closed (2 and 3): there its full path has to be allowed.
7. **`x *` covers `x` alone** in every list: `git *` is `git` and `git log`, never `gitk`.

## Consequences

- Nothing an agent starts goes from refused to allowed, except the bare command of 7. It goes from refused to asked.
- **A list that was closed is open to a question now**, without a word at the update: the release notes say it, and `shell = "listed"` closes it again. An older
  Orrery does not know that word and refuses the file, naming the key.
- **A session nobody watches** waits 60 seconds for each such question, and a node puts a session to sleep after three. There `shell = "listed"` or
  `consent = "never"` is the setting.
- One key no longer allows every command for a session. `allow = ["spawn(*)"]` or `--consent always` does.
- A sub-agent's own list stays closed: its rules only narrow. One answer holds for the sub-agents too.
- "Always" compares text. The same line can still do something else later, when a script it names has changed.
- A chained line still needs `spawn(*)` or an answer.
- Cloud's settings page does not offer `listed` yet.
