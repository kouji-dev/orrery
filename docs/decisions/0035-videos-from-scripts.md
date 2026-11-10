# 0035 · Videos are made from scripts, apart from the tests

**Status.** accepted, settled with the user on 2026-11-08; §5 (the fixture forced, replies written in the script) amended by [0036](0036-video-takes-run-a-real-model.md) (a real model unless the world has replies); §6 (a silent, muted docs clip) amended by [0037](0037-docs-clips-speak-and-every-demoable-feature-has-one.md) (clips speak, with a Sound button in the docs)
**Date.** 2026-11-08
**Amends.** nothing. Build steps: [plan 20](../plans/20-videos-pipeline.md).

## Context

Every docs page that shows a flow needs a short clip, a new feature deserves a daily showcase, and launches
(Product Hunt, X) need a voiced video. Recording them by hand goes stale on the next release and costs hours each
time. The ConPTY tests and the conformance streams already drive the real binary, but they exist to test: bending
them into demos would weaken the tests, and a demo's needs (pacing, captions, realistic replies) are not a test's.

## Decision

1. **One folder, `videos/`**, apart from every test: `pipeline/` holds code only, `scripts/` holds content only
   (`demos/<feature>/` for docs clips, `marketing/daily/` and `marketing/launch/`, `shared/` for worlds and music).
   `videos/` never imports a test script or a test stream, and no test reads `videos/`.
2. **A video is one `video.yaml`**: `kind` (demo · showcase · launch), a `world`, `scenes`. A scene is one take on
   one surface (`terminal:` or `app:`) or a `card:`. A step is one action (`run`, `type`, `key`, `wait`, `pause`,
   `click`, `fill`) and may carry `caption:`, `say:` and `zoom:`. `vhs:` and `playwright:` are the escape hatches.
3. **Tools:** HyperFrames composes and renders. VHS records the terminal. Kokoro speaks, through `hyperframes tts`,
   and Whisper times captions, through `hyperframes transcribe`. playwright-recast records the app and the web.
   DemoForge was the first pick for the app; it has no findable source, so it cannot be pinned or audited.
4. **Timing first, then recording.** VHS gives no per-command time, so the pipeline makes visible time
   predictable: fixed typing speed, exact pauses, and every `wait:` shows 0.4 s and then cuts (hidden). The voice is
   made first and the tape leaves room for it. Every step's time is then known, and captions, zoom and voice are
   placed by it.
5. **A world is a sandbox**: its own `ORRERY_HOME`, a copied workspace at a path without the user's name, a copy
   of the binary, the fixture provider forced by the shell the take runs in. A video's model replies are its own,
   written in its script. A world never copies the user's `~/.orrery`.
6. **Docs embed a clip like an image** (`![…](../media/<id>.mp4)`); the docs build makes it a muted, looping
   `<video>` and fails on a missing file. Only docs clips are committed, and only when they change.

## Consequences

- Tests lose nothing. The cost is two sandbox builders: Python in the tests, Node in the pipeline.
- A demo breaks when the on-screen text it waits for changes; it fails naming the scene and the step.
- Hidden waits never show real loading time.
- Rendering is heavy (headless Chrome, FFmpeg, Whisper): one job at a time, never beside cargo or Playwright.
- Replies are authored, so a demo must show only what Orrery really does.
- HyperFrames cannot change the aspect ratio at render time: a template exists once per aspect.

## Open questions

- Recording the ADE over CDP: trace frames (recast) or `page.screencast`. Settled by plan 20's phase 3 spike.
- Whether daily showcases are committed, or only their renders kept.
