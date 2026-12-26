# orrery-runner

The session runner of platform plan [07](../../../../docs/plans/07-cloud-instance.md): one Docker
container per session from the universal image ([decision 0006](../../../../docs/decisions/0006-sessions-in-containers.md)),
environment detection, `.orrery/environment.toml`, the per-repo cache layer, sidecar services, live
file changes, and the commit/push decision ([decision 0008](../../../../docs/decisions/0008-sign-in-network-relay.md) §4).

A library plus `orrery-runner`, a dev binary for manual runs. `orrery node` uses it when
`[node] sessions = "container"` (harness decision 0046); the wiring is below.

## API

| Module | Entry points |
|---|---|
| `detect` | `detect(root) -> EnvironmentManifest` — pure, no network, no AI |
| `manifest` | `EnvironmentManifest {image, test, registries, toolchains, installs, services, resources}`; `load(root)`, `resolve(root) -> Resolved {manifest, source}`, `propose(&manifest) -> String`, `to_toml` / `from_toml`, `over` (merge) |
| `runner` | `Runner::connect(RunnerConfig)`; `start(session, workspace, &manifest, &Limits) -> Container`; `setup(&c, &manifest, on_line) -> SetupReport`; `exec(&c, cmd, dir, on_line) -> exit code`; `hibernate`, `resume`, `destroy`, `state`, `find(session)`; `cache_for`, `commit_cache`; `remove_labelled` |
| `watch` | `watch(root, DEBOUNCE, sink) -> Watch`; `Watch::changeset()`; `Batch::to_custom_event()`; `diff_file(root, rel)` |
| `limits` | `Limits::from_config(&NodeSettings, &SessionSettings, machine_ram: Option<u64>) -> Result<Limits, String>`; `Limits::ceiling(&node, machine_ram)`; `limits.for_repo(&resources, &node, machine_ram)`; `Runner::machine_memory()` (`docker info` `MemTotal`) |
| `git_policy` | `GitPolicy::from_config(&toml) / from_lists(allow, ask, deny)`; `check(GitAction, target) -> Decision {Allow, Ask, Deny}{message}` |
| `cache` | `repo_key`, `repo_hash`, `lock_hash`, `image_ref` — the cache tag `orrery-cache:<repo>-<lock>` |

## `.orrery/environment.toml` (configuration)

The repo's own description of its environment. Written by hand or committed from what
`propose()` produced on a first run; both routes give the same manifest (harness decision 0003),
and a test checks that the proposed file alone reproduces the detected manifest.

