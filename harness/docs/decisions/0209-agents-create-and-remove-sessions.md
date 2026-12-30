# 0209 · Agents and extensions create and remove sessions

**Status.** proposed
**Date.** 2026-12-30
**Amends.** 0145 part 3 (opening a terminal), 0188 part 5 (no permission question) and, for the first prompt of a session just created, 0153 part 2 and 0197 part 6

## Context
With [0207](0207-sessions-have-an-id-and-four-actions.md) an agent or a view can list, open, show and rename the
sessions the person saved. It cannot make one for a second piece of work, or take away one it made. The user's words
(2026-12-30): "What I meant by opening a session, it means creating a new session", "Opening the dialogue is
meaningless".

## Decision
1. The app owns two more exposed actions: `orrery.session.create` and `orrery.session.remove`.
2. **Create** saves a session and starts it in a tab behind the one in front, with no dialog. It runs a launcher
   installed on this computer, never a shell, on this computer only, in a folder of the sidebar that exists. `path` is
   the folder of one of the person's saved sessions or of an open terminal, that folder exactly; left out, the caller's
   own (an extension's: the home folder). No caller starts an agent whose launcher an extension of the repository declares, in `create` or in `open`, and
   it is not probed for one. `model` and `effort` are values the launcher lists; defaults come from the
   person's own `[new-session]`, never a repository's. No session is made while the list shown is a repository's.
3. **The first prompt is sent with no press** only when all of this holds: the session is in no new worktree; a running
   session of the same agent in the same folder is working or has finished a turn; the text does not start with `!` or
   `/`; its agent has said it takes pasted text; it does not wait for an answer, and the node's guard agrees as it
   writes; nothing in the text is hidden, taken out or out of sight. In every other case the Send question opens. Text sent to a session
   that already exists asks as before. **Undo** stops a prompt not yet sent.
4. **Remove** takes a stopped session out at once, with Undo for the person. It asks in the window first when the
   session runs, was made with its own worktree, has a key Orrery does not know, or the caller's line could not show (the
   person's own Undo, or another caller's delete). It
   never removes a file, a worktree or a branch.
5. **Limits**, for all callers together: 5 creates in 10 minutes and 20 in 24 hours, 3 removes in 10 minutes and 20 in
   24 hours. Past one, the person is asked. A yes to a caller's question, or to one that waited behind another, counts from half a second after it shows; one the person opened takes their yes at once. After a no, calls of that kind over a limit are refused for 10 minutes with no question.
6. **Who did it is said.** A create's line has **Open** and **Undo**, a delete's has **Undo**. Creates of one caller
   share one line while it shows, and so do its deletes: one Undo for all. A restored session whose name was taken
   comes back with a number.

## Consequences
- Any program in a session can start agents that spend the person's plan, with a prompt it wrote and no press. What
  bounds it: the limits, the line, and the new agent's own permission questions.
- One no holds for every caller for ten minutes, and one caller can use the day's twenty.
- The counts are in memory: they start again with the app. No key sets them.
- A caller that can write files can put an agent's own settings in a folder the person works in, then start a session
  there.
- `git worktree add` runs that repository's own hooks, with no press.
- A `path` the caller guessed, with an agent that is not installed, tells by its refusal whether a session works
  in that folder.
- Several creates at once whose prompts need **Send** show one question; the others' prompts are not sent, and their
  `note` says so.
- A save that fails after the worktree was made, or the app closing in between, leaves a worktree with no session.
- Model and effort are not saved with the session: the next start uses the agent's own.
- Past 35 seconds the caller reads that the window did not answer, and the act may still happen.
- Sessions made are plain `[[sessions]]` rows: going back means removing the two actions.

## Open questions
Model and effort in `[[sessions]]`. The limits as config keys. A worktree left with no session.
