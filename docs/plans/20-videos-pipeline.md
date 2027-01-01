# 20 · Videos: docs clips, daily showcases and launch videos

Proposed 2026-11-08, from the discussion on generating videos automatically; settled as
[decision 0036](../decisions/0036-videos-from-scripts.md). **Phases 0 and 1 built 2026-11-09** (uncommitted): four
docs clips on the three pages: `extend/install`, `start/quickstart`, and `use/permissions` (the consent prompt, and
`orrery permissions explain` under Ask why). The clip frames (terminal frame, callout, caption, hook and end
cards) are on `design/landing/landing.dc.html` (`#docs` and `#docs-phone`, Extend · Install), checked with `pnpm design` and a screenshot;
the callout resolves to the ui/styles tokens (`--ink`, `--hair-2`, `--accent`, `--r-pill`, `--panel`, Inter) on the
board and in the composition, which links `ui/styles/tokens.css`; on the board the caption, the hook and end cards
and the terminal frame do too (`--ink`, `--ink-3`, `--well`, `--hair`, `--r-sm`, `--r-md`, the brand and mono fonts).
The video template carries the same caption and card styles (`.caption`, `.card`, `.card-title`, `.card-sub`),
rendered by HyperFrames in `videos/out/frames/frames.mp4` and checked against the tokens; phase 2 puts them to use.
**Since 2026-11-09 the takes run a real model** ([decision 0037](../decisions/0037-video-takes-run-a-real-model.md)):
Claude Haiku 5.5 on a sample project, a turn shown live with `reply:`; the three clips that ask the model were
re-recorded that way. **Phase 2 built 2026-11-09** (uncommitted): voiced showcases in 16:9, 9:16 and 1:1, the
`video-script` skill, a fifth docs clip (`context-window` on `extend/context-and-memory`) and the first daily from a
real commit (`marketing/daily/2026-11-09-context`, from `da7f6d41`). **Phase 4 built 2026-11-09, waiting for the
owner's approval of the Product Hunt cut** (`marketing/launch/product-hunt`, 16:9 and 1:1, no music: no licensed
track yet). Phase 3: the web part built (`app:` scenes, headless, recast); the ADE clip waits for the owner. The examples below are
the plan as proposed; the built format is in [`videos/README.md`](../../videos/README.md), and the
[phase 0 findings](#phase-0-findings) say where it moved.

## Target

- One pipeline makes three kinds of video from a script: a voiced clip for every demoable feature (decision 0038), a daily feature
  showcase with a voice, and launch videos (Product Hunt, X).
- Tools: HyperFrames (compose and render), VHS (terminal), Kokoro (voice, through `hyperframes tts`) and
  playwright-recast (app and web).
- Everything runs locally and free but the model: takes call Claude Haiku 5.5 for real (decision 0037), about
  0.001 USD a turn, inside the owner's budget (100 USD in total). The first plan said "no paid model call"; 0036
  changed it.

## Keeping videos apart from tests

- `videos/` never imports a test script or a test stream, and tests never read `videos/`. Test quality is unchanged.
- **Shared:** only the product: the `orrery` binary, and the fixture provider for a world with authored `replies:` (its
  own manifest already says "for tests and demos"). Every other take calls a real model.
- **The cost:** two places build a sandbox, Python in the tests and Node in the pipeline. A broken flow is still
  caught by a test. A video only breaks when the on-screen text it waits for changes, and it says so loudly.

## One tool swap: DemoForge → playwright-recast

DemoForge's source can't be found anywhere: only a Peerlist page says MIT, and that page refuses automated reads.
With no repo or package, it can't be pinned or audited. **playwright-recast** does the same job and is MIT, on npm
and documented: Playwright steps → auto-zoom from the click log, an animated cursor, click ripples and sped-up idle
time. It takes that slot; HyperFrames, VHS and Kokoro stay as chosen.

## Folder

```
videos/
├── README.md                 how to write a script, the steps, commands, Limits
├── pipeline/                 code only
│   ├── cli.mjs               pnpm videos:check | render | preview | stale | doctor
│   ├── schema.json           the script format: validation + editor completion
│   ├── stages/               check · voice · timeline · world · capture · compose · render
│   ├── surfaces/
│   │   ├── terminal.mjs      steps → .tape → VHS
│   │   └── app.mjs           steps → Playwright trace → playwright-recast
│   ├── templates/            HyperFrames compositions, styled from ui/styles
│   │   └── demo/  showcase/  launch/
│   └── test/                 node:test
├── scripts/                  content only
│   ├── demos/<feature>/video.yaml                  one per docs clip
│   ├── marketing/daily/<date>-<slug>/video.yaml
│   ├── marketing/launch/<name>/video.yaml
│   └── shared/
│       ├── worlds/           fresh/ · with-extensions/ · sample-rust/   (home + workspace)
│       └── music/            licensed tracks, each with its licence
└── out/                      gitignored: takes, audio, cache, renders
```

It is named `videos/` because it holds both kinds: `demos/` reads wrong for launch videos and `marketing/` reads
wrong for docs clips.

## The script format: one YAML per video

Three levels:

- **Video:** `kind` (demo · showcase · launch), `world`, `voice`, `scenes`.
- **Scene:** one continuous take on one surface (`terminal:` or `app:`), or a `card:` from a template. A cut between
  scenes is a real cut.
- **Step:** one action, plus an optional `caption:`, `say:` and `zoom:` at that moment.

| Step | terminal → VHS | app → Playwright |
|---|---|---|
| `run: orrery` | `Type` + `Enter` at the shell | — |
| `type: /extensions` | `Type "/extensions"` | `keyboard.type` |
| `key: Down 2` | `Down 2` | `keyboard.press` ×2 |
| `wait: Installed` | 0.4 s visible, then a hidden `Wait+Screen` (a jump cut) | `getByText().waitFor()` |
| `pause: 1.5s` | `Sleep 1.5s` | wait |
| `click: New agent` | — | `getByRole(…, {name})` |
| `fill: {Message: …}` | — | `getByLabel().fill` |
| `vhs:` / `playwright:` | raw lines (escape hatch) | raw code (escape hatch) |

Why YAML: it takes comments and a JSON Schema check, an agent writes it well, and it reads at a glance. TOML is
clumsy for nested lists of steps, Markdown needs a parser of our own, and TypeScript flows are code to review.

### Example A: a docs clip

```yaml
# videos/scripts/demos/extensions-install/video.yaml
kind: demo                         # voiced (a say: under every caption), loops, captions in a band under the 16:10 take
title: Install an extension from the list
docs: extend/install.md            # check fails if the page does not embed it
world:
  home: fresh                      # empty home; staged extensions are the only source
  workspace: sample-rust
  terminal: 100x28
scenes:
  - terminal:
      - run: orrery
      - type: /extensions
        caption: /extensions lists every extension, installed or not
      - key: Enter
      - wait: Installed
      - type: git
        caption: Search, select, press i
        zoom: rows 3-14
      - key: Down
      - key: i
      - wait: asks for
        caption: It shows what it asks for before anything runs
      - pause: 1.5s
      - key: Enter
      - wait: installed
      - type: /extensions reload
        caption: Reload attaches it to this session
        zoom: off
      - key: Enter
      - wait: attached
      - pause: 2s
```

The labels follow `docs-site/extend/install.md`; the spike pins the exact strings against the running TUI.

What the pipeline generates from it (never edited by hand), the tape:

```
Output out/extensions-install/scene-1.mp4
Set Shell "pwsh"
Set FontSize 32
Set Width 1920
Set Height 1200
Set TypingSpeed 45ms
Set Theme { "name": "orrery-graphite", "background": "#16171a", … }
Env ORRERY_HOME "<sandbox>/home"
Hide
Type "function prompt { '> ' }; cd C:/orrery-demo/sample-rust; cls"
Enter
Show
Type "orrery"
Enter
Sleep 400ms
Hide
Wait+Screen@20s /Ask/
Show
Type "/extensions"
…
```

and the HyperFrames side, with every time computed:

```html
<div id="root" data-composition-id="main" data-start="0" data-duration="16.4"
     data-width="1920" data-height="1200">
  <video id="t1" class="clip" src="scene-1.mp4" data-start="0" muted></video>
  <div class="callout clip" data-start="0.70" data-duration="3.10">/extensions lists every extension, installed or not</div>
  <div class="callout clip" data-start="3.80" data-duration="4.20">Search, select, press i</div>
  <script>
    const tl = gsap.timeline({ paused: true });
    tl.to("#t1", { scale: 1.6, transformOrigin: "50% 30%", duration: 0.6, ease: "power2.inOut" }, 3.8);
    window.__timelines = { main: tl };
  </script>
</div>
```

### Example B: a daily showcase that reuses A

```yaml
# videos/scripts/marketing/daily/2026-11-08-extensions/video.yaml
kind: showcase                       # voice + burned captions; 16:9, 9:16, 1:1
title: New tools, same session
voice: af_heart                      # Kokoro
uses: demos/extensions-install       # its world and steps; the voice replaces the captions
hook:
  text: New tools, same session
  say: What if your agent could pick up new tools without a restart?
say:                                 # one line per captioned beat of the demo, in order
  - Type slash-extensions. Everything installed, and everything you could install.
  - Search, pick one, press i.
  - Before anything runs, it shows what it asks for.
  - Reload, and it's live. Same session.
end: { text: getorrery.dev }
post: Extensions install from inside an Orrery session, no restart. getorrery.dev
```

### Example C: the launch (excerpt)

```yaml
kind: launch                         # 16:9 for YouTube (Product Hunt) + an X cut
voice: { name: af_heart, speed: 0.95 }
music: { track: shared/music/<licensed>.mp3, under-voice: -18dB }
world:
  home: with-extensions
  workspace: sample-rust
  replies:                           # what the model "says": becomes a fixture stream
    - tool: builtin.read
      input: { path: Cargo.toml }
    - text: The workspace has three crates. I'll add --json to ext list.
scenes:
  - card: hook
    text: Your agent. Your rules.
    say: Every coding agent makes its choices for you. Orrery lets you make them.
  - terminal:
      - run: orrery
      - type: Add a --json flag to ext list
        say: Pick your provider, your tools, your permissions.
      - key: Enter
      - wait: { for: three crates, show: all }   # the reply streams on screen
  - uses: demos/extensions-install
  - card: cta
    text: Free and open source · getorrery.dev
```

Any scene can take a recorded `audio:` file instead of `say:`, for a cut in the owner's own voice.

## The pipeline

| Stage | Does | Tool | Cached on |
|---|---|---|---|
| check | schema + lint: one action per step, the docs page embeds it, `uses:` beats match, files exist | own | — |
| voice | `say:` → wav + word timings | `hyperframes tts` (Kokoro), `hyperframes transcribe` | text + voice |
| timeline | start time of every step; pauses stretched so speech never overlaps | own | script + voice |
| world | sandbox home and workspace, replies → fixture stream, binary copied | own | world + binary |
| capture | terminal → `.tape` → VHS → mp4; app → Playwright trace → recast → mp4 | VHS, playwright-recast | scene + binary |
| compose | template + takes + captions + zoom → one HyperFrames project per aspect | templates | all above |
| render | mp4 + poster + manifest; demos copied to `docs-site/media/` | `hyperframes render` | composition |

**Timing comes first, then recording.** VHS reports no per-command timestamps, so the pipeline makes visible time
predictable:

- typing runs at a fixed speed, and pauses are exact;
- every `wait:` shows 0.4 s of waiting, then cuts to the result;
- the voice is generated first, and the tape gets `Sleep`s that make room for each line.

Every step's time is then known, so captions, zoom and voice line up exactly. App takes log real step times, so they
need no tricks.

Commands:

- `pnpm videos:check [id]`: fast, renders nothing; the agent loops on it.
- `pnpm videos:render <id> [--draft]`: one video, end to end.
- `pnpm videos:preview <id>`: HyperFrames studio on the composed project.
- `pnpm videos:stale`: re-renders the docs clips whose script changed or that are a minor version behind.
- `pnpm videos:doctor`: checks VHS, ttyd, ffmpeg, Node 22 and Python + kokoro-onnx; each missing piece comes with its
  install line.

**Docs:** a page embeds a clip like an image: `![Install an extension](../media/extensions-install.mp4)`.
`build-docs.mjs` turns it into a muted, looping `<video>` with a poster, and a missing file fails the build. A small
`extensions-install.json` beside the clip (script hash, Orrery version) makes the build warn when the clip is stale,
naming the command to run.

**The AI part:** a project skill in `.claude/skills/video-script/`. From a docs page, the day's commits or a brief,
it writes `video.yaml`, loops on `videos:check`, renders a draft and looks at a few frames. Then it hands over the
YAML and the draft for review. Nothing is posted without the owner.

## Steps

| Phase | Builds | Done when |
|---|---|---|
| 0. Spikes | VHS on Windows drives `orrery` (pwsh + ttyd) with hidden waits; HyperFrames `render`/`tts`/`transcribe` on Windows | one clip made by hand |
| 1. Docs clips | skeleton, schema + check, world, tape compiler, timeline, demo template, render, docs embed + stale warning | 3 docs pages carry clips |
| 2. Voice + daily | voice stage, showcase template in 3 aspects, `uses:`, `post`, the authoring skill | one daily draft from a real commit |
| 3. App + web | Playwright step runner + recast; Cloud web; the ADE over CDP (spike: trace frames or `page.screencast`) | one ADE clip |
| 4. Launch | launch template (cards, music under voice), YouTube + X cuts | a Product Hunt cut the owner approves |

- [x] Phase 0: spikes (2026-11-08; [findings](#phase-0-findings))
- [x] Phase 1: docs clips (2026-11-09): `pnpm videos:*`, schema + check, world, tape compiler with its timeline,
  demo template, render, the docs embed with its stale warning; clips on `extend/install` (`extensions-install`),
  `start/quickstart` (`tui-first-question`) and `use/permissions` (`consent-a-write`, `permissions-explain`); 13 pipeline tests, 3 new
  docs-build tests; two older docs-build assertions brought up to date (the `<orr-site-nav>` header, the source path
  in place of the private repository's edit link)
- [x] Takes on a real model (2026-11-09, [decision 0037](../decisions/0037-video-takes-run-a-real-model.md)):
  `world.model` (default `anthropic:claude-haiku-5-5`), the `reply:` step, the `enter send` ready signal, the `greet`
  sample project; `tui-first-question`, `consent-a-write` and `extensions-install` re-recorded; 15 pipeline tests
- [x] Phase 2: voice + daily (2026-11-09): `stages/voice.mjs` (Kokoro through `hyperframes tts`, word timings from
  Parakeet through `hyperframes transcribe`, cached on text and voice), `stages/showcase.mjs` (`uses:` puts each `say:`
  line on its demo's captioned beat; `makeRoom` pads a beat shorter than its line plus 0.5 s), the showcase template in
  three aspects (`composeShowcase`, `ASPECTS`; the board's clip frames gained 9:16 and 1:1, and the 16:9 caption moved
  under the take so it never hides the TUI's input row), `post.txt` beside the renders, the skill
  `.claude/skills/video-script/`. Done when: one daily draft from a real commit: `2026-11-09-context` from `da7f6d41`
  (`/context`), on a new docs clip `context-window`. 19 pipeline tests. Dailies: the script is committed, the renders
  stay in `videos/out/` (0035's open question).
- [ ] Phase 3: app + web. The web part built 2026-11-09: `surfaces/app.mjs` (Playwright drives headless Chromium,
  records video and a trace; playwright-recast 0.23.0 draws the cursor and the click ripples), `app:` scenes with
  `url:` (a path served from `landing/`, or `https://`), the steps `click`, `fill`, `scroll` beside `type`, `key`,
  `wait`, `pause`, `zoom: target` on the clicked element (`zoomToBox`, shared with the terminal's rows), app scenes in
  demos, showcases and launches; the launch now ends on the real site (Install, the Windows line). Not built: **the ADE
  clip**, the phase's done criterion. Its dev build must run with an identifier of its own (the same one as the
  installed app restores the person's tabs and runs their commands, see the ADE memory of 2026-10-14) and its window
  must be rendered while it records, which takes the screen. Waiting for the owner's go-ahead. Cloud web needs its
  Docker stack or the mock API (authored data), so it waits for Cloud work to resume.
- [ ] Phase 4: launch. Built 2026-11-09: `kind: launch` (`card: hook | cta` scenes, `uses:` scenes recorded again with
  one `say:` line or one per beat, its own `terminal:` scenes, `music:` from `shared/music/` only with a
  `.licence.md`), `composeSegments` (cards and takes in any order; the showcase is now one such sequence), 16:9 and 1:1
  cuts and `post.txt`; `marketing/launch/product-hunt`. Not done until the owner approves the Product Hunt cut. No
  music: the repository has no licensed track. Then `motion:` launches (a hand-written HyperFrames page timed by
  `beats:`), and 2026-11-10 `stills:` (`surfaces/board.mjs`): the ADE, Cloud web and the phone as headless shots of
  their `design/` boards (`click:`, `text:`, `hide:`, `find:` boxes as `window.STILLS`), so no app is drawn again in a
  page. Until the ADE clip exists, those shots are the ADE in videos; they show the mockups, not the shipped app.
  Then the soundtrack (`stages/sound.mjs`): the page's `window.SCORE` and `window.SFX`, read headless, become one
  synthesized track with the voice in it (music ducked under the voice, -15 LUFS). Still no licensed music.

- **Tests in each phase** (node:test): schema and lint cases, tape compiler golden files, timeline math, compose
  snapshots, the build-docs video embed. No rendering in tests.
- **Before phase 1** (repo rules): a `design/` board for the callout, captions, cards and frames, and the decision
  for this plan.

## Clip coverage

Every demoable feature has a voiced docs clip ([decision 0038](../decisions/0038-docs-clips-speak-and-every-demoable-feature-has-one.md)).
This is the list: a new demoable topic gets its row in the same change. Each script is `videos/scripts/demos/<id>/`,
each clip `docs-site/media/<id>.mp4`, embedded in the page named. Surveyed 2026-11-10 from every page of
`docs-site/start`, `use`, `extend`, `automate` and `work-safely`.

**Start**

- [x] `version-check` · start/install.md · Check the installed version
- [x] `tui-first-question` · start/quickstart.md · Open the TUI and ask a question
- [x] `run-once` · start/quickstart.md · Ask once, print the answer, then exit
- [x] `fixture-no-model` · start/quickstart.md · Try a fixture recording, no model needed
- [x] `trust-question` · start/first-session.md · Trust a workspace before its files load
- [x] `steer-and-stop` · start/first-session.md · Steer a running turn, then stop it
- [x] `quit-and-resume` · start/first-session.md · Quit, then resume the same session

**Use**

- [x] `slash-and-help` · use/tui.md · Pick a command with slash, then ask for help
- [x] `keys-and-palette` · use/tui.md · Show the keys, then search the palette
- [x] `open-tool-call` · use/tui.md · Open a tool call to see what it returned
- [x] `history-retry` · use/tui.md · Search what you sent
- [x] `shell-bang` · use/tui.md · Run a shell command from the input
- [x] `cost-overlay` · use/tui.md · Check what a turn cost, then start a new conversation
- [x] `processes` · use/tui.md · See the processes your extensions run
- [x] `theme` · use/tui.md · Pick a theme with a live preview
- [x] `providers-cli` · use/providers.md · List the providers and their keys
- [ ] `providers-tui` · use/providers.md · Set up a provider in the TUI · to render: the provider list now shows Orrery's providers that are not installed (plan 52 B2)
- [x] `model-switch` · use/providers.md · Pick a model in the TUI
- [ ] `consent-a-write` · use/permissions.md · Answer a consent prompt · to render: the question now names the workspace and shows the whole request
- [x] `permissions-explain` · use/permissions.md · Ask why a call is allowed or asked
- [x] `ledger` · use/permissions.md · Read the ledger of decisions
- [x] `session-inspect` · use/sessions.md · List sessions and inspect one
- [x] `session-rm` · use/sessions.md · Delete a session you no longer need
- [x] `budget-stop` · use/sessions.md · Stop a run at its turn budget
- [x] `config-explain-set` · use/config.md · Ask where a config value came from
- [x] `config-init-error` · use/config.md · Fail loudly on a misspelt config key
- [x] `profiles` · use/profiles.md · Make a profile and use it
- [x] `instructions` · use/instructions.md · Make the model follow AGENTS.md
- [x] `append-system-prompt` · use/instructions.md · Add to the system prompt for one run
- [x] `multiline-input` · use/tui.md · Write a message over two lines
- [ ] `caret-keys` · use/tui.md · Move the caret in the input by character and by word · to render
- [ ] `resume-command` · use/sessions.md · Switch to another session of this workspace with `/resume` · to render
- [ ] `consent-shell` · use/permissions.md · Answer a consent prompt for a shell command · to render
- [ ] `code-highlight` · use/tui.md · Read a highlighted code block in an answer · to render
- [ ] `ade-files` · use/desktop-extensions.md · Open the Files tree beside an agent, expand a folder and read a file in its tab · to render: needs `files` installed in the take's world (`orrery install harness/extensions/views/files`) and a fixture command as the agent
- [ ] `ade-review` · use/desktop-extensions.md · Review an agent's diff a hunk at a time, comment, and send the comments to the agent · to render: needs `agent.send` (plan 53 F5, the shell's half) in the staged build and a temp repo with a change

**Extend**

- [x] `extensions-install` · extend/install.md · Install an extension from the list
- [x] `ext-cli` · extend/install.md · List and inspect extensions
- [x] `install-cli` · extend/install.md · Install an extension, then remove it
- [x] `first-extension` · extend/first-extension.md · Test and install your first extension
- [x] `ext-pack` · extend/publish.md · Pack an extension into a release zip
- [x] `skills` · extend/skills.md · Check the skills the model can load
- [x] `mcp-server` · extend/mcp.md · Declare an MCP server and check it
- [x] `tool-search` · extend/tool-offer.md · Find a tool by searching for it
- [x] `context-window` · extend/context-and-memory.md · See what fills the context window
- [x] `compact` · extend/context-and-memory.md · Compact the history, keeping what you name
- [x] `ui-preview` · extend/components.md · Preview a component without a session
- [x] `declared-pane` · extend/components.md · Show a file in a pane, and watch it update
- [x] `ui-placements` · extend/placements.md · Move a surface with slash ui
- [x] `client-new` · extend/your-own-client.md · Scaffold your own client
- [ ] `ext-new` · extend/first-extension.md · Scaffold an extension with `orrery ext new` · to render
- [ ] `ext-check` · extend/publish.md · Check a folder with `orrery ext check`: a `~` grant and a missing view, fixed, then clean · to render: no script yet
- [ ] `plan-act-verify` · extend/the-loop.md · Run a plan, act, verify flow with a driver · to render
- [ ] `view-dev` · extend/views.md · Link a view with `orrery ext dev`, save it, and see it reload beside the agent · to render: needs the app and `orrery ext dev` (plan 53 B3, C4) in the staged build, and `examples/changes` on a temp repo

**Automate and work safely**

- [x] `json-stream` · automate/run.md · Stream every event as JSON lines
- [x] `attach-files` · automate/run.md · Attach a file to a one-shot run
- [x] `ci-exit-codes` · automate/run.md · Exit with code 4 when a call is denied
- [ ] `run-until` · automate/run.md · Go on until a command passes · to render
- [x] `node-attach` · automate/serve-attach.md · Start the node, check it, then stop it
- [x] `serve-run` · automate/serve-attach.md · Start a run over HTTP with curl
- [x] `trust-cli` · work-safely/trust.md · Revoke and grant a workspace trust
- [x] `registry-sign` · work-safely/supply-chain.md · Make and sign an index for your organisation
- [ ] `skills-install` · automate/agents-in-the-app.md · Install Orrery's skill into your agents · to render: script written (plan 64 step 7); the page does not embed it until it is rendered; the world's HOME holds only the two agent folders its setup makes
- [ ] `command-run` · automate/agents-in-the-app.md · Ask the app to do something from a session · to render: script written; it shows the refusals (no node, no session) because a call that reaches an action needs the desktop window, which the pipeline cannot record yet

**Demoable, no clip yet** (each needs something the take's world does not have; a row moves up when it gets one)

- `agents` (use/tui.md, `/agents`): script written, does not render: the `agents` extension fails to load when its
  config table holds the `source` an install writes (open questions), so `/agents` is not a command.
- `agent-ui-show` (extend/placements.md, the agent's route): the model decides whether to search for `ui.show`.
- `ui-ink` (extend/clients.md, `orrery --ui ink`): Ink must be in the staged build, with Node.
- `ade-editor`, `ade-git-graph`, `ade-search` (use/desktop-extensions.md): wait for `ade-files` and `ade-review` to prove
  a take's world with views installed; each is a tab that reads once, so one clip of the pair shows the pattern.
- `ade-machines` (use/desktop.md, Machines: one machine over SSH and one through the relay): the ADE is not
  recordable yet, and it needs a second machine in the recorded world.
- `ade-performance` (use/desktop-extensions.md, the line over the key bar and its popup; pane tabs with it): waits
  for the same world with views installed, and for Performance in it (it starts only once installed).
- `ade-worktrees` (use/desktop-extensions.md): needs `agent.new` (plan 53 F5, the shell's half) in the staged build.
- `ade-pull-requests` (use/desktop-extensions.md): needs `gh` signed in to a real GitHub repository, which a take cannot
  do.
- `desktop-session-actions` (automate/agents-in-the-app.md, Sessions): not recordable yet (the desktop app): an agent
  lists and renames a session, the footer says who with Undo, and Show is offered while the person types.
- `desktop-pin-folder` (use/desktop.md, Pin a folder): not recordable yet (the desktop app): a folder pinned from its
  menu moving first in the top bar while another is opened and closed.
- `desktop-lines` (use/desktop.md, A line for a folder and for a session): not recordable yet (the desktop app): a folder
  described from its menu, the rows taking their second line, then a session's line typed in its header.
- `desktop-agent-lines` (use/desktop.md, Lines your agent writes): not recordable yet (the desktop app): Use my agent, what
  its dialog says, then a session finishing and its line appearing in the header.
- `desktop-cost` (use/desktop.md, What Orrery asked your agent): not recordable yet (the desktop app): the week's chart split
  by who asked, then by model, and the list of questions.
- `desktop-extension-folder` (use/desktop.md, A folder an extension fills): not recordable yet (the desktop app): Browser's
  folder filling the window, a page beside a session given a folder of its own, then Undo.
- `desktop-page-comments` (use/desktop.md, Comment on a page): not recordable yet (the desktop app): Comment pressed, the
  frame following the pointer, a comment on a button sent to the agent, its answer, then the circle opened from Comments.
- `desktop-stop-leaves` (use/desktop.md, What a Stop leaves running): not recordable yet (the desktop app): a dev server
  ending with its session, and a detached one named in the footer, then ended with End them.
- `desktop-table-text` (use/desktop.md, Table and Text): not recordable yet (the desktop app): a CSV opened as a table,
  Text pressed, then a second CSV opening as text.
- `desktop-session-create-remove` (automate/agents-in-the-app.md, Create a session): not recordable yet (the desktop
  app): an agent creates a session that starts to work behind, the footer offers Open and Undo, then it removes one.
- `desktop-extension-panes` (use/desktop.md, the Files pane; extend/views.md, Panes): not recordable yet (the
  desktop app): a file as a sub-tab with its icon, ctrl+w, the unsaved question.
- `ade-file-tabs` (use/desktop-extensions.md, Files: new, rename, delete in the tree; files in tabs, save all, recent,
  back and forward; blame, history, local history, the Markdown preview), `ade-changes` (stage, commit, push,
  branches, stashes, a hunk), `ade-search-replace`, `ade-pull-request-create`, `ade-worktree-new`,
  `ade-project-add`: they wait for the world with views installed, as `ade-files`
  does. `ade-pull-request-create` also needs `gh` signed in, which a take cannot do.
- `ade-backlog` (use/backlog.md): waits for the same world.
- `ade-code-intelligence` (use/desktop-extensions.md, Editor and language servers: hover, go to definition, references,
  outline, project symbols, diagnostics): waits for the world with `lsp` installed and
  a language server on its `PATH` (rust-analyzer or typescript-language-server), as `ade-files` does.
- `ade-review-queue` (use/desktop-extensions.md, Review and the feedback queue: comments on two agents, Feedback, OK
  sends each its own): waits for `ade-review`'s world with two agents in it.

**Not recordable yet** (the surface or the service is missing from the pipeline)

- The desktop ADE (`docs-site/ade/`): recording the app is phase 3's open step. The `ade-*`
  topics above drew in the terminal app, removed by harness decision 0195: they wait for the desktop app to be recordable.
- The desktop app (`orrery-desktop`, use/desktop.md), each a topic of its own once the pipeline records a window:
  `desktop-agent-mode` (the rail, the session, the panes), `desktop-needs-you` (the bell and its queue),
  `desktop-go-to`, `desktop-terminals` (plain terminals and a split), `desktop-notifications`, `desktop-update`
  (the update chip), `desktop-settings`, `desktop-chords` (a direct chord over an agent's terminal and a view),
  `desktop-rename` (an agent renamed from its menu and its tab), `desktop-model-effort` (New agent's Model and
  Effort), `desktop-comments` (use/desktop.md, Comments: written in Changes, listed in the top bar, sent, resolved;
  before, `desktop-feedback`), `desktop-service-restart` (the service restarted after an update, plan 62), `desktop-web-local` (a file or a folder in a web pane, decision 0181), `desktop-error-reports` (Send error reports, decision 0182: nothing to watch), `desktop-file-icons` (file icons in Files and Changes), `desktop-send-feedback` (the footer's Send
  feedback dialog, decision 0170), and each view's desktop form (the
  Editor's hover, outline and problems, Files' tabs and tree menu, Changes' split
  diff and commit box, Review's queue, Git graph's commit files, Cost, Backlog). Not recordable yet: the
  pipeline records the terminal and the site, not a desktop window.
- Orrery Cloud and `/handoff`, `orrery login`, `machines`, `sessions`, `node join`: need Cloud and a second machine.
- The first-run `Installing defaults` and the auto-update `Updating …`: a world always starts installed and current.
- `install.sh` and `install.ps1`: they reach the network and change PATH.
- The `claude-code` provider and `orrery mcp login` with OAuth: need a login a take cannot do.
- `serve` with `curl` on `/control`: needs a running turn and a second terminal in one take.

**Nothing to watch** (no clip): `reference/*`, the config tables in `use/permissions.md`, `use/providers.md`
(gateways, effort, rate limits), the concept and code pages of `extend/` (overview, manifest, context-api, the-loop,
models-and-session, run-and-person, interceptors, catalog, templates, context sections and memory), `automate/wire.md`
and `automate/sdk.md`, and the pull request in `extend/publish.md`.

## Phase 0 findings

Measured on Windows 11 with VHS 0.12.1, ttyd 1.7.7, HyperFrames 0.9.20, kokoro-onnx 0.4.7, `orrery` 0.3.6 (dev).

| Area | Finding | What the pipeline does |
|---|---|---|
| VHS on Windows | Drives the real TUI with `Set Shell "pwsh"`: banner, colours, overlays, keys. WSL not needed. | Native VHS. |
| Frame rate | At 1920×1200 VHS keeps real time only up to 15 fps: 25 fps recorded 3.4 s of a 6.6 s tape. | `Set Framerate 15`; the composition renders at 30. |
| Example A by hand | The first hand-written tape failed twice on the TUI quirks below (the filtered search, Esc after the install). With them handled, Example A was made by hand, outside the pipeline's compiler and composer: `videos/out/handmade/example-a.tape` (written by hand) through VHS, then `videos/out/handmade/project/index.html` (written by hand) through `hyperframes render`: `videos/out/handmade/example-a.mp4`, 16.97 s at 1920×1200. Its strings were checked against the running TUI: `21 listed`, `It asks for`, `1 installed. Type /extensions reload to attach them.`, `Attached: git.` | `extensions-install` uses those strings and that sequence. |
| Timing | Planned step times land within 1 to 10 % of the recording, never per step. | Times are planned, then scaled by the recorded length. Captions line up within a few frames. |
| Hidden waits | `Hide` / `Wait+Screen` / `Show` cut the wait out cleanly. | Every `wait:` shows 0.4 s, then cuts. |
| Typing into a list search | A key sent within ~1 s of typing acts on the unfiltered list. | 0.9 s after any typing. |
| Banner pixels | The banner stays painted over an overlay that covers it (xterm.js in VHS), even in half blocks. | A hidden `setup:` reply scrolls the banner away before an overlay opens. |
| `ORRERY_GRAPHICS` | Never reached the TUI client: the tty client's environment allow-list (`orrery-ext-api` `TTY_ENV`) left it out, so the documented override did nothing. | Fixed: `ORRERY_GRAPHICS` added to `TTY_ENV`, with a test. |
| Privacy | `orrery permissions explain` prints the config file's absolute path; PowerShell predicts commands from the person's real history. | Worlds run under `C:\orrery-demo\<id>`; the take's shell turns prediction off and names a demo git identity. |
| Fixture turns | One `--provider fixture:` file is one pass, the last repeating: a multi-turn file loops on its first turn. | One stream per reply, passed in order. |
| HyperFrames | `init`, `render`, `tts` (Kokoro `af_heart`: 3.3 s of speech, 31 s with the first-run download) and `transcribe` all work. `transcribe` needs an engine: whisper.cpp is not bundled on Windows, but `hyperframes models install parakeet` (its own on-device model, 15 s) does it: 9 words with timings in 6 s, `[{ id, text, start, end }]`. | Demos are silent; phase 2 uses Parakeet. |
| Size | An 18 s clip at 1280×900 (the take and its caption band), CRF 30: about 700 KB; 10 to 14 s clips about 300 KB. | Committed under `docs-site/media/`. |
| Ready (2026-11-09) | `Ask anything` is the input's placeholder from the first frame, while extensions still start (`starting extensions… · messages wait`): a message typed then only queues, and a live turn shows nothing for seconds. The hint `enter send` appears once the session is built, and again after each turn. | A bare `orrery` waits for `enter send`; `reply:` waits for `Turn running`, then for `enter send`. |
| Real model (2026-11-09) | Haiku 5.5 on `greet`: a question turn is 4 to 5 s, 6 tool calls, 18.6K tokens, 0.0007 USD; the consent turn 9 to 12 s, 3 calls, 0.0008 USD. On Windows the agent's `bash` runs `cmd` syntax (`dir /s /b`). | Showing 3 to 6 s of a turn covers its tool calls; the rest is cut. |
| Floor per aspect (2026-11-09) | `ask = ["tool(builtin.write)"]` alone left the agent one tool: an `allow` or `ask` that names an aspect replaces that aspect's floor (`orrery-config` `merge.rs`). With the fixture it went unseen; the real model answered with 0 tools. | The clip adds `allow = ["tool(*)"]`; `use/permissions` now says the floor is per aspect. |
| Voice (phase 2) | `tts --json` prints `durationSeconds`; `transcribe -e parakeet` writes `transcript.json` (`[{ id, text, start, end }]`, seconds) next to the audio. A 10-word line: 3.6 s, 10 words back, so the script's words take the transcript's times. In the render, every spoken stretch (silence detection) sat in its planned slot within 0.05 s, none overlapping. | Lines go through a `.txt` file (no shell quoting); captions group the script's words, ending at a sentence or a comma. |
| Showcase render (phase 2) | One take, three HyperFrames renders: 5 min 20 s at draft quality for a 20.7 s showcase; each output carries an AAC track. A clip nested in a timed wrapper is timed from the composition, so the take sits in a clipped box per aspect. | `--draft` for drafts; full quality only once the person approves. |
| Web takes (phase 3) | recast 0.23.0 reads Playwright's `recordVideo` webm and `trace.zip` from one folder, finds the clicks in the trace and draws the cursor and ripples with FFmpeg: 9 s of the docs site in about 20 s. Its TTS providers are optional peers (none installed). Headless Chromium screencasts at CSS size: at 1280×800 with `deviceScaleFactor` 1.5 the take was 1280×800 upscaled (recast warns, text soft) until `--force-device-scale-factor=1.5`. | The page is laid out at 1280×800 and drawn at 1.5× with the flag; the load is trimmed off the front. |
| Version in the manifest (phase 2) | `orrery --version` prints the version, then hints; the manifest took the last word, `?`, so the minor-version staleness never fired. | The version is the first `x.y.z` in the output; the four manifests set to 0.3.6. |

## Open questions

- **Product: `i` after a filtered search installs the wrong row.** In `/extensions`, typing `git` in the search box
  (one match, `○ Git`) and pressing ↓ or Enter then `i` installed the first row of the unfiltered list (`acp`). The
  same mapping would make `x` remove the wrong extension. Seen with the build's 21 extensions; not fixed here.
- **Product: Esc is swallowed after answering the install question**, for a few seconds: two or three Escapes did
  not close the list. The clip cuts 4 s before them.
- **Docs gap: a path rule also asks extensions.** `ask = ["write(./**)"]` in the user layer puts every extension's
  own write grant to the question at load; with nobody to answer, `builtin` starts with its `write` tool disabled
  (audit: `tool `write` is disabled: no `write` grant`), and the agent's write fails with no consent bar. The clip uses
  `ask = ["tool(builtin.write)"]`, which asks as expected. `use/permissions` does not say a path rule reaches
  extension grants.
- **Product: `Turn running · enter queues`** stays in the input after `/extensions` (the known open bug); it shows in
  the clip.
- **Product: the consent bar can name the wrong tool.** ratatui titles the bar with "the newest running" tool surface
  (`harness/clients/ratatui/src/app/screen.rs`, `consent_rows`), not the call the prompt is for. Haiku called
  `builtin.write` and `bash cargo test` at once: the bar read **Allow builtin.bash?** above the rule
  `` `tool(builtin.write)` asks before `tool(builtin.write)` ``. Answering `y` there allows the write while the title
  says bash. A later take with no parallel call also timed out waiting for `Allow builtin.write` (its screen was not
  kept); the take after it showed the right title. The fix is to match
  the prompt to its call; Ink must move with it (decision 0096). Not fixed here; the clip asks for one call and waits for
  `allow once`.
- **Product: a local `.json` list as `registry.index` breaks every install.** `orrery install` resolves a bare name
  through the list, then reads the same file again as a signed TOML index (`cmd/install.rs`, `local_index` →
  `read_index`), so even `orrery install ./hello --link` fails with `list.json: the index does not parse: invalid key`.
  A remote list is not affected. The worlds use an empty TOML index instead; the fix is to skip `read_index` when
  `is_list(&chosen.index)`.
- **Product: the `agents` extension does not load after a path install.** Its config is `deny_unknown_fields`, and
  `orrery install <path>` writes `source` and `version` into `[extensions.agents]`: `orrery ext show agents` says
  `failed at Activate: [extensions.agents] source: unknown field`, and `/agents` is not a command. Seen on the 0.3.6
  build in a world; whether a release install writes the same keys is not checked. The fix: the host strips its own
  keys before it hands an extension its table, or the extension ignores them.
- **Product: `git.status` with no path fails in a git workspace.** In the `tool-search` take the first call returned
  `not_a_repository` from `C:\orrery-demo\…\sample-rust` (a repo); the model retried with the path given and it worked.
  The clip shows both calls. Not investigated.
- **Pipeline: `--link` needs symlink rights on Windows** (Developer Mode); `first-extension` installs without it.
- **Pipeline: VHS has no `Shift+Up`.** The key that selects your last message (c copy, r retry, e edit) cannot be
  typed in a take, so `history-retry` shows Ctrl+R search only.
- **Pipeline: the world's bare `orrery` passes `--state-dir`, subcommands do not.** A session made in the TUI is not
  in `orrery session list`; `session-inspect` makes its session with `orrery run -p`.
- **Docs, checked by takes:** `/theme` opens a picker with a live preview (`use/tui.md` is right); `/model` titles its
  list **Models**.

## Risks

- **Hidden waits never show real loading time.** A streaming reply (`show: all`) is timed from its replies, to
  within ±0.2 s.
- **VHS on Windows is the shakiest piece** (ttyd, shell choice). The fallback is running it in WSL with the Linux
  build.
- **Nothing personal on screen.** A world sets a neutral prompt, a path without the username and a demo git
  identity, and never copies `~/.orrery`. A world's own config names no provider and no key: the model comes from
  `world.model`, and its key stays a variable of the render's shell.
- **Takes are real, so they differ** (decision 0037): the model may word things badly or take another path. Every
  render is looked at before it is committed; scripts wait for what the product draws, never for the model's words.
- **Cost.** About 0.001 USD a turn on Haiku 5.5; a per-run cap (`maxTurns = 20`, `maxUsd = 0.25`) stops a loop. A
  launch video with long turns costs more; it is still cents.
- **HyperFrames can't change the aspect at render time,** so each template exists three times.
- **Vertical (9:16) means small text with a wide terminal.** Its template leans on zoom; a script can also set a
  narrower `terminal:`.
- **Rendering is heavy:** one job at a time, never alongside cargo or Playwright. Whisper downloads a model on
  first use.
- **Only docs clips are committed,** and only when they change; everything else stays in `videos/out/`.
- **Every take runs in `C:\demo`** (short tool-line paths), so renders run one at a time; a take empties the folder
  only when the last take marked it, and refuses a folder it did not make.
- **The follow zoom guesses from pixels.** It frames the text of a command-line take and leaves a full-screen app
  whole; a script names its own `zoom:` where the guess is wrong.
- **Docs clips are 1280×900,** the 16:10 take and a caption band under it, so a caption never hides a row; the docs
  frame (`aspect-ratio: 64/45`) and the docs mockups follow.
- **Unverified before phase 0:** none of the tools has been run here, the labels in Example A come from the docs
  page rather than the running TUI, and the VHS `pwsh` shell on Windows is untested.

## Sources

[VHS](https://github.com/charmbracelet/vhs) · [VHS releases](https://github.com/charmbracelet/vhs/releases) ·
[HyperFrames](https://github.com/heygen-com/hyperframes) · [HyperFrames docs](https://hyperframes.heygen.com) ·
[playwright-recast](https://github.com/ThePatriczek/playwright-recast) ·
[recast auto-zoom](https://thepatriczek.github.io/playwright-recast/docs/pipeline/auto-zoom) ·
[DemoForge on Peerlist](https://peerlist.io/dixitram/project/demoforge)
