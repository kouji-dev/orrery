# 0006 · A session runs in a container from one universal image

**Status.** accepted, settled with the user on 2026-10-12
**Date.** 2026-10-12
**Amends.** nothing; extends [0005](0005-instances-and-pricing.md).

## Context

A repo may be Node, Java, Rust, a monorepo of all three. Building an image per language does not
scale, and asking the agent to work out the environment on every run is slow and unrepeatable.
Codex cloud ships one universal image with versions picked per repo; Claude Code on the web lets the
agent install what is missing; Codespaces falls back to a universal image. The answer is the union.

## Decision

1. **One container per session, on the instance.** Sub-agents of that session run inside it. Sessions
   never talk to each other: no shared filesystem, no network between containers.
2. **One universal image, built by us:** Ubuntu LTS with `mise` and the mainstream toolchains
   preinstalled (Node, Python, Java, Go, Rust, .NET, Ruby, PHP, their package managers, git, build
   tools, headless browsers). Pre-pulled on every instance. `mise` switches versions per directory,
   which is what makes a monorepo work with no second image.
3. **Deterministic detection, no AI:** lockfiles, `.tool-versions`, `.nvmrc`, `pom.xml`,
   `Cargo.toml`, `devcontainer.json`, `mise.toml`… give an environment manifest: toolchains and
   versions, install commands, test command. A monorepo yields the union.
4. **Setup, in order of trust:** the repo's own `.orrery/environment.toml` (or devcontainer) if
   present; else the detected manifest; else, on a first run only, **the agent installs what is missing
   and proposes an `environment.toml`** the user may commit. Nothing is guessed twice.
5. **Cached per repo:** after setup, the container's writable layer is kept, keyed by the repo and its
   lockfile hashes. The next session starts from it in seconds. Package caches are shared on the
   instance.
6. **Resources per container** are set by Docker: memory (hard), CPU, PIDs, a disk quota. Defaults and
   caps come from the limits research.
7. **Plain Docker is enough at first.** Users are already isolated by instance (0005 §5). A stronger
   runtime (gVisor, microVMs) can be plugged in later without changing the image or the flow.
8. **Services the repo needs** (Postgres, Redis…) are declared in `environment.toml` or detected from
   compose, and run as sidecar containers next to the session's. No Docker inside the container.

## Consequences

- `orrery node` gains a session runner that starts a container per session from the image and
  mounts the workspace.
- A new repo file, `.orrery/environment.toml`, documented like any config key (harness decision 0003).
- Rules out: an image per language, the agent configuring the environment on every run.

## Open questions

- Limits per session (CPU, memory, disk, time, cost), what is diagnosed automatically, and the
  isolation level: the research set for the coming weeks.
- Repos that need Docker itself.
