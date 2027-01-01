# 0227 · A comment on a spot of a picture

**Status.** proposed
**Date.** 2027-01-01
**Amends.** 0217 point 5 (what a place is), and its format

## Context
The person pastes a screenshot into a session and then describes in words where to look: "the second button, no, the one
under it". The agent reads a picture from its path, so it can be shown the spot, if the spot is drawn on the picture.

A picture is not a text. Its spot cannot be found again once the file changed, a pasted one is removed after 7 days, and a
phone's photo is stored on its side with a note that turns it: a place measured on what the person sees is another
place in the file's own pixels.

## Decision
1. **A spot of a picture is a place:** the file or a label, the picture's id, and x and y in percent from the top left of
   the picture as the person sees it. The id comes from the picture's bytes, so a file that changed is another picture.
2. **The host numbers the spots,** from 1 on each picture. A number is never given twice on one picture, also after its
   comment is gone: the agent may have been told it.
3. **The host keeps the picture** as it was when it was commented on, beside the session's comments, and removes it with
   the last comment on it. The thread says where its spot is as long as it exists.
4. **The host turns and draws.** A view is given the picture upright. At Send the host draws the numbers on a copy, and
   the message has each number, its percents and the path of that copy. A view never writes a picture.
5. **A view gets a picture only where it may read:** in its session's folder with the `read` grant, or the host's own copy
   of one of its sessions.
6. **The file of a session says version 2 once it has such a comment,** and 1 again without one. An Orrery from before this
   leaves a version 2 file as it is and shows none of its comments.

## Consequences
- No invariant moves: the check of the path, the copy, the number and the drawing are the host's. The person still reads
  the whole message before it is sent, with no "Always".
- Everything has a bound: a png or jpg of 5 MB and 40 million pixels at most, 20 pictures a session, 5 in one message.
- When the copy cannot be drawn, the words and the percents go all the same, and the message says why there is no picture.
- The agent must be able to read the path. One in a container or in WSL does not see it, and reads the percents.
- The copies hold what the person's screenshots hold. They stay on this computer, and go with their comments.
- A path in an older message is gone once the comments of that picture are cleared.

## Open questions
A box or an arrow in place of a point. A picture of another computer. A zoom. A message that carries the picture itself.
