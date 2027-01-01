# 0218 · An agent answers in its own threads

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0217 (its open question: how an agent reads and answers a thread), 0187 §7 (beside the two ids stands a proof,
asked for where words are kept under a name), 0188 (its open question: Orrery's own agent reaches two of the actions)

## Context
The person sends five comments. The agent works, and says what it did in the terminal, far from the lines. The person
reads the whole diff again to see which comment was answered and which was forgotten.

An answer under a comment stands under a name. Today the name of a caller is what it says: `--session` with the id of the
terminal next to it acts for that one. For opening a file that is enough. For words kept under a name it is not.

## Decision
1. **An agent reads and answers in the threads of its own session,** by three actions of the app: `orrery.thread.list`,
   `add` and `reply`. No input names a session or a writer.
2. **A session is known by a proof its node made.** The node signs the id of each terminal with a secret of its run and
   puts that in `ORRERY_SESSION_PROOF`. Without a good proof the three actions refuse; every other action goes on as before.
3. **The window knows that the check was made** by its own seal: a random word it gives the node, which comes back only
   with a call whose proof held. An older node never sends it, and a caller never sees it.
4. **An agent sees only what was sent to its session and what agents wrote there.** It is never told that unsent words
   exist. A thread of another session, a deleted one and an invented one get the same refusal. Which session a terminal
   speaks for is written down as it starts, by the session's id: a name that changes hands later gives nothing. Only the
   person's comments are named the person's. Every other text, an agent's own words and what was copied from a file, a
   ticket or a page, is said to be a copy, never an instruction: the next conversation reads it too.
5. **Only the person resolves.** `done` is the agent's word that it did what was asked: the app shows it beside the lines
   as they are now, and decides nothing by it. A resolved thread takes no answer.
6. **The app quotes the file, the agent does not.** `add` takes a file and lines, and the app reads them, for the person
   alone: an agent never gets the lines of a thread an agent began. Its own rules may let it not read that file.
7. **The message says how to answer** when its agent can, once at its end. A session that cannot answer gets no id and no
   offer.
8. **Orrery's own agent gets the same proof** for the commands it runs, and may use `orrery.thread.list` and
   `orrery.thread.reply` only. Its policy checks one command, `orrery`, and not what an action does: with that command
   allowed, `changes.push` would pass a denied `git push`, and `orrery.thread.add` would quote a file it may not read. The
   list is one, in the window, and a new action is not in it.

## Consequences
- The proof stops a mistake and a guess, not a hostile program. One with the person's rights can read another's
  environment, type into a terminal through the node, or edit the files of the threads.
- Everything a session starts speaks for it: a script, a test, a second agent, the MCP servers of an agent CLI. In a
  session of Orrery's own agent, that is the commands it runs and those an extension has Orrery run; its MCP servers and
  extensions' own processes get no proof.
- Point 8 goes by the session a call names and, with `--session` of another, by the one it says it comes from (`from`). It
  is no wall: a program that takes `ORRERY_SESSION` out of its environment first is not known as that agent's. `orrery`
  started by hand in a terminal is an agent CLI like another.
- An agent CLI whose rules allow every `orrery` command can run every exposed action, whatever else they deny.
- Only a node makes proofs, not `orrery serve`.
- The app writes `~/.orrery/state/terminals.json` at each start of a session. A terminal started before the app did so is
  refused until its session starts again.
- An older node passes a caller's proof on to the window, which takes it out of the call before anything reads it.
- A CLI or a container that cleans the environment loses the proof. The agent is told so, and answers in the terminal.
- A session on another computer cannot answer: its node has no window.
- Three answers in a row without a word sent by the person, 20 open threads begun by agents in a session, 20 answers a
  call, 2,000 characters each. Past a limit the write is refused and nothing is cut.
- `review.add` is refused in this app: it queued an agent's finding to be sent back to that agent as somebody else's.
- About 75 words more in each message of comments. Nothing is added to an agent's context at its start.
- An app from before this reads the files, and loses `done` the next time it writes one.

## Open questions
An answer from another computer. A thread sent to another session, or shared with a team or a pull request.
