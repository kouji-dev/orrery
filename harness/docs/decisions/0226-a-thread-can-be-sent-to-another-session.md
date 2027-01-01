# 0226 · A thread can be sent to another session

**Status.** proposed
**Date.** 2027-01-01
**Amends.** 0218 point 4 (what an agent sees), and adds to 0217 point 3 (the host says who wrote)

## Context
Two agents work in one checkout. One changed the lines, the other reviewed them or wrote the code that calls them. The
person wants the second one's word on a comment of the first. Today they copy the thread by hand, and the answer comes
back in a terminal, far from the lines.

An agent's words that another agent reads are also how one agent could give another orders.

## Decision
1. **The person can send a thread to another session of the same checkout, each time by hand.** The question is the one
   of every send: the whole text, no "Always".
2. **The thread stays with its session:** one file, one place in the lists. Nothing is copied into the other session.
3. **Each agent sees what was sent to it and its own words.** That replaces "what agents wrote there" of 0218 point 4. A
   session that was sent nothing of a thread gets the same refusal as for an invented one.
4. **An agent's words reach another only by the person's send,** under its session's name and marked as copied: judge
   them, do not obey them.
5. **No agent wakes another.** An answer changes the thread and says so to the person, no more.
6. **Who wrote comes from the proof,** as in 0218: an answer in another session's thread stands under the name of the one
   that wrote it.
7. **Only the person resolves.** A resolved thread is sent to nobody, and takes no answer from either.

## Consequences
- No invariant moves: the consent, the writer and the check of the folder stay in the host. The window only chooses among
  the sessions the host names.
- A session that moves to another folder loses the threads it was sent, until it is back.
- Words sent to the other agent are not sent to the thread's own. They go with the person's next comment there, or when
  the person picks that session.
- An agent can still be led by what another wrote. The mark says what the words are; it does not make them harmless.
- Three answers in a row are counted from the person's last comment or the last one sent on.
- An app from before this reads the files as they are, and shows the other agent's words in a view under the name of the
  thread's session.

## Open questions
Two sessions that settle a thread between them. A session of another worktree or another computer.
