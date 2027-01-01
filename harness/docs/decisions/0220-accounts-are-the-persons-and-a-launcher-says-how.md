# 0220 · Accounts are the person's, and a launcher says how an agent has two

**Status.** proposed
**Date.** 2027-01-01
**Amends.** 0148 (what a launcher declares), 0205 §6 (which variables a launcher names), 0207 (the keys of a session's
row), 0209 §2 (what a created session runs on), 0213 (which account is asked)

## Context
A person has a private and a work plan of one agent and wants both at the same time. Claude Code, Codex and pi keep their
settings, conversations and sign-in in one folder that a variable moves, so a second folder is a second account. That was
built with no decision of its own; points 1 to 6 write it down. GitHub Copilot and Gemini CLI move their folder too, but not
their sign-in: two folders there would show two names for one account.

## Decision
1. **An account is a row of the person's own file:** `[[new-session.accounts]]` with an agent, a name and a folder of its
   own. A repository's rows are dropped. The usual account needs no row; one may name it.
2. **The launcher says how,** in `[provides.accounts.<id>]`: the variable of the folder, the usual folder, what asks whether
   it is signed in, and the variables that would win over it, which an added account does not get. It names no account.
3. **A session never starts on another account than its own.** What cannot be had opens nothing, and the pane says why and
   what to press. New session picks no other in place of one that cannot be used.
4. **Orrery never reads a sign-in.** The agent asks for it in its own terminal, and says itself whether it is signed in.
5. **Two accounts are proved apart before one is added:** with an empty folder the agent must say that it is signed out.
6. **A session an agent creates** is on the caller's account, else the folder's; for another one the person is asked. What
   the app itself asks an agent goes to the usual account, and nothing of a session on an added one is sent.
7. **An agent whose sign-in does not move has accounts by key.** Its launcher names the variable the CLI reads a key from
   (`key`); the row says where the key comes from: a command, run without a shell, or `$NAME`, a variable. Never the key.
8. **The key is got at each start and kept nowhere:** not in the file, a log, the window, an answer or an event. It goes in
   the one request that opens the terminal. A command has 10 seconds. When it fails, the program's name and the first line
   of its error output are said, masked; its output never is.
9. **Two keys are compared before one is added:** every account of that agent is asked for its key at once, and the same one
   twice, or the one in the app's own variable, is refused.
10. **A node says that it takes a key** (`terminal.open.account.key`) before the app gets one.

## Consequences
- The key is in the environment of everything the agent runs. That is how both CLIs take one.
- The same person twice is not noticed when the keys differ, nor when the usual account is signed in as that person.
- A command of the person's file runs at each start of such a session. The file is theirs, as `[[shells]]` is; a
  repository's has no say.
- An older app calls a row with `key` wrong and does not start its sessions. With a newer extension an older app drops the
  launcher's table: that agent has one account, with a warning.
- Gemini CLI asks how to sign in the first time in a new folder. With its Google sign-in, one for the whole computer, the
  header names the wrong account: the docs say to pick the API key.
- Cursor has no accounts.

## Open questions
- The variables of GitHub Copilot and Gemini CLI were written without running either CLI with two accounts, and without
  their makers' pages at hand. Both are to be checked before a release.
- A key could be kept in the system's own store in place of a command or a variable. Nobody asked for it yet.