| Key | Type | Meaning |
|---|---|---|
| `detect` | bool, default `true` | `false`: this file is the whole truth; nothing detected is merged in |
| `image` | string | Start from this image instead of `orrery-universal` |
| `test` | string | The test command, run from the root |
| `registries` | [string] | Hosts the installs reach (informative: the egress policy is the machine's, `session.network`) |
| `[[toolchain]]` `tool`, `version`, `dir` | strings; `dir` default `.` | A `mise` tool and version for a directory |
| `[[install]]` `dir`, `cmd` | strings; `dir` default `.` | One install per package root, `sh -lc` in `/work/<dir>` |
| `[[service]]` `name`, `image`, `env` | strings, table | A sidecar in the session's network namespace: reachable on `127.0.0.1` |
| `[resources]` `memory`, `cpus`, `pids`, `disk` | `"4g"`, `2.5`, `1024`, `"20g"` | Limit overrides, capped by the instance's maximum |

**Precedence.** The file over detection, **entry by entry**: a toolchain by `(tool, dir)`, an
install by `dir`, a service by `name`; scalars when set. A broken file is an error naming the fix;
it is never silently replaced by detection. `devcontainer.json` counts as the repo's word: its
`postCreateCommand` replaces the detected root install, its `features` pin versions.

**Detection** reads: `package.json` + `pnpm-lock.yaml` / `package-lock.json` / `yarn.lock` /
`bun.lock`, `.nvmrc`, `.node-version`, `engines.node`, `packageManager`; `pyproject.toml`
(`requires-python`), `uv.lock`, `poetry.lock`, `Pipfile`, `requirements.txt`, `.python-version`;
`Cargo.toml` (`[workspace]`), `rust-toolchain(.toml)`; `go.mod`; `pom.xml` (`maven.compiler.release`,
`release`, `java.version`), `mvnw`; `build.gradle(.kts)` / `settings.gradle(.kts)`
(`JavaLanguageVersion.of`, `jvmToolchain`, `VERSION_x`), `gradlew`; `Gemfile`, `.ruby-version`;
`*.sln`, `*.csproj`, `*.fsproj`, `global.json`; `.tool-versions`, `mise.toml`; `compose.yaml` /
`docker-compose.yml` (services with an `image`); `.devcontainer/devcontainer.json`. A monorepo
gives the union; a version left at the image default is dropped where a parent directory pins the
tool, because `mise` already applies the parent's pin there.

## Permissions: commit and push

The harness's ordinary permission lists, naming the git tools (decision 0008 §4):

```toml
[permissions]
allow = ["tool(git.commit)"]
ask   = ["tool(git.push)"]     # deny, then ask, then allow; first match wins
```

Only rules that name `git.` count: the built-in floor `tool(*)` does not quietly allow a push. An
action no rule names is **asked**. `check()` returns the decision and the text (the consent
question, or the refusal with its fix); the prompt itself is the harness's consent flow.

## Live changes: `orrery.session.changes`

One AG-UI `CUSTOM` event per debounced flush (250 ms per path):

```json
{ "type": "CUSTOM", "name": "orrery.session.changes",
  "value": {
    "changed": [ { "path": "src/a.rs", "kind": "modified", "add": 2, "del": 1 } ],
    "files":   [ { "path": "src/a.rs", "kind": "modified", "add": 2, "del": 1 },
                 { "path": "new.rs",   "kind": "added",    "add": 12, "del": 0 } ],
    "totals":  { "files": 2, "add": 14, "del": 1 } } }
```

`kind` is `added` (untracked) · `modified` · `deleted` · `clean` (matches the index again: drop it);
`binary: true` when either side has a NUL byte (no line counts). `files` is the whole change set, so
a client that joins late is current after one event. Counts are against the **git index**, with
gitoxide's blob diff; `.gitignore`d files and `.git/` are silent. Proposed (not made): a
`orrery_agui::map::SESSION_CHANGES` constant beside `TASK`, and typed `FileChanged` in
`orrery-proto` once a second producer exists.

## Docker specifics

- Per session: network `orrery-<session>` (bridge, outbound allowed, no other session on it),
  container `orrery-<session>`, sidecars `orrery-<session>-<service>` with
  `--network container:<id>`. Labels: `orrery.session`, `orrery.role` (`session` / `sidecar` /
  `network`), `orrery.service`, `orrery.base`, `orrery.cache`, `orrery.from-cache`,
  `orrery.disk-quota`, `orrery.network` (on the network: `session.network` as written).
- Mounts: workspace → `/work` (rw); `<cache_root>/{pnpm,cargo-registry,m2,pip}` →
  `/caches/*` (ro unless `RunnerConfig::writable_caches`). No Docker socket, ever: a
  `RunnerConfig::mounts` entry naming `docker.sock` / `docker_engine` is refused at start.
- **Hardening** (`session_host`, `sidecar_host` in `src/runner.rs`; platform `docs/security.md`
  §2.5). Hard-coded, not keys: none is something a session legitimately needs to turn off.
  - User `1000:1000` whatever the image says (the universal image's `orrery`).
  - `CapDrop ALL`, nothing added. Probed on `orrery-universal:dev` as uid 1000 with no
    capability: node/pnpm/npm (esbuild's native binary), python venv + pip, uv, cargo (+ a
    crate), go, java, dotnet, ruby, php, bun, deno, git clone, `mise install node@18`,
    Playwright's Chromium headless, killing its own processes — all pass. For a uid-1000
    process capabilities do nothing anyway, so there is no `session.caps` key.
  - `no-new-privileges`: `sudo` (passwordless in the image) and any setuid binary stop
    working. That is the one thing lost: system packages belong in the image, not a session.
  - Docker's default seccomp profile (never `unconfined`), `Privileged false`,
    `OomKillDisable false`, `Init true` (orphans reaped), `ulimit nofile 65536:65536`.
  - `/tmp` is a tmpfs `rw,exec,nosuid,nodev,mode=1777`, size half the memory limit
    (`tmp_size`, floor 64 MiB): its pages are charged to the container's memory, so a full
    `/tmp` fails with `ENOSPC` before it starves the session into the OOM killer. Exec stays
    on (builds and test runners execute from it). It is empty after a hibernate and not in
    the cache layer: setup's work belongs in `$HOME`, `/work` or the caches.
  - The root filesystem stays writable: `mise` installs toolchains into it.
  - Hostname = the session id (a DNS label); no extra hosts; DNS as the bridge gives.
  - Sidecars (decision 0009 §2): 512 MiB with no swap, 0.5 CPU, 256 PIDs, `no-new-privileges`,
    `nofile` 65536; Docker's default capabilities less `NET_RAW`, `MKNOD`, `SYS_CHROOT`,
    `AUDIT_WRITE`, `SETFCAP` (a database image starts as root and drops to its own user).
  - The bridge's host interface is `orr-<11 hex>` (`bridge_name`, Docker's
    `com.docker.network.bridge.name`): the instance firewall cloud-init writes
    (`/etc/orrery/docker-user.sh`, `docs/security.md` §2.5) matches `-i orr+` to drop the
    metadata address, the host and other sessions' bridges. The rule itself is not here.
- Limits: `Memory` = `MemorySwap` (hard, no swap), `NanoCpus`, `PidsLimit`, and `StorageOpt
  size` for the writable layer. Where the storage driver refuses a size (overlay2 on ext4 — most
  VPSes), the container is created without it and `Container::disk_quota` is `false`; on this
  machine (Docker Desktop 29) the daemon accepted it. The fix on an instance is an xfs `/var/lib/docker` mounted with
  `pquota`, which the provisioner's cloud-init can set up.
- Limits come from `[node]` and `[session]` (platform decision 0009, `docs/limits.md` §2–§3):
  `Limits::from_config` takes the size row the machine's memory falls in (under 6 GiB Small, under
  12 GiB Medium, else Large; unknown = Medium), and unset `session.memory` is
  `(RAM − node.reserve_memory) / node.max_sessions` rounded down to 0.25 GiB. A repo's
  `[resources]` may then ask up to `RAM − reserve` memory, the machine's CPUs and 32768 PIDs;
  disk is not capped (see Disk). `Limits::default()` is the Medium row (2 GiB, 2 CPUs, 4096 PIDs,
  10 GiB). Keys that leave a session under 256 MiB, or a `session.memory` above `RAM − reserve`,
  are refused with the key to change.
