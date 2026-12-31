# 0217 · Comments are threads of a session

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0153 §1 and 0197 §3 (a send of comments shows its text and asks each time, "Always" or not)

## Context
Review keeps the person's comments in a queue of its own. A comment is gone once it is sent, nobody can say whether it
was answered, and another view that wants one on its page has to build the box, the store and the message again. A view
that takes the words can also change them, or write some and call them the person's.

## Decision
1. **A comment belongs to a thread, and a thread to a session.** One store of the app's, a file for each session, on
   this computer. The person's words stay until they resolve the thread and clear it: a send only marks them sent.
2. **The app draws the box, the card and the list, and takes the words itself.** A view says where a comment may go and
   draws its marks. It opens the box only while it has the keys, and never hands over words or gets them back as an
   answer.
3. **The host says who wrote.** The person, an agent's session or an extension, from the caller, never from the input.
   A view reads the words of a file's thread only if it may read the workspace, or on a place of its own.
4. **Only the person resolves,** and no action of the app does it. Unsent words in a resolved thread are kept and wait
   for nothing.
5. **A place is a file and lines with their text, a thing of an extension, or the whole work.** It is found again by its
   text. When it is not there once, the app says so: it never points at a line that only looks alike.
6. **A thread is never closed or hidden because the code moved.**
7. **Every send of comments asks,** with the whole text in the panel and no "Always". What was copied from a file, a
   ticket or a page is marked as copied, line by line.
8. **Sent words are never changed or deleted.** What changed is written as an answer.
9. **What does not read is never written over.** A session's file that is damaged, or that a newer Orrery wrote, is
   named in Comments with its path, and stays as it is.
10. **Review's queue becomes threads, once,** when an updated Review first runs. A comment whose session is gone is
    kept and shown in Comments, to copy.

## Consequences
- A deleted session's threads go with it. Its file stays a day, so an Undo brings them back.
- 1,000 threads a session, 200 comments a thread, 4,000 characters a comment. Past each, the write is refused with what
  to do, and nothing is dropped. One message holds 20,000 characters: the rest waits for the next one.
- Every write saves the session's whole file and waits for the disk. Past 8 MB the file takes no new words; resolving,
  sending and clearing still work.
- In a session on a network share the app does not look whether a line still stands, and an absolute path is compared as
  it is written.
- The threads are on one computer: not in the repository, not in Cloud, not on the phone.
- An app that closes between a send and its mark leaves the comments "to send": the person decides.
- What had the keys used to be known only when the shell gave them. The window now sees a press in a view, so the check
  in point 2 holds; a view that focuses itself has not been pressed. A press inside a web page is not seen. On Linux a view can open a box only after the shell gave it the keys.
- A comment Review queued before the update has no writer on record. It shows as Review's, and says it was moved.
- The same words queued twice by Review for the same place, with no time on them, are one comment.

## Open questions
An agent that answers in a thread, and how it reads one. A thread shared with a team, or with a pull request.
