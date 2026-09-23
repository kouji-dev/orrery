# Orrery — Core + Clients Architecture Spec

**Status:** draft for review · **Date:** 2026-09-11

---

## 1. The bet

Orrery stops being a desktop app with git features and becomes **one engine with several faces**.

| Today | Proposed |
|---|---|
| Tauri app owns all logic | `orrery-core` (Rust) owns all logic |
| Agents run locally | Placement abstracted — local today, SSH / VPS / container later |
| Git only | Integration-aware (GitHub, GitLab, …) |
| Terminal UI only | Terminal **and** structured chat, same session |
| One UI density | Full IDE mode **and** compact review mode |
| GUI only | GUI **and** CLI, equal citizens |

The unlock: per-agent execution placement + fleet-level review is still unbuilt. Everything else here is plumbing that makes that shippable.

---

## 2. Shape

```
              ┌──────────────┐   ┌──────────────┐
              │ Desktop (UI) │   │ orrery CLI   │
              └──────┬───────┘   └──────┬───────┘
                     └────────┬─────────┘
                              │  typed event stream + commands
                     ┌────────▼─────────┐
                     │   orrery-core    │
                     │  (Rust daemon)   │
                     └────────┬─────────┘
        ┌──────────┬──────────┼──────────┬──────────┐
        │          │          │          │          │
   WorkspaceMgr Integration ExecutionHost  Session   Placement   Agent
                 Adapter                 Transport   Policy   Environment
```

**Rule:** clients render and dispatch. Clients hold **no** domain logic. If a behaviour would differ between CLI and GUI, it is a rendering choice, not a branch in core.

---

## 3. The abstractions

### 3.1 IntegrationAdapter — *where the code lives socially*

Responsibility: remotes, PRs/MRs, reviews, CI status, auth.

```rust
trait IntegrationAdapter {
    fn identify(&self, remote: &GitRemote) -> Option<RepoRef>;
    async fn list_requests(&self, repo: &RepoRef) -> Vec<ChangeRequest>;
    async fn open_request(&self, repo: &RepoRef, spec: NewRequest) -> ChangeRequest;
    async fn checks(&self, r: &ChangeRequest) -> Vec<CheckRun>;
    fn capabilities(&self) -> IntegrationCaps;
}
```

| Varies | Does not vary |
|---|---|
| Auth flow, API shape, naming (PR vs MR) | `ChangeRequest`, `CheckRun`, `ReviewThread` |
| Draft semantics, required-reviewer rules | The review UI |

