# Session limits on a cloud instance

What one cloud session may use, what the node notices by itself and what it does, and how sessions
are isolated today and later. The settled defaults are [decision 0009](decisions/0009-session-limits.md);
this page is the research behind them (plan [07](plans/07-cloud-instance.md)). Researched 2026-10-13.

Status: **defaults, keys, admission, retention and the diagnosis loop built** (`orrery-config`
`[node]`/`[session]`, `orrery-runner` `Limits::from_config`/`for_repo`, the node's
`cmd::node_limits` and `cmd::node_sessions`; release-readiness §1 "Limits keys"). Not built: the
hard disk quota (§5), a hung *tool* past `toolTimeoutMs` (the harness's
own budget), sidecar limits. Nothing here has run on a paid instance yet.

## 1 · What an instance has

The sizes `cloud/server` offers (built-in catalogue `server/src/sizes.rs`, the same rows in
[`cloud/sizes.toml`](../cloud/sizes.toml); `CLOUD_SIZES` names a file that replaces it), with the
prices it bills today:

| Size | Hetzner type (API `server_type`) | vCPU | RAM | Disk | Hetzner €/mo incl. IPv4 | Our fee €/mo | Total €/mo |
|---|---|---|---|---|---|---|---|
| Small | `cx23` | 2 | 4 GB | 40 GB | 5.99 | 4.00 | **9.99** |
| Medium | `cx33` | 4 | 8 GB | 80 GB | 8.99 | 6.00 | **14.99** |
| Large | `cx43` | 8 | 16 GB | 160 GB | 16.49 | 9.00 | **25.49** |

