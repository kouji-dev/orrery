# Session limits on a cloud instance

What one cloud session may use, what the node notices by itself and what it does, and how sessions
are isolated today and later. The settled defaults are [decision 0009](decisions/0009-session-limits.md);
this page is the research behind them (plan [07](plans/07-cloud-instance.md)). Researched 2026-10-13.

Status: **defaults and rules settled; the code still runs the placeholders** (4 GiB, 2 CPUs, 1024
PIDs, 20 GiB — `orrery-runner` `Limits::default`, release-readiness entry 15). Every key below
marked *to build* is a target, not yet read by the node.

## 1 · What an instance has

The sizes `cloud/server` offers (`server/provider.rs` `SIZES`), with the prices it bills today:

| Size | Hetzner type | vCPU | RAM | Disk | Hetzner €/mo | Our fee €/mo | Total €/mo |
|---|---|---|---|---|---|---|---|
| Small | `cx22` | 2 | 4 GB | 40 GB | 4.35 | 4.00 | **8.35** |
| Medium | `cx32` | 4 | 8 GB | 80 GB | 8.09 | 6.00 | **14.09** |
| Large | `cx42` | 8 | 16 GB | 160 GB | 16.19 | 9.00 | **25.19** |

**Caveat on the provider side.** Third-party trackers report that Hetzner replaced the CX22–CX42
line with CX23/CX33/CX43 (same vCPU/RAM/disk) and raised prices in 2026; figures disagree by about
€2/month per tier and one reports "currently not available" on the cost-optimized lines in August
2026 ([bitdoze](https://www.bitdoze.com/hetzner-cloud-cost-optimized-plans),
[findstack](https://findstack.com/resources/hetzner-price-increase-2026)). Check the server type
ids and prices against Hetzner's API before the first paid instance (decision 0005 open question).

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
| Hibernated, no message → removed | 14 days; notified 2 days before | `node.retain_days` | to build |
| One run (a turn) wall clock | 60 min | `[budget] wallClockMs = 3600000` | key exists; cloud-init to write it |
| One tool call | 10 min | `[budget] toolTimeoutMs = 600000` | key exists; cloud-init to write it |
| Stalled run: no frame while running | 10 min | `session.stall_minutes` | to build |
| Consent | held until its deadline (entry 73) | — | built |

A removal never loses pushed work; a session with unpushed commits is not removed by age, only
flagged ("unpushed work, 14 days idle — push or end it").

### Cost

| Size | €/mo | Running slots | € per slot / mo | Provider tokens |
|---|---|---|---|---|
| Small | 8.35 | 2 | 4.18 | the user's own keys (decision 0007) |
| Medium | 14.09 | 3 | 4.70 | same |
| Large | 25.19 | 5 | 5.04 | same |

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
max_sessions = 3          # running at once; memory per session follows      (to build)
reserve_memory = "1.5g"   # kept for the host                                  (to build)
idle_minutes = 15         # hibernate after                                    (built)
retain_days = 14          # remove a hibernated session after                  (to build)

[session]                 # defaults for every container session              (to build)
memory = "2g"             # unset: (RAM − reserve) / max_sessions
cpus = 2
pids = 4096
disk = "10g"              # layer + workspace, measured
stall_minutes = 10
network = "open"          # "open" | "trusted" | "none" | ["host", ...]  (§5)

[budget]                  # harness keys, per run
wallClockMs = 3600000
toolTimeoutMs = 600000
maxUsd = 10
```

A repo's `[resources]` overrides `[session]` for that repo, capped as in §2.

## 4 · What the node diagnoses, and what it does

Each diagnosis is one line the person reads in the session (drawn by every client), naming the
cause, the limit and the key that changes it. "Notify" is the existing "needs you" push (entry 73).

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
published ports on 127.0.0.1, memory/CPU/PID limits. **Gaps:** root inside, default capabilities, no
`no-new-privileges`, sidecars unlimited, egress open including the provider's metadata address, disk
quota dropped on ext4.

| Step | What | When it is warranted |
|---|---|---|
| 1 · Harden the container | `cap_drop: ALL` plus the few installs need (`CHOWN`, `DAC_OVERRIDE`, `FOWNER`, `SETUID`, `SETGID`, `KILL`), `no-new-privileges`, non-root user, sidecar limits, block `169.254.169.254` and the host's own addresses from session bridges (`DOCKER-USER` rule) | **Before the first paid instance.** Cheap, no workflow change; the metadata endpoint serves the instance's cloud-init `user_data` |
| 2 · Hard disk quota | `/var/lib/docker` on an XFS loop file with `pquota` (cloud-init), workspaces under it | When measuring (§4) proves too slow — a session fills the disk between two 5-min checks |
| 3 · Egress allow-list | `session.network`: `open` (default, decision 0008 §2), `trusted` (registries, git hosts, the provider), `none`, or a list; enforced by a per-session proxy | When a person asks, when teams arrive, or for sessions started by people other than the owner (an issue or PR from outside) — that is where prompt injection leads to exfiltration |
| 4 · gVisor (`runsc`) | `node.runtime = "runsc"`; same image, same flow (decision 0006 §7) | When an instance runs code its owner did not choose: public-repo automation, or several people's sessions on one instance (teams). Costs speed on syscall-heavy builds |
| 5 · MicroVM (Firecracker, Kata) | One VM per session | Only if accounts ever share a host (a pool or a free tier), which decision 0005 rules out. Needs KVM, which Hetzner Cloud VMs do not offer (dedicated servers do) — unverified |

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
and Devin's. Egress stays open by default where Claude and Codex restrict it — decision 0008 §2;
step 3 above is the way to restrict it. Nobody publishes automatic diagnosis rules; ours are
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
