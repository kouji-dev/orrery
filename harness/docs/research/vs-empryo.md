# Orrery against Empryo: what each is, where each is ahead

**Source.** Empryo's public docs and blog at <https://empryo.com>, crawled 2026-10-31 from the
sitemap (`/sitemap.xml`, about 80 docs pages and 16 posts; the pages read are cited inline), plus
its public repository <https://github.com/proxysoul/Empryo>. Nothing was installed or run. Our side
was read from this branch on the same day: [`vision.md`](../vision.md), [`architecture.md`](../architecture.md)
§3 and §6, decisions 0002, 0039, 0042, 0066, 0072, 0082, 0083 and 0085–0090,
[plan 41](../plans/41-open-ui.md), `docs-site/extend/` and the platform docs in `docs/`.
**Scope.** A comparison, not a plan. The ideas in §4 are candidates; none of them is decided.
**Convention.** *Inference* marks a conclusion drawn from what a page leaves out or implies, not from
what it says.

## Short answer

Empryo is a **finished coding agent** with many surfaces. Orrery is a **harness creator** with a
default coding agent. They overlap on surfaces (TUI, desktop, phone, headless, remote machine) and on
the usual agent features (sub-agents, skills, MCP, hooks or interceptors, profiles, compaction,
memory). They differ on almost every structural question:

| Question | Empryo | Orrery |
|---|---|---|
| What the user changes | Settings, profiles, agents, skills, hooks, morph files | Every level, including the loop; the built-in harness is one assembly of the same parts |
| How UI is extended | Declarative JSON (morphs), plus an unsandboxed JS escape hatch (`view`) and a sandboxed iframe (`frame`) | Declarative surfaces only; an extension never draws (0085); fallback then text (0086) |
| Code extensions | Shell hooks, MCP servers, helper scripts in a morph; no general extension API or SDK found | Every extension is a process in any language over JSON-RPC (0066), with an SDK in Rust and TS |
| Process model | One engine per project or worktree (*inference* on its internals: not documented) | One kernel, a supervisor, one process per extension, a node daemon for many sessions (0044, 0066) |
| Where it is ahead | Breadth of shipped agent features (code map, AST/LSP edits, checkpoints, browser, ACP, cards) | Openness of the boundary: policy tokens, any-language extensions, conformance-tested clients, AG-UI |

## 1. What Empryo is