- Normalise vocabulary **in core**, once. Clients never say "MR".
- `IntegrationCaps` is how you degrade gracefully (Gitea has no merge queue; hide, don't crash).
- Ship GitHub first, GitLab second — the second one proves the trait is real.

### 3.2 ExecutionHost — *where the process runs*

Responsibility: spawn, kill, filesystem access, port forwarding, lifecycle.

```rust
trait ExecutionHost {
    async fn spawn(&self, cmd: Command, cwd: RemotePath) -> ProcessHandle;
    async fn fs(&self) -> Box<dyn FileSystem>;   // read/write/watch
    fn latency_class(&self) -> LatencyClass;     // Local | Lan | Wan
    fn capabilities(&self) -> HostCaps;          // pty? watch? forward?
}
```

Implementations: `LocalHost`, `SshHost`, `ContainerHost`, later `CloudHost`.

> **Near-term:** only `LocalHost` is built. The trait exists now so the later switch is cheap — the abstraction is the deliverable, not the remote capability. Remote execution, when it arrives, is a **paid** tier (§8.2).

**The hard part is not SSH — it is the filesystem.** Local code assumes free, instant, watchable I/O. Over WAN it is none of those.

| Assumption to kill | Replacement |
|---|---|
| Sync file reads anywhere in the UI | All FS access async, through `FileSystem` |
| inotify-style watching is free | `watch()` may be polled or unavailable — check `HostCaps` |
| Diffs computed client-side | Diffs computed **host-side**, shipped as results |
| Git commands run near the UI | Git runs adjacent to the working tree, always |

`latency_class` is not decoration — it drives prefetch, debounce and whether to render a file tree eagerly.

### 3.3 SessionTransport — *how the agent talks*

This is the terminal-vs-chat question. Resolution: **neither wins, both are renderings of one typed stream — and neither feeds the git UI.**

#### Two channels, not one

The original draft had this wrong. Repo state is not session state.

| Channel | Nature | Feeds |
|---|---|---|
| `SessionEvent` stream | Transient, ordered, per-session | Terminal view, chat view |
| Repo state queries | Current, queryable, per-worktree | Diffs, graph, staging, blame, conflicts, history |

They feel like one thing today only because everything is local and the agent lives inside the terminal you're watching. Separating them is what makes the advanced git surface survive both the chat load and remote execution.

**Rule:** the filesystem and git are the source of truth for what changed. The agent's stream is not.

Why this matters:

- Agent self-reporting is unreliable. Deriving diffs from the stream would make git tooling only as good as the agent's honesty.
- A dumb PTY agent still gets the full diff experience, because nothing was ever asked of it.
- Changes from you, from a rebase, from a teammate's push show up identically to agent changes.
- Chat mode loses zero git functionality — the diff surface is rendered from the same queries in both loads.

#### The stream

Scoped to **conversation only**. This is a much lower bar than "reconstruct the IDE", and it is exactly what ACP already covers.

```rust
enum SessionEvent {
    Pty(Bytes),                        // raw terminal bytes
    Message { role, content, id },     // structured turn
    ToolCall { name, args, id },
    ToolResult { id, outcome },
    Status(AgentStatus),
    Cost(TokenUsage),
    Invalidate(WorktreeId),            // "something changed — re-query"
}
```

`Invalidate` replaces the old `FileEdit`. It carries no diff content: it is a cache-invalidation hint, and the client answers it with a repo state query. If the hint is missed, a filesystem watch catches it anyway — the hint is an optimisation, never a correctness requirement.

| Transport | Emits | Use |
|---|---|---|
| `PtyTransport` | mostly `Pty` | any CLI agent, legacy, escape hatch |
| `AcpTransport` | `Message`, `ToolCall`, `ToolResult` | agents speaking ACP — the good path |
| `ApiTransport` | same as ACP | direct provider calls, headless |

- Chat view renders `Message`/`ToolCall`, ignores `Pty`. Terminal view renders `Pty`, collapses the rest into inline chips. **Same session, toggleable live.**
- Compact mode is a client that subscribes to the structured variants and to repo state — not a reduced feature set.

### 3.4 WorkspaceManager — *what you are working on*

Sits on top of the others. Owns projects, worktrees, agent tabs, attention state.

```rust
struct Workspace {
    project: ProjectRef,
    host: Arc<dyn ExecutionHost>,   // placement decided here
    integration: Option<Arc<dyn IntegrationAdapter>>,
    environment: AgentEnvironment,  // resolved MCP/skills for this scope
    worktrees: Vec<Worktree>,
    sessions: Vec<Session>,
}
```

- **One attention predicate lives here.** The v2 audit found five that could disagree; this is the place they collapse into one.
- Placement policy is per-agent, not per-project: same repo, one agent local, one on a VPS.

### 3.5 AgentEnvironment — *what the agent can use*

> **Priority: last (phase 9).** Complementary, not structural — no other abstraction depends on it, and agents run fine with zero MCP servers or skills. Specified here so the design is settled and configuration doesn't need retrofitting later; deferred in build order behind everything that other components sit on top of.

MCP servers, skills and plugins, configured once and made to exist wherever the agent runs. Without this, remote execution is a downgrade: the agent on `vps-1` silently has fewer capabilities than the one on your laptop.

#### Activation matrix

| Level | Holds | Wins on conflict |
|---|---|---|
| Global | Servers/skills available everywhere | lowest |
| Workspace | Enabled/disabled set, overrides | middle |
| Project | Project-specific servers, credential scope | highest |
| Spawn flags | Explicit `--with` / `--without` | absolute |

Resolution happens once, at spawn: the matrix flattens to a concrete set, which is then materialised on the target host.

#### Provisioning modes

Declaring *that* a server is enabled is not enough — the environment must declare **how it is provided on the target host**.

| Mode | Meaning | Cost |
|---|---|---|
| `Bundled` | Core ships it; installed on the host at spawn | Startup time, host disk |
| `HostLocal` | Must already exist there; fail fast if absent | Zero, but brittle |
| `Forwarded` | Runs on your machine, tunnelled to the remote agent | WAN latency per call |

`Forwarded` is what makes "seamless whether local or remote" literally true, and it is the expensive one — a chatty stdio MCP server over WAN is latency you will feel on every tool call. Mark forwarded servers in the UI so the cost is visible rather than mysterious.

#### The Catalog (curated, first-party)

A **curated first-party catalog** of MCP servers, skills and plugins that Orrery knows how to install. Not a marketplace: no third-party publishing, no two-sided supply, no user-supplied entries.

**Decided:** users cannot bring their own. New entries arrive through a contribution process — a PR or a feature request against Orrery — and ship as part of the product. This is a deliberate constraint, and it buys a lot:

| Dropped because entries are first-party | Why |
|---|---|
| Signing | Entries are code you control, not artifacts from strangers |
| Moderation, ratings, reviews | No third-party supply to police |
| Trust model, publisher identity | One publisher |
| Arbitrary-recipe sandboxing | Recipes are reviewed before merge |

What survives: stable IDs, versioning, per-platform recipes, health checks.

**Entry representation — JSON by default, trait as escape hatch.**

| | JSON entry | Rust trait impl |
|---|---|---|
| Install logic | Declarative steps | Arbitrary code |
| Updating the catalog | Ship a data file | Requires an app release |
| Handles unusual installers | Poorly | Yes |
| Validation | Schema | Compiler |

Most MCP servers install the same handful of ways — fetch a binary, run a package manager, clone and build. Those are JSON, and new ones can land without cutting a release. The awkward minority implement a `CustomProvisioner` trait.

> **Why not all traits:** if every entry is compiled in, tool availability becomes coupled to release cadence. Fine at a dozen entries, painful at fifty.

```rust
struct CatalogEntry {
    id: EntryId,                     // stable, namespaced
    version: SemVer,
    kind: Kind,                      // McpServer | Skill | Plugin
    provisioning: Vec<Provisioning>, // ordered preference
    install: Install,                // Recipes(Vec<InstallRecipe>) | Custom(ProvisionerId)
    requires: Requirements,          // runtime, min version, credentials
}

struct InstallRecipe {
    platform: PlatformSpec,          // os + arch
    steps: Vec<Step>,                // fetch, extract, run
    verify: HealthCheck,             // did it actually come up?
}

trait CustomProvisioner {            // escape hatch, compiled in
    async fn install(&self, host: &dyn ExecutionHost) -> Result<Installed>;
    async fn health(&self, host: &dyn ExecutionHost) -> Health;
}
```

**Injection, end to end:**

1. User enables entry `X` at global / workspace / project level.
2. Agent spawns on host `H`; matrix resolves to a concrete set.
3. For each entry, pick the first `Provisioning` mode viable on `H`.
4. If `Bundled`: run the recipe matching `H`'s platform (or the custom provisioner), health-check.
5. If already present at the right version, skip — installs cached per host.
6. Launch the agent with the resolved set wired in.

The user configures once. Local and `vps-1` are the same configuration; only step 4 differs, invisibly.

**Contribution path:** PR or feature request → recipe written and reviewed → merged → available to all users on next release (JSON entries may ship out-of-band). Opening this to third parties is a future decision that would reintroduce everything in the dropped table above — treat it as a one-way door.

*Note:* no conflict with the standing rejection of an Orrery MCP **server**. That was Orrery exposing itself as a tool; this is Orrery installing tools for agents.

### 3.6 PlacementPolicy — *which host a new agent gets*

Present in the diagram, deliberately thin. Its job is to stop the user choosing a host on every spawn.

| Input | Example |
|---|---|
| Project default | `api` always runs on `vps-1` |
| Task shape | long build → remote; quick edit → local |
| Host state | target at capacity → fall back local |
| Explicit override | `--host` always wins |

```rust
trait PlacementPolicy {
    fn resolve(&self, task: &TaskSpec, project: &ProjectRef) -> HostId;
}
```

**v1 is a constant plus a default.** The trait exists so the call site is real and placement logic never smears into `WorkspaceManager` — but the actual policy stays dumb until there is usage data showing what people pick.

Relationship to `SessionTransport`: orthogonal, decided at the same moment. Placement *constrains* transport — a WAN host may not offer a usable PTY, forcing the ACP path — but local+chat and VPS+terminal are both valid. Two axes, four combinations.

---

## 4. Mode model

| | Full mode | Compact mode |
|---|---|---|
| Audience | Developer working | Developer reviewing / on the move |
| Surfaces | Tabs, graph, file tree, editor, terminal | Chat, diffs, approve/reject, status |
| Subscribes to | All `SessionEvent` variants | Structured variants only |
| State model | **identical** | **identical** |

Sessions persist across desktop restarts in both modes — the daemon outlives the window (§8.2).

**Non-negotiable:** compact is derived by *not rendering*, never by a parallel implementation. One density flag, one route, one state tree. The moment compact grows its own logic, you have rebuilt the five-changed-file-list problem you just deleted.

Future: compact mode is also what makes a web or mobile review client possible — it needs no PTY, no local FS.

---

## 5. CLI surface (sketch)

```
orrery project add <path|url>
orrery project list

orrery host add vps-1 --ssh user@host
orrery host list

orrery run "<task>" --project api --host vps-1 --agent claude
orrery ps                       # live agents, any host
orrery attach <id>              # pty or chat, --mode
orrery diff <id>                # host-side diff
orrery approve <id> | reject <id>

orrery pr open <id> --title ...  # provider-agnostic
orrery pr list --project api

orrery env list --project api          # resolved MCP/skills for this scope
orrery env enable <name> --workspace
orrery env add <url|manifest> --mode forwarded
```

- CLI is a client of the daemon, not a second implementation. `orrery run` with no daemon spawns one.
- Scriptable output: `--json` on everything that lists.
- This is also your CI story later — the same binary runs agents in a pipeline.

---

## 6. Sequencing

| Phase | Delivers | Gate |
|---|---|---|
| **0** | Resolve A0.5 headless mode | Blocks everything below |
| **1** | Extract `orrery-core`; desktop becomes a client | No behaviour change visible |
| **2** | `SessionEvent` + `PtyTransport`; chat view alongside terminal | ACP path proven |
| **3** | `ExecutionHost` + `LocalHost`; async FS everywhere | No UI regression on local |
| **4** | `SshHost` | Remote agent runs end-to-end |
| **5** | `IntegrationAdapter` + GitHub | PR review inside Orrery |
| **6** | CLI | Parity with GUI for spawn/attach/diff |
| **7** | Compact mode | Derived, not rebuilt |
| **8** | GitLab | Validates the trait |
| **9** | `AgentEnvironment` + curated catalog | Tools provisioned automatically on any host |

Phases 1–3 are refactors with no demo value. That is the cost of the bet — worth naming now rather than discovering in month two.

**Phase 9 is deliberately last.** `AgentEnvironment` and the catalog are complementary, not structural: unlike the other bricks, nothing else is built on top of them. An agent runs perfectly well on any host with no MCP servers and no skills — the baseline is a working agent, and tooling is an upgrade to it. Designed now (§3.5) so the shape is settled and config doesn't need retrofitting; built once placement, integrations and the clients are real.

---

## 7. Risks

1. **Refactor without a demo.** Three phases of invisible work. Mitigation: keep phase 2's chat view as the visible carrot.
2. **The FS abstraction leaks.** Every sync read you miss becomes a WAN hang. Treated as an implementation concern, not a design blocker — but the type-level guard in phase 3 is what makes it cheap later. Since everything runs local for now, leaks stay invisible until `SshHost`: this is the risk most likely to be discovered late.
3. **Scope doubling.** IDE depth *and* agent experience *and* project management *and* performance — all four declared as differentiators (§8). This is a deliberate choice, not an oversight, but it means no single axis carries the pitch and every axis must be at least credible. The mitigating factor is that phases 1–3 serve all four at once.
4. **Running install steps on user machines.** The catalog executes recipes on hosts the user owns. First-party curation removes the trust problem but not the blast radius — a bad merged recipe is a bad day on someone's VPS. Health checks and review stay load-bearing.
5. **Forwarded MCP latency.** Accepted, not mitigated (§8) — MCP's current cost profile is what everyone already lives with. Revisit only if `Forwarded` turns out to be the common case rather than the exception.
6. **ACP maturity.** If the agents you care about don't speak it well, phase 2 stalls and PTY stays primary longer than planned. Given that transport is now a top-priority abstraction, this risk moved up.

7. **Paid remote with unresolved persistence.** Charging for remote execution implies reliability guarantees, and session persistence on a VPS is still unspecified (§9.1). Don't price it before you know what owns the session.

---

## 8. Decisions

Answers given 2026-09-11. These are settled unless revisited.

| # | Question | Decision |
|---|---|---|
| 1 | Differentiator | **Several, deliberately.** A real IDE *plus* the agent experience *plus* project management — and best-in-class performance across the whole stack. Not a single-axis bet. |
| 2 | Session persistence across desktop restart | **Yes.** Straightforward locally (already a daemon); remote persistence is an open implementation problem. Remote execution will be **paid**, not free. |
| 3 | Compact mode packaging | **Same codebase, UI-side work.** Mostly trimming surfaces; transport optimisations possible later, but not the mechanism. |
| 4 | CLI — product or implementation detail | **Both.** It is the extracted core, callable from a terminal, doing the full job with no interface attached. |
| 5 | Integration scope for v1 | **Full.** Read *and* write — open PRs, comment, review. Build toward the finished product, not a read-only stepping stone. |
| 6 | Catalog scope | **Deferred to phase 9, fully specified now.** Curated first-party only; users cannot bring their own. Entries arrive via PR / feature request. |
| 7 | Provisioning modes | Explained; all three retained in the design. Moot until `SshHost` lands. |

### Scope corrections from this round

- **Remote execution is not near-term.** The point of `ExecutionHost` right now is the *abstraction*, so switching implementations later is cheap. Everything runs local for the time being.
- **FS abstraction is an implementation concern**, not a design blocker — solved when it is built.
- **Forwarded-MCP latency is not a live worry.** Everyone uses MCP as-is today; the cost is accepted.
- **Highest-value abstractions right now:** the git layer, chat integration, and the transport layer. These get attention before hosts and catalogs.

---

## 9. Still open

1. **Remote session persistence.** A daemon survives a desktop restart locally. On a VPS, what owns the session — a persistent `orrery-core` on the host, a multiplexer, or reattachment to a detached process? This decides whether `SshHost` is a transport or a deployment target, and it is the largest unresolved question in the doc.
2. **Paid remote — where does the boundary sit?** Is the paid thing Orrery-managed infrastructure, or bring-your-own-VPS with Orrery orchestrating it? Different products, different margins, different support burden.
3. **"Best performance in the whole infrastructure" — measured how?** Without a benchmark you defend publicly, it is a claim rather than a differentiator. Which numbers, against which competitors?
4. **Full forge write access needs a permission model.** If agents can open PRs and comment, what can an agent do unattended versus what requires your confirmation? Worth settling before phase 5, not during.
5. **Compact mode — is it also the mobile/web answer?** It needs no PTY and no local FS, which makes it the only viable shape for a non-desktop client. If that is the intent, it changes how hard the client boundary must be.
6. **Catalog contribution in practice.** Who writes recipes, and how many entries make phase 9 worth shipping at all?

---

## 10. Next step

Produce a Claude Design prompt reflecting this architecture — the two modes, chat-alongside-terminal, and the git surfaces fed by repo queries rather than the session stream — then review whether the UI direction holds up before any code moves.