**Provider side, verified 2026-10-13.** Hetzner replaced the CX Gen2 line (`cx22`/`cx32`/`cx42`,
now on its [deprecated plans](https://docs.hetzner.com/cloud/servers/deprecated-plans/) page) with
CX Gen3 `cx23`/`cx33`/`cx43`, same vCPU/RAM/disk, shared Intel/AMD, 20 TB traffic, Germany/Finland
only ([cost-optimized page](https://www.hetzner.com/cloud/cost-optimized/),
[Cloudfleet on CX Gen3](https://cloudfleet.ai/blog/partner-news/2025-10-hetzner-cloud-introduces-new-shared-vcpu-server-families-cx-gen3-and-cpx-gen2/)).
Prices are Hetzner's own [15 June 2026 adjustment](https://docs.hetzner.com/general/infrastructure-and-availability/price-adjustment/)
(new orders and rescales; VAT and IPv4 excluded): CX23 €3.99 → **€5.49**, CX33 €6.49 → **€8.49**,
CX43 €11.99 → **€15.99** (CX53 €29.49; Arm CAX11/21/31 €5.99/10.49/20.99; AMD CPX22/32/42
€19.49/35.49/69.49). A primary IPv4 is **€0.50/mo** ([primary IPs](https://docs.hetzner.com/cloud/servers/primary-ips/overview/));
an instance gets one, so the provider figure above includes it (CostGoat's
[calculator](https://costgoat.com/pricing/hetzner) lists the same €5.99/8.99/16.49 incl. IPv4).
Earlier figures in this page (€4.35/8.09/16.19, pre-April 2026) are gone. The fee per size is
unchanged (decision 0005: provider + our margin), so each total rose by the provider's rise.

Not checked here, and needed before the first paid instance (release-readiness "Hetzner
untested"): **availability** — on 2026-10-13 hetzner.com shows every cost-optimized and regular
type as "currently unavailable", and third parties report the CX line out of stock since mid-2026
([AgentDeals](https://agentdeals.dev/hetzner-pricing-2026)); and the API names, which Hetzner
writes lowercase (`cx23`) — confirm with `GET /v1/server_types?name=cx23` (and its `deprecation`
per location) on the manual run. The `server_type` and price are one edit to the catalogue file,
never a release; `aliases` keep `cx22`/`cx32`/`cx42` resolving for instances ordered before.

What is not available to sessions:

| Taken by | RAM | Disk |
|---|---|---|
| Ubuntu, `dockerd`, `containerd`, `orrery node`, page cache headroom | 0.75–2 GiB (the *reserve*, §2) | ~3 GB |
| `orrery-universal` image (shared, read-only lower layer) | — | 10–15 GB (`cloud/image/README.md`) |
| Package caches `/caches/*` (pnpm, cargo registry, m2, pip) | — | grows; budget 5 / 10 / 20 GB |
| Per-repo cache images `orrery-cache:<repo>-<lock>` | — | 0.5–3 GB each |

A 4 GB "Small" shows ~3.7 GiB to the kernel; the reserve is taken from that.

## 2 · Per-session defaults

**Rule.** Memory is the one resource that is never overcommitted: there is no swap, so the sum of
the running sessions' memory limits stays under `RAM − reserve`. CPU is compressible and is
overcommitted, with equal CPU shares so contention is fair. A hibernated session holds disk only.

| Size | Reserve | Running at once (`node.max_sessions`) | Memory / session | CPUs / session | PIDs / session | Disk / session (layer + workspace) |
|---|---|---|---|---|---|---|
| Small | 1 GiB | **2** | **1.25 GiB** | 2 | 4096 | 6 GiB |
| Medium | 1.5 GiB | **3** | **2 GiB** | 2 | 4096 | 10 GiB |
| Large | 2 GiB | **5** | **2.5 GiB** | 3 | 4096 | 15 GiB |

- **Memory follows `max_sessions`.** Unset `session.memory` is `floor((RAM − reserve) / max_sessions)`
  rounded down to 0.25 GiB. `node.max_sessions = 1` on a Small gives one 2.5 GiB session, which is
  what a Rust or Java build wants; the default favours two light sessions.
- **A repo may ask for more** with `[resources] memory = "6g"` in `.orrery/environment.toml`, up to
  `RAM − reserve`. The node admits a session only when its memory fits beside the running ones;
  otherwise the session waits and says why ("waiting for room: 2 sessions running, this repo asks
  6 GiB"). Nothing is killed to make room.
- **PIDs 4096**, not 1024: `pids.max` counts threads, and a JVM build plus headless Chromium passes
  1024. 4096 still stops a fork bomb.
- **Disk** is the writable layer *and* the workspace (`/work` is a bind mount, not counted by
  `StorageOpt size`). Hetzner's root disk is ext4, where overlay2 refuses `size`, so the hard quota is
  dropped there (entry 14). Until it is hard (§5), the node enforces disk by measuring (§4).
- **Sidecars** (`[[service]]`) get 512 MiB, 0.5 CPU, 256 PIDs each, counted in the session's memory
  admission. Today they have no limits (`security.md` §2.5).
- **Small and the image.** A 10–15 GB image on a 40 GB disk leaves ~17 GB for two sessions, caches
  and hibernated sessions. Small is fit for JS/Python repos; a slimmer image tag is the fix if Small
  sells.

### Time

| What | Default | Key | Today |
|---|---|---|---|
| Idle → hibernate (container stopped, layer kept) | 15 min | `node.idle_minutes` | built |
| Hibernated, no message → removed | 14 days; notified 2 days before | `node.retain_days` | built (hourly sweep) |
| Worktree a moved session left (kept for the move back) → removed | 14 days, or when its `moved` stub is ended; never one changed since it left | `node.retain_days` | built (hourly sweep, `cmd/handoff.rs`) |
| One run (a turn) wall clock | 60 min | `[budget] wallClockMs = 3600000` | key exists; cloud-init to write it |
| One tool call | 10 min | `[budget] toolTimeoutMs = 600000` | key exists; cloud-init to write it |
| Stalled run: no frame while running | 10 min | `session.stall_minutes` | built (checked every 10 s) |
| Consent | held until its deadline (entry 73) | — | built |

A removal never loses pushed work; a session with unpushed commits is not removed by age, only
flagged ("unpushed work, 14 days idle — push or end it").

### Cost

| Size | €/mo | Running slots | € per slot / mo | Provider tokens |
|---|---|---|---|---|
| Small | 9.99 | 2 | 5.00 | the user's own keys (decision 0007) |
| Medium | 14.99 | 3 | 5.00 | same |
| Large | 25.49 | 5 | 5.10 | same |

The instance is flat-priced; the variable cost is model tokens on the user's keys. Default guard:
`[budget] maxUsd = 10` per run, written by cloud-init into the instance's `config.toml`, editable
like any key. The node reports tokens and cost per session in its metrics (plan 07 "logs and
metrics" box).

## 3 · Keys

All keys, set by cloud-init on an instance and writable by hand with the same effect (harness
decision 0003). Unset means "derived from the machine".

```toml
[node]
sessions = "container"
max_sessions = 3          # running at once; memory per session follows
reserve_memory = "1.5g"   # kept for the host
idle_minutes = 15         # hibernate after
retain_days = 14          # remove a hibernated session after

[session]                 # defaults for every container session
memory = "2g"             # unset: (RAM − reserve) / max_sessions
cpus = 2
pids = 4096
disk = "10g"              # layer + workspace, measured
stall_minutes = 10
network = "open"          # "open" | "trusted" | "none" | ["trusted", "host", "*.host", ...]  (§5); a cloud machine is given "trusted"

[budget]                  # harness keys, per run
wallClockMs = 3600000
toolTimeoutMs = 600000
maxUsd = 10
```

A repo's `[resources]` overrides `[session]` for that repo, capped as in §2.

## 4 · What the node diagnoses, and what it does

Each diagnosis is one line the person reads in the session (drawn by every client), naming the
cause, the limit and the key that changes it. "Notify" is the existing "needs you" push (entry 73).

**How it is built.** The rules are `orrery-cli` `cmd::node_limits` (pure, unit-tested); the
container node feeds them every 10 s (`stats_loop`): the cgroup's `memory.events`/`pids.events`
read inside the container, the hub's run state and last frame, and every 5 min the layer's
`SizeRw` plus `du` of `/work` and `df` of the disk it is on. A diagnosis rides the existing
`orrery.session.setup` event as phase `diagnosis` (`{cause, level, text, key}`) — every client
already folds that event (`SetupView`), and draws it as one line under a `setup` row — is written
to the session's log (the web app's Activity) and, when the rule says notify, is pushed through
`/node/notify` by the next heartbeat. Not built from the table: a tool past `toolTimeoutMs` (the
harness ends it itself); `serve`'s own exit code (it runs under `docker exec`, so an OOM is read
off the cgroup counter instead of `OOMKilled`).

**Seen on a live container session** (`scripts/stack/walkthrough.py diagnosis`, results in
[`stack-walkthrough.md`](stack-walkthrough.md) "Diagnosis"), which also settled how the node reads
and pushes (entries 130–134):

- The counters' baseline is read when the container is ready, before the first turn; Docker's
  stats (`pids_stats`) are read first each tick, and at the PID limit the node says so from them
  and does **not** exec into the container (a failed exec leaves a stuck process holding a PID).
- A session container's PID 1 is Docker's init (`--init`): orphans are reaped, so a fork storm
  ends and the PIDs come back.
- A provider refusal is known by the `RUN_ERROR` code (`…:auth`), whatever the provider's words.
- A session failed by a diagnosis reads `failed` everywhere (listing, heartbeat, web row) and its
  container is stopped, whatever phase it was in.
- One push per session per 10 s, whichever path asks (a diagnosis, or the heartbeat's state
  change); after a consent prompt expires unanswered, the next prompts push nothing until the
  person is back: three expiries are the first ask's push, then the diagnosis's one.

| Signal | How the node sees it | What it does |
|---|---|---|
| **Out of memory** | the cgroup's `memory.events` `oom_kill` count rises, or the container exits with `OOMKilled` | A tool killed: its result says "killed: out of memory (limit 2 GiB) — raise `[resources] memory` or lower `node.max_sessions`"; the turn goes on. `serve` killed: restart the container once from its layer; a second time → session `failed`, notify |
| **PIDs exhausted** | `pids.events` `max` rises | Tool result names `session.pids`; turn goes on |
| **Disk: session over its share** | every 5 min: the layer's `SizeRw` + `du` of the workspace | Over 100 %: the current tool is stopped, the turn ends, notify with the biggest directories; over 90 %: a warning line |
| **Disk: instance low** | free space on `/var/lib/docker` | < 15 %: remove unused cache images, oldest first; < 10 %: no new session starts ("instance disk full"), hibernated sessions with nothing unpushed removed oldest first, notify; < 5 %: running sessions hibernated, notify |
| **Hung turn** | no frame for `session.stall_minutes` while running, or a tool past `toolTimeoutMs` | Cancel the tool, then the run; the session stays and says why; notify |
| **Run too long / too costly** | `wallClockMs` / `maxUsd` hit (harness budget) | The harness ends the run with its reason; notify |
| **Provider errors** | 401/403 from the provider | Stop the run at once: "provider key refused — fix it in Orrery Cloud"; notify. 429/5xx: the provider's retries first; three failed runs in a row → session `failed`, notify |
| **Repeated consent timeouts** | three prompts in one session expire unanswered | Hibernate the session, one notification ("waiting for you: 3 questions"), not one per prompt |
| **Crash loop** | `serve` exits non-zero twice within 5 min | Session `failed`, container kept stopped for inspection, notify |
| **Setup failed twice** | the self-heal run fails too | Session `failed` with both outputs; nothing is guessed a third time (decision 0006 §4) |

Nothing is diagnosed by a model; every rule is a counter or a timer. A diagnosis never deletes
work: removing is reserved for hibernated sessions with nothing unpushed.

## 5 · Isolation

**Today** (`security.md` §2.5): users are isolated by instance (decision 0005 §5); sessions by one
container each on their own bridge network, no Docker socket, not privileged, caches read-only,
published ports on 127.0.0.1, memory/CPU/PID limits, and step 1 below in the runner (2026-10-13):
uid 1000, every capability dropped (no toolchain needed one), `no-new-privileges`, default seccomp,
`/tmp` a tmpfs of half the memory, `nofile` 65536, sidecars at 512 MiB / 0.5 CPU / 256 PIDs; and
the rest of step 1 in cloud-init (2026-10-13): session bridges are `orr-…` interfaces, and
`/etc/orrery/docker-user.sh` drops from them `169.254.0.0/16` (the metadata service), another
session's bridge and every address of the host (`DOCKER-USER` and `INPUT`, ahead of ufw).
Outbound, `session.network` (step 3) decides; a machine Orrery Cloud provisions is given `trusted`.
**Gaps:** egress is not filtered by name on a cluster (`node.sessions = "k8s"`), disk quota dropped
on ext4.

| Step | What | When it is warranted |
|---|---|---|
| 1 · Harden the container — **done 2026-10-13** (runner + cloud-init) | `cap_drop: ALL` plus the few installs need (`CHOWN`, `DAC_OVERRIDE`, `FOWNER`, `SETUID`, `SETGID`, `KILL`), `no-new-privileges`, non-root user, sidecar limits, block `169.254.169.254` and the host's own addresses from session bridges (`DOCKER-USER` rule) | **Before the first paid instance.** Cheap, no workflow change; the metadata endpoint serves the instance's cloud-init `user_data` |
| 2 · Hard disk quota | `/var/lib/docker` on an XFS loop file with `pquota` (cloud-init), workspaces under it | When measuring (§4) proves too slow — a session fills the disk between two 5-min checks |
| 3 · Egress allow-list — **done 2026-12-24 for Docker**, not for a cluster | `session.network`, enforced by a gate container per session (below) | A session runs what a repository, an issue or a page says: that is where prompt injection leads to exfiltration |
| 4 · gVisor (`runsc`) | `node.runtime = "runsc"`; same image, same flow (decision 0006 §7) | When an instance runs code its owner did not choose: public-repo automation, or several people's sessions on one instance (teams). Costs speed on syscall-heavy builds |
| 5 · MicroVM (Firecracker, Kata) | One VM per session | Only if accounts ever share a host (a pool or a free tier), which decision 0005 rules out. Needs KVM, which Hetzner Cloud VMs do not offer (dedicated servers do) — unverified |

### Egress by name (`session.network`)

| Value | A container session reaches |
|---|---|
| `open` (default on a person's own computer) | Everything, less what the instance firewall drops |
| `trusted` (what a machine provisioned by Orrery Cloud is given) | Git hosts, package registries, toolchain downloads and the model providers' APIs (`TRUSTED` in `orrery-runner` `egress.rs`), and the hosts of the machine's configured providers (`baseUrl`) and MCP servers (`url`) |
| `["trusted", "internal.example.com", "*.example.org"]` | The same and these; without `"trusted"`, these alone |
| `none` | Refused by a node: the model would be out of reach. Name its host instead |

**How.** The session's own network is internal: no route out, no DNS. Its only peer is its **gate**, a
second container running the node's own `orrery` (read-only, uid 1000, no capability, 128 MiB): an
HTTP proxy the session is sent to by `HTTP_PROXY` and `HTTPS_PROXY`, and the way in to its `serve`. A
program that ignores the variables reaches nothing. The gate resolves names itself and connects to
public addresses only: loopback, private ranges, link-local and the metadata address are refused even
when listed.

**A refused host** is one line in the session's log (`network: <host> was refused …`) and in the
node's journal, and a `403` naming the fix to the program that asked. **To allow one**, set
`session.network` in the machine's `~/.orrery/config.toml` (on an instance,
`/var/lib/orrery/homes/<name>/.orrery/config.toml`), restart the node (**Restart** on the machine's
page), and start a new session.

**Limits**

- HTTP and HTTPS only. A git remote over SSH fails inside the session: use its `https://` address.
- Per machine, not per repository: a repository's own `.orrery/environment.toml` cannot widen it.
- A session keeps the list it started with. Sessions older than the upgrade that brought the gate keep
  their open network until they end.
- An allowed host that stores what it is sent (a git host, a package registry) can be sent the
  session's data. The TLS server name is not compared with the host asked for (domain fronting).
- A model server on a private address (a local Ollama or vLLM) is refused: such a machine needs `open`.
- An extension's own process is given a clean environment without the proxy variables: one that makes
  its own web requests fails behind the gate. Model calls do not: the harness makes them.
- Each filtered session costs one more container (128 MiB at most, a few in practice).
- Off an instance nothing blocks the computer's own bridge address: a service listening on every
  interface answers a filtered session there. On an instance the firewall drops it.
- On a cluster `trusted` and a list are **not enforced**: a NetworkPolicy has no host names. The node
  says so when it starts.

## 6 · What others publish

| Product | Isolation | Resources per session | Time | Idle | Network default | Concurrency |
|---|---|---|---|---|---|---|
| Claude Code (cloud) | VM per session | **4 vCPU, 16 GB RAM, 30 GB disk** | command 2 min default, 10 max; setup cached if ≤ ~5 min; hooks 600 s | VM pauses after a few minutes, later reclaimed | **Trusted** allow-list; None / Full / Custom | plan rate limits |
| Codex cloud | container per task (a VM per third parties, unverified) | not published | not published | container state cached up to 12 h | **agent internet off**; setup has it | not published |
| Copilot coding agent | ephemeral GitHub Actions runner | standard runner (private repo: 2 vCPU, 8 GB, 14 GB SSD); larger runners optional | setup job `timeout-minutes` ≤ 59; session cap not found | ephemeral | firewall limits internet; configurable | not found |
| Jules | Google Cloud VM per task (third party) | not published | not published | not published | not published | 3 / 15 / 60 at once; 15 / 100 / 300 tasks a day (free / Pro / Ultra) |
| Devin | VM per session | not published | per-message ACU cap | sleeps after ~0.1 ACU of inactivity (a third party says 30 min, 5–120 configurable: unverified) | not published | ACU-billed |

**Where we differ, and why.** Per-session memory is smaller (1.25–2.5 GiB against Claude's 16 GB)
because the user pays one flat box shared by their own sessions rather than per task; they trade
sessions for memory with one key. Idle hibernation (15 min) sits between Claude's "a few minutes"
and Devin's. Egress is restricted on the machines Orrery Cloud provisions, as Claude and Codex
restrict theirs, and open on a person's own computer (decision 0008 §2). Nobody publishes automatic diagnosis rules; ours are
counters and timers named in the session.

Sources:
[Claude Code cloud environments](https://code.claude.com/docs/en/cloud-environments),
[Claude Code in the cloud](https://code.claude.com/docs/en/claude-code-on-the-web),
[Codex cloud environment](https://learn.chatgpt.com/docs/environments/cloud-environment)
(was developers.openai.com/codex/cloud/environments),
[Codex limits question, OpenAI forum](https://community.openai.com/t/codex-cloud-the-job-was-killed-during-the-step-likely-due-to-resource-limits/1367254),
[Copilot agent environment](https://docs.github.com/en/copilot/how-tos/use-copilot-agents/coding-agent/customize-the-agent-environment),
[GitHub-hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners),
[Jules limits](https://jules.google/docs/usage-limits/),
[Devin billing](https://docs.devin.ai/billing),
[Devin session limits](https://knowledge.cognition.ai/articles/1715208244-for-people-confused-about-session-credit-limits).
