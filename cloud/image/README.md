# orrery-universal

The one container image every cloud session runs in ([platform decision 0006](../../docs/decisions/0006-sessions-in-containers.md)).

- **What's in it:** Ubuntu 24.04, `mise`, and the toolchains in [`mise.toml`](mise.toml): Node 22/20, Python 3.13–3.11, Java 21/17, Go, Rust stable, .NET 8, Ruby, PHP (+ Composer), Bun, Deno, Maven, Gradle; pnpm/yarn (on Node 22), uv/poetry/pipx, cargo-nextest/just; Playwright's Chromium; git, build tools, ripgrep, jq, Postgres/Redis clients.
- **How a repo picks versions:** `mise` reads `.tool-versions`, `.nvmrc`, `.python-version`, `mise.toml` per directory. A monorepo's `apps/web` sees Node 22 while `services/api` sees Java 21, in the same container.
- **What the session runner adds at start:** the workspace at `/work`, read-only package caches under `/caches/*` bind-mounted from the instance, the repo's environment manifest (`.orrery/environment.toml`, or detected), and the cached writable layer for this repo's lockfiles.
- **What is not here:** Docker itself (no socket in the container), GUI browsers, databases as services (those run as sidecar containers declared in `environment.toml`).

## Build

```bash
docker build --check cloud/image                                   # lint the Dockerfile
docker build -t ghcr.io/kouji-dev/orrery-universal:2026.10 cloud/image
docker run --rm -v "$PWD:/work" ghcr.io/kouji-dev/orrery-universal:2026.10 mise ls --installed
```

The image is 10.6 GB on disk (2.62 GB compressed). CI builds and pushes it (`.github/workflows/universal-image.yml`); every instance pre-pulls it on first boot, so a session never waits on a pull.

## Versioning

Tags are `YYYY.MM` plus `latest`. A session records the tag it started with in its event line
(`container started · orrery-universal:2026.10`). Bumping a toolchain is a change to `mise.toml` and a new tag; running sessions keep their container.

## Measured (2026-10-13, Docker Desktop 29, containerd image store)

- **Build:** ~25 min cold: apt 1.7 min, prebuilt toolchains 1.5 min, Ruby + PHP compiled 5.3 min,
  `cargo install` 5 min, Playwright 1 min, exporting the image 10 min. A change to `mise.toml`
  rebuilds from the toolchains layer.
- **`mise ls`:** bun 1.4.3, deno 2.9.7, dotnet 8.0.425, go 1.23.12, gradle 8.14.6, java
  temurin-21.0.12 and temurin-17.0.20, maven 3.9.16, node 22.23.3 and 20.20.2, php 8.3.35, python
  3.13.16, 3.12.15 and 3.11.17, ruby 3.3.12, rust stable (1.99.0).
- **Smoke:** each of those runs and prints its version, as do pnpm 10.34.7, yarn 1.22.22, uv,
  poetry, pipx, composer, cargo-nextest, just; Playwright's Chromium 141 launches headless and
  renders a page; `.nvmrc` = 20 and `.python-version` = 3.11 switch versions in that directory;
  `sh -lc` (how the runner runs installs) keeps the shims on `PATH`.
- **Contract:** uid 1000 `orrery` (passwordless sudo), `/work` and `/caches/{pnpm,cargo-registry,m2,pip}`
  owned by it, pnpm's store at `/caches/pnpm`, `PIP_CACHE_DIR` and Maven's repo under `/caches`;
  git, git-lfs, curl, ssh, ripgrep, fd, jq, psql, redis-cli, sqlite3 present; no `docker` CLI.
- **In a session:** `scripts/stack` with `[node] image = "ghcr.io/kouji-dev/orrery-universal:dev"`,
  `walkthrough.py container`: 15/15 (start, first turn, attach through the relay, live changes,
  hibernate, resume, stop). A `docker commit` of a session (the runner's cache layer) takes ~2–3 min
  on the containerd store; the runner skips it when setup ran nothing.