- **Disk** (`session.disk`, layer + workspace): applied as `StorageOpt size` where the driver
  accepts it, otherwise measured, not enforced (above). The measuring loop is the node's
  (decision 0009 §5).
- **Network** (`session.network`): `open` (default) is the plain bridge. `trusted` and a host list
  make it `internal` (no route out) and add the session's **egress gate** (`egress`), a container on
  that network and on `orrery-egress`, which has a way out: an HTTP proxy that lets the listed hosts
  through, and the published ports, passed on to the session (Docker publishes none from an internal
  network). It is a sidecar named `orrery-egress`, so hibernate, resume, destroy and find take it
  along. `RunnerConfig::gate` names the program that is it (the node's own `orrery node run`); without
  one, or with a service of that name, the start is refused. `Runner::refused` reads the hosts it
  turned away. `none` is refused by a runner that publishes ports (a node): a model must be reached.
  The Kubernetes runner does not filter by name. What it covers and what it does not:
  `docs/limits.md` §5.
- Cache layer: after a successful `setup`, `docker commit` to `orrery-cache:<repo>-<lock>`; the next
  `start` with the same repo, lockfiles, toolchains, installs and base image starts from it and
  `setup` runs nothing. A setup that ran no step commits nothing. The commit has its own deadline
  (`COMMIT_TIMEOUT`, 15 min): on the containerd image store a commit walks the whole image (~2–3 min
  for `orrery-universal`), longer than bollard's 120 s default. A failed commit is a stderr line on
  the setup stream and costs the cache, not the session.

## Wiring into `orrery node` (done: harness decision 0046, `orrery-cli` `cmd::node_sessions`)

1. `orrery-cli` node: on `session.start` with `where = "cloud"` (or a node config key
   `[node] sessions = "container"`), `manifest::resolve(workspace)` → `Limits::from_config(...)?.for_repo(...)` (phase 2 of decision 0009; `node_sessions` still calls `Limits::default().with(...)`)
   → `Runner::start` → `Runner::setup`, streaming `OutputLine`s as the session's event log lines
   (`container started · <image>`, then the install output) and the `SetupReport` as one
   `orrery.session.setup` CUSTOM event.
2. The harness inside the container: `orrery serve` runs **in** the container (`exec` the
   binary, mounted read-only from the host at `/opt/orrery`), listening on a pipe in `/work/.orrery/`
   or a loopback port; the node attaches to it like any local session, so relay, consent and
   late-join need nothing new.
3. Live changes: `watch::watch(workspace, DEBOUNCE, …)` per session in the node; each `Batch`
   becomes `AguiEvent::Custom { name: "orrery.session.changes", value }` on the session's stream.
4. Git tools (`orrery-ext-git` when commit/push land): call `GitPolicy::from_config(merged
   config).check(action, target)`; `Ask` goes through the existing consent request with the
   returned message.
5. Node lifecycle: idle → `hibernate`; reattach → `find` + `resume`; session deleted → `destroy`;
   node start → `find` per known session to rebuild handles.
6. First run without a file: if setup fails, the agent's self-heal turn runs; afterwards
   `propose(&manifest)` is offered as a change to `.orrery/environment.toml`.

## Tests

```bash
cargo test -p orrery-runner                                  # detection, manifest, watch, policy
ORRERY_RUNNER_DOCKER=1 cargo test -p orrery-runner docker    # real Docker; builds tests/docker stand-in
```

The Docker test uses `ghcr.io/kouji-dev/orrery-universal:latest` when present, else builds the
alpine stand-in in `tests/docker/`. It labels everything `orrery.runner.test=<run>` and removes it
all at the end, pass or fail. Both Docker tests (`docker_session_lifecycle`,
`docker_setup_with_nothing_to_run_commits_nothing`) pass against the real image (2026-10-13, a
local build tagged `:latest`, 101 s).

## Open issues

- **Read-only caches vs installs.** With `/caches/*` read-only, an install that must add to the
  pnpm store or the cargo registry fails. Today: `writable_caches = true` for setup, or a warm-cache
  job on the instance. To settle with the limits research.
- **`node_modules` and other in-workspace outputs are not in the cache layer**: `/work` is a bind
  mount, and `docker commit` excludes mounts. The layer caches toolchains and anything installed
  outside `/work`; in-tree installs rerun (fast from the shared caches).
- `[[toolchain]]` entries are installed during setup (`mise install tool@version`, when the image
  has `mise`) but activated only through the repo's own version files; a pin that exists only in
  `environment.toml` is not yet written where `mise` reads it.
- Sidecars have no limits of their own yet.