- "An AI coding agent for the desktop, the terminal, and scripts." It keeps a live map of the code
  (the **Genome**) and uses your own model access: subscription sign-in, API key or local model
  ([docs](https://empryo.com/docs)).
- Made by "an independent developer" (ProxySoul); free to use; no Empryo account
  ([about](https://empryo.com/about)).
- **Proprietary since v3.** The public repository holds "the public SoulForge v2 core and engine
  code. It is not the full source of Empryo v3"; the desktop app and newer features are private
  ([repo](https://github.com/proxysoul/Empryo), [FAQ](https://empryo.com/docs/faq)). The repo shows
  about 1.5k stars and Bun + TypeScript files (`bun.lock`, `bunfig.toml`); the stack is otherwise
  not documented.
- Main agent is called **Forge**; it plans, calls tools and delegates to helpers that share file reads
  and queue writes to one file ([architecture](https://empryo.com/docs/concepts/architecture)).

## 2. Side by side

"Better at" is for the aspect as both projects document it today, not as planned.

| Aspect | Empryo | Orrery | Better at |
|---|---|---|---|
| Product model | A coding agent with fixed loop and many settings | A harness creator; loop, tools, UI, orchestration are parts (0001) | **Orrery** for building your own harness; **Empryo** for using one now |
| Process model | Engine per project; a worktree tab gets "its own engine and its own Genome" ([desktop](https://empryo.com/docs/surfaces/desktop)); internals undocumented | Kernel + supervisor; each extension its own process, parked when idle (0066); `orrery node` hosts many sessions (0044) | **Orrery** (documented and isolating); unclear in practice |
| Loop | Fixed, with modes (`default`, `plan`, `auto`, `lite`, `/duck`, `/orchestrate`) ([TUI](https://empryo.com/docs/surfaces/tui)) | Run, agent tree and five kernel phases in core; driver, routers, orchestrators are extensions (0008, 0009, 0078, 0081) | **Orrery** |
| Host vs client | "The client draws the screen" for remote computers; phone drives, never runs the agent ([devices](https://empryo.com/docs/surfaces/devices), [phone](https://empryo.com/docs/surfaces/phone)) | Host declares the UI tree, clients draw it; a client is itself an extension (0002, 0037) | **Orrery** (contract is open and tested); tie on the idea |
| UI vocabulary | Morph blocks (~20 types: stats, boards, forms, charts…), 14 fixed "extension" locations, slots, popups, canvas ([morphs](https://empryo.com/docs/tools/morphs)) | Tier 1 chrome + Tier 2 surface kinds (text, table, tree, diff, form, chart, raster, image…) (0002, 0090) | **Empryo** in richness; **Orrery** in strictness |
| Declarative vs code | Declarative JSON, plus `view` (inline JS ES module, "not in a sandbox") and `frame` (sandboxed iframe) | Declarative only; `renderers` withdrawn (0085) | **Orrery** for safety and portability; **Empryo** for expressiveness |
| Who draws | The app draws every block; "the app decides the shape, not the morph" | The client in use draws; an extension is never a client (0085) | Tie |
| Placements | Tabs, side panes, sidebar, floating cards, composer dock, full canvas, title bar, status bar, chat header, workspace tab | `inline`, `footer`, `band`, `pane.left`, `pane.right`, `hidden` (0087) | **Empryo** in number; Orrery's set works in a terminal too |
| Fallback | Unknown parts skipped; a morph for a newer runtime "shows its fallback text"; cards show text with starting values in TUI/headless/ACP ([interactive answers](https://empryo.com/docs/tools/interactive-answers)) | Native → sender's fallback → a text form the same in every client, also in `run -p --json` (0086) | **Orrery** (one specified order everywhere) |
| Multi-client | TUI, desktop, phone, another computer, ACP editors; morphs are **desktop only** | TUI (ratatui, Ink), ADE, Cloud web, phone, json, stock AG-UI clients; one tree for all | **Orrery** for one UI everywhere; **Empryo** for shipped clients |
| Terminal / web / mobile | Native iOS, watchOS, Android apps (beta, invite) | Phone is the web app as a PWA (platform vision §2) | **Empryo** on mobile |
| Extension languages | Shell commands (hooks), MCP servers, helper scripts run by `bun`/`node`/`python3`/`deno`, JS `view` | `wasm`, `node`, `python`, `process` (any language), `native` | **Orrery** |
| Isolation | Hooks and helpers are local processes; `view` runs in the app; `frame` is sandboxed | Process per extension; capability tokens; only `wasm` is a real sandbox ([overview](../../../docs-site/extend/overview.md)) | **Orrery** |
| Wire protocol (extensions) | Hooks: JSON on stdin, exit code 2 blocks ([hooks](https://empryo.com/docs/tools/hooks)); morphs: a JSON Schema | JSON-RPC with `Content-Length` framing; `context-api.json` lists every call (0073) | **Orrery** |
| Permissions / grants | Approval bound to content (fingerprint, "reach" computed before enabling); org policy can require Ed25519 signatures; hooks fail open unless `failClosed` | Policy engine mints a token per call; grants per extension; `ui(<placement>)` rules; audit of every decision (invariants 1, 2) | **Orrery** for the boundary; **Empryo** for the "reach" summary shown to the person |
| Lifecycle / resident | Helpers restart on crash; pulses back off; sockets open only while the morph is on; `resident: true` on MCP servers means "always send tools" | Supervisor starts on first use, parks idle, backs off on crash, marks broken; `resident = true` keeps a UI extension up (0089) | **Orrery** |
| Agent over UI | `show` tool draws cards (40 parts, sliders, formulas, no model round trip); "live views" are agent-written React in a sandbox with no network | Core `ui.show` / `ui.hide` tools, searchable, schema-checked (0088) | **Empryo** (interactive, computed locally) |
| Asking the person | Numbered options on phone; plan review; ACP permission requests | `person.ask` kinds choose, confirm, text, form; consent element host-only (0083, 0041) | Tie |
| Tools | Compound tools (`rename_symbol`, `move_symbol`, `refactor`, `project`, `navigate`, `ast_edit`) ([compound tools](https://empryo.com/docs/concepts/compound-tools)); browser, computer use, Python kernel | Tools from extensions, namespaced; visible set, hide/show, selector and `tools.search` (0082) | **Empryo** on shipped tools; **Orrery** on offering control |
| Providers | ~30 listed incl. gateways, coding plans, Bedrock, Ollama/LM Studio auto-detect, key rotation on quota ([providers](https://empryo.com/docs/providers/overview)) | Each provider an extension on its native wire, named instances, `openai-compat` (plan 03, 0003) | **Empryo** on breadth; tie on mechanism |
| MCP | stdio, Streamable HTTP, SSE, OAuth; prompts/resources/sampling not documented ([mcp](https://empryo.com/docs/tools/mcp)) | HTTP, SSE, OAuth 2.1, prompts as commands, resources; sampling and elicitation through the host (0084); connector replaceable | **Orrery** (documented) |
| Hooks compatibility | Reads Claude Code, Copilot CLI and Codex hook files unmodified | Interceptors at five phases from a process (0081); no foreign hook format read | **Empryo** |
| Sessions | One file per session in `.empryo/sessions/`; export md/json; `/session bundle` tar.gz handoff; `/import` from Claude Code, Codex, OpenCode ([sessions](https://empryo.com/docs/tools/sessions)) | Append-only event thread; resume, fork; Cloud keeps sessions and moves them between machines (0006, 0022, platform 0013, 0014) | **Orrery** on handoff; **Empryo** on import |
| Checkpoints / rollback | Per prompt, git refs under `refs/empryo/`, `/checkpoint undo N`, redo ([checkpoints](https://empryo.com/docs/tools/checkpoints)) | A compaction is a checkpoint (0080); no file rollback found in `docs-site/` | **Empryo** |
| Multi-agent | Dispatch up to 24 tasks, 16 concurrent; resident subagents; cross-tab file claims and messages ([dispatch](https://empryo.com/docs/agents/dispatch), [cross-tab](https://empryo.com/docs/agents/cross-tab)) | Core lineage, ceilings, locks, messaging, deadlock watchdog; shape by extension (invariant 13, 0014) | **Orrery** on guarantees; **Empryo** on shipped features |
| Workflows | Graph (agent, judge, parallel, join, gate, loop, shell) designed by an agent via `/orchestrate`; format undocumented ([workflows](https://empryo.com/docs/agents/workflows)) | Workflows are an extension contribution on core's run APIs (plan 11) | Unclear |
| Context · memory | Genome in every prompt; Marionette pre-survey; compaction at 95% mostly without a model; memory DB with offline embedder, 3 per turn ([compaction](https://empryo.com/docs/context/compaction), [memory](https://empryo.com/docs/tools/memory), [marionette](https://empryo.com/docs/concepts/marionette)) | Builder, sections, compactor, memory each a core default with a config override (0080); memory not built | **Empryo** today |
| Config | JSON, global + project, session override; global-only keys; typo hints; agent `settings` tool ([configuration](https://empryo.com/docs/reference/configuration)) | TOML layers incl. managed clamp; every flow writes a key (0003); profiles carry env (0060) | Tie; Empryo's chat `settings` tool is a plus |
| Security · trust | Keychain/DPAPI; secrets via `{{secret:NAME}}` never reach model; device trust levels `ask`/`link`/`wifi`/`tailnet`; project config can run programs ("review before opening") | Workspace extensions load only once trusted; extensions never hold a secret; managed clamp; relay TLS-only, trusted (platform 0008) | **Orrery** on the boundary; **Empryo** on per-file "reach" UX |
| Standards | ACP v1 + v2 (acp-tck "CONFORMANT"), MCP, JSON Schema, A2UI import named on the morphs page | AG-UI (stock client works, 0072), MCP, JSON-RPC, WASM components | **Orrery** for open client wire; **Empryo** for editor integration (ACP) |
| DX · SDKs | No extension SDK found; JSON Schema for morphs; Cellwright agent writes morphs; starter templates | `@orrery/ext`, Rust SDK, binding tests, examples (`node-client`, `ci-watch`), conformance fixtures | **Orrery** |
| Testing / conformance | 260-check suite on three OSes and three modes, fake model only; agent exploration with two-reviewer gate ([immune system](https://empryo.com/blog/the-immune-system)) | Conformance fixtures every client must pass; ConPTY and `run -p` tests; fixture provider | Tie: Empryo tests the product, Orrery tests the contract |
| Deployment | Local; another computer over LAN/Tailscale (never the relay); phone via Wi-Fi, Tailscale or "the Empryo relay" | Local; `orrery node`; relay (nodes dial out); Cloud instances; sessions in containers (platform 0001–0009) | **Orrery** (hosted option, containers) |
| Openness · licence | Proprietary v3; free use incl. commercial work; no redistribution or hosting without a licence | `license = "MIT"` in the workspace `Cargo.toml`; repositories private (platform 0027) | Unclear: neither is public source today |
| Maturity | Shipping product, many releases, phone beta, morphs "experimental" | Many parts built, many planned; plan 41 partly built (ADE wave and proof open) | **Empryo** |

## 3. Each aspect in short

### Product model
Empryo optimises one agent for coding: map first, edit by symbol, verify. Orrery is a frame in which
that agent is one possible assembly. **Verdict:** different goals; Orrery for harness authors, Empryo
for people who want a coding agent today.

### Core architecture
Empryo's architecture page "doesn't document its process model, … host/client split, protocols"
([architecture](https://empryo.com/docs/concepts/architecture)). What is stated: one engine per
project, a separate engine per worktree, a client that "draws the screen and handles local input"
for remote machines. Orrery's kernel owns the loop and every resource handle; extensions reach it
only through tokens (`architecture.md` §3). **Verdict: Orrery**, because the boundary is written and
enforced; Empryo's may be similar but is not published.

### UI model
- Empryo has two declarative layers: **cards** the agent emits in chat, and **morphs** the person
  installs. Morphs are generous: kanban boards, forms, feeds (`pulses`) fetched by the app on a
  schedule, `{{holes}}` with filters, controls that call an API, ask the agent, or open a panel —
  "every control acts when you click it" ([morphs and cells](https://empryo.com/blog/morphs-and-cells)).
- Two escape hatches: `view` (JS in the app, approved by exact code, blockable by org policy) and
  `frame` (sandboxed iframe, can host an MCP App view).
- Morphs only add: "never removes, hides or renames anything the app already has"; slots that
  replace the transcript keep "a restore control the morph cannot remove". This parallels our
  invariant 12 (chrome is the host's).
- Morphs are desktop-only; cards degrade to text in TUI, headless and ACP; live views show a summary
  on phones.
- Orrery: one tree, every client, a fixed fallback order, a text form for headless, no extension code
  in a client. **Verdict:** Empryo richer on the desktop; Orrery more portable and safer.

### Extension model
Empryo has no general extension API in its docs. Extension points are: hooks (shell, Claude Code
format), MCP servers, skills, custom agents/profiles (Markdown), morphs/cells (JSON + optional
helpers), and two binary "addons" (`proxy`, `neovim`) ([addons](https://empryo.com/docs/tools/addons)).
A cell can add rules, read-only HTTP lookups, tool guards and state, but cannot start work on its own.
Orrery's extensions provide tools, providers, agents, workflows, interceptors, commands, skills, MCP,
clients, elements and views, in any language, one process each. **Verdict: Orrery.**

### Agent capabilities over UI
Empryo's `show` cards hold sliders and switches whose values feed formulas locally, "without another
message to the model"; live views are agent-written React, sandboxed, with "Ask to fix". Orrery's
agent places static surfaces with `ui.show`; a surface interaction is an `Intent` back to the host.
**Verdict: Empryo.**

### Tools, providers, MCP
Empryo ships many tools Orrery has not built (AST edit, LSP refactors, toolchain detection, browser
with element handles, computer use). Provider coverage is wide and includes key rotation on quota.
Orrery's MCP support is better documented (sampling, elicitation, prompts, resources). **Verdict:**
Empryo on tools and providers; Orrery on MCP.

### Sessions, persistence, resume, handoff
Empryo: per-project files, autosave per turn, export, bundle for another machine, import from three
other agents; checkpoints as private git refs with file restore. Orrery: event thread, resume and
fork, Cloud replication with leases and a handoff state machine. **Verdict:** Empryo for local undo
and import; Orrery for moving a live session between machines.

### Config and customisation
Both layer global → project → session. Empryo flags global-only keys that a repository cannot set
(`deviceTrust`, approvals, `forwardEnv`) and warns that a repo's config "loads in full, including
`mcpServers`, `providers`, `extraBody`, and hooks". Orrery holds workspace extensions until trust.
**Verdict:** tie; each has a piece the other lacks (Empryo's agent-editable settings; Orrery's
config-is-the-setup rule).

### Security and trust
Empryo's best idea is **content-bound approval**: a cell's rules, lookups, guards, secret names and
hosts are fingerprinted; any change re-holds it, and a "reach" list is shown before enabling. Hooks
fail open by default. Orrery has per-call tokens, audit, and grants, but its extension trust is per
extension and version, not a computed "reach" summary. **Verdict: Orrery** on enforcement, Empryo
on how the risk is shown.

### Protocols and standards
Empryo speaks ACP (both versions, conformance-tested) and MCP; its own client wire is undocumented.
Orrery speaks AG-UI to any client, JSON-RPC to extensions, WASM components for sandboxed ones.
**Verdict:** Orrery for an open client wire, Empryo for editor reach.

### DX
Empryo's DX is aimed at users: an agent writes your morph (Cellwright), profiles and agents from
chat. Orrery's is aimed at authors: SDKs, a call list, fixtures. **Verdict: Orrery** for builders.

### Deployment
Empryo: local, LAN/Tailscale to another computer, a relay for phones only, Wake-on-LAN. Orrery: the
same, plus a relay for every client, Cloud instances and sessions in containers. **Verdict: Orrery.**

### Openness and maturity
Empryo v3 is proprietary but free; Orrery declares MIT but keeps its repositories private. Empryo is
a shipped product with a large tested surface; Orrery is mid-build. **Verdict:** unclear on openness;
Empryo on maturity.

## 4. Ideas worth borrowing

Candidates only. Each names the level and decisions it would touch.

| # | Idea (Empryo source) | What it would be here | Touches |
|---|---|---|---|
| 1 | **Computed reach before enabling** ([morphs](https://empryo.com/docs/tools/morphs)) | `orrery ext show <id>` and the install prompt list hosts, grants, interceptor phases, placements and runs it may start, worked out from the manifest; any change to that list re-asks trust | Permissions; Extensions; decisions 0065, 0068/0069, invariant 1 |
| 2 | **Local interactivity in surfaces** ([interactive answers](https://empryo.com/docs/tools/interactive-answers)) | A `form`/`chart` surface whose inputs feed `{{formula}}` fields client-side, with no model call; text form shows starting values | UI; decisions 0002, 0086, 0090; plan 41 |
| 3 | **Read foreign hook files** ([hooks](https://empryo.com/docs/tools/hooks)) | A shipped extension that maps Claude Code/Codex `PreToolUse` etc. onto interceptors (0081), including `tool_paths` extraction and exit-code-2 blocking | Context·memory/Extensions; decision 0081 |
| 4 | **Checkpoints with file restore** ([checkpoints](https://empryo.com/docs/tools/checkpoints)) | Private git refs per turn; `/checkpoint undo N`; tied to 0080's "a compaction is a checkpoint" | Sessions; decisions 0006, 0080 |
| 5 | **ACP as a client role** ([acp](https://empryo.com/docs/surfaces/acp)) | An `acp` client extension mapping the AG-UI stream to ACP, opening Zed and similar editors | UI (a client is an extension); decisions 0037, 0072 |
| 6 | **Session import** ([sessions](https://empryo.com/docs/tools/sessions)) | `orrery session import` from Claude Code, Codex, OpenCode into the event thread | Sessions; decision 0006 |
| 7 | **Pulses: host-fetched feeds for a surface** ([morphs](https://empryo.com/docs/tools/morphs)) | A manifest-declared feed the host polls under the extension's `net` grant, filling a placement without keeping a process resident | Extensions; decisions 0089, 0003 |
| 8 | **Content-bound secret approval** ([morphs and cells](https://empryo.com/blog/morphs-and-cells)) | Secret *names* and destination hosts part of what trust approves; adding one re-asks | Permissions; platform invariant 2 |
| 9 | **Global-only keys** ([configuration](https://empryo.com/docs/reference/configuration)) | Mark keys a workspace layer may not set (beyond the managed clamp) and say so on load | Config; decision 0003, plan 10 |
| 10 | **Agent-editable settings with scope words** (same page) | A core `config.set` tool under consent, never for credentials, "globally" vs "for this project" | Config; decision 0003 |

## 5. Where Orrery is ahead

- **A boundary that is the product.** Capability tokens per call, audit of every decision, and
  invariants a user-built harness cannot cross; Empryo documents none of this.
- **Any language, one process each.** Extensions in Rust, Node, Python, any `process`, or WASM,
  supervised, parked and measured (0066). Empryo's code extension points are shell hooks and helper
  scripts.
- **One UI contract for every client.** The same tree drawn by ratatui, Ink, the ADE, the web and the
  phone, with conformance fixtures and a text form for headless (0002, 0042, 0086). Empryo's morphs
  are desktop-only.
- **An open client wire.** A stock AG-UI client works unmodified (0072); Empryo's engine API is not
  published.
- **The loop is replaceable.** Driver, routers and orchestrators are extensions (0008, 0078).
- **Hosted and moving sessions.** Relay for every client, Cloud instances, containers, handoff with
  leases (platform 0001–0014). Empryo's relay serves phones only.
- **MCP depth.** Sampling and elicitation through the host, a replaceable connector (0084).

## Limits

What this comparison could not verify, and where it may be wrong.

- **Empryo's internals are undocumented.** The architecture page says nothing on process model,
  protocols or storage formats; statements here about engines per worktree come from the desktop page.
  The private v3 source was not available.
- **Not every page was read.** About 35 of ~80 docs pages and 3 of 16 posts were fetched (surfaces,
  morphs, cells, hooks, MCP, sessions, checkpoints, config, providers, skills, agents, dispatch,
  workflows, cross-tab, memory, compaction, marionette, compound tools, model events, ACP, about,
  FAQ). Unread: recipes, `tools/routines`, `browser`, `computer-use`, `python-kernel`, `typesafe`,
  `lsp`, `languages`, `themes`, `context/*` except compaction, `providers/*` except overview,
  `reference/*` except configuration. A claim of absence ("no SDK found") may be wrong for those.
- **Fetched through a summariser.** Pages were read through a tool that summarises; quotes are the
  tool's quotes, not checked against raw HTML. One summary said the morphs post "doesn't mention
  A2UI" while the morphs docs page lists "an A2UI import"; the import's scope is unknown.
- **Claims not checked:** acp-tck conformance, the 260-check suite and its numbers, "76× smaller"
  summaries, offline embedder quality, phone relay encryption (the phone page does not describe it).
- **Orrery's side is partly plan.** Plan 41's checkboxes show waves 1–3 mostly done, but its "State"
  line still says "Not started", the ADE wave (W3.5) and the proof (W4.3) are open, and
  `placements.md` says the ADE does not draw placements yet. Memory (0080) and session search (0006)
  are not built. Verdicts for Orrery describe decided behaviour where the code may lag.
- **Platform docs disagree with a later decision.** `docs/architecture.md` says session history never
  lives on the control plane; platform decision 0013 has Cloud keep every session in Cloud mode. This
  page follows 0013.
- **Licence.** Orrery's `MIT` comes from `Cargo.toml`; no `LICENSE` file is at the repository root,
  and platform 0027 keeps the repositories private. Empryo's licence text (`/license.txt`) was not
  read, only the about page and FAQ summaries of it.
- **Snapshot.** Empryo ships often ("new blocks arriving in most releases"); this page is as of
  2026-10-31.
