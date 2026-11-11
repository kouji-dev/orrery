# 0038 · Docs clips speak, sound alike, and every demoable feature has one

**Status.** accepted, settled with the user on 2026-11-10
**Date.** 2026-11-10
**Amends.** [0036](0036-videos-from-scripts.md) §6 (a docs clip was silent; the docs build made it a muted video with
no way to hear it). Build steps: [plan 20](../plans/20-videos-pipeline.md).

## Context

The docs clips were silent, captions only, while the showcases and the launch had a voice and, since the Product Hunt
film, a soundtrack. A reader who wants the flow explained got less from the docs than from a post. Clips also existed
for five flows only, picked as the pipeline was built: nothing said which features need one, so new features shipped
with a page and no clip.

## Decision

1. **A docs clip speaks.** Every captioned step of a `kind: demo` has a `say:` line, written to be spoken (`slash
   context`, never `/context`). The caption stays on screen: it is the text for a reader who keeps the sound off.
   `check` refuses a caption without its line.
2. **One voice, one sound, for every clip.** The voice is the pipeline's docs voice unless a script names another.
   The sound is not written per clip: the pipeline derives it from the recorded steps (a key for each character typed
   and each key pressed, a tap on a click, a pop when a caption comes in, a breath of air on a zoom, a chime to close)
   over one quiet bed, mixed with the voice to one level. A clip cannot choose its own effects.
3. **In the docs a clip still starts muted**, looping, when it is on screen (browsers refuse sound without a
   gesture, and a page of talking clips would be noise). Each clip has a **Sound** button beside its caption: on, the
   clip starts over with its voice, and any other clip on the page goes quiet.
4. **Every demoable feature has a clip.** Demoable: something a person sees or types on a surface the pipeline
   records, today the terminal (`orrery`, its commands and keys) and the site. A feature that is demoable ships with
   its script under `videos/scripts/demos/`, the clip embedded in the page that explains it, in the same change. A
   changed flow renders its clip again (the docs build already warns when a clip is stale). Plan 20 keeps the list:
   each topic, its page, its script, and what is still missing.
5. **Not demoable is said, not skipped.** A surface the pipeline cannot record yet (the ADE, Cloud web against a
   real account, the phone) or a page with nothing to watch (a reference table, a concept) has no clip, and plan 20's
   list says which and why.

## Consequences

- Every existing clip is rendered again, about 40 % longer: each beat now lasts at least its spoken line.
- A clip costs more to make: a line to write per caption, and a render that also speaks and mixes (about 15 s more).
- The same sound everywhere means a clip that needs a special cue cannot have one; the fix is a rule for every clip.
- The sound is synthesized and levelled by measurement; nobody hears it before a person plays the clip.
- Clip files grow by their audio track (about 14 KB a second).
- A feature's change is not done until its clip is rendered, which needs the render machine's tools (VHS, ttyd, the
  model's key) and about 3 minutes a clip. A contributor without them says so in the change, and the clip is listed
  as stale in plan 20 until someone renders it.
- The Sound button needs JavaScript: without it, and under reduced motion, the clip shows the browser's controls.

## Open questions

- A clip for each ADE page, once the ADE can be recorded (plan 20, phase 3).
- Whether the bed stays under the docs clips once people have heard it loop.
