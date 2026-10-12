# orrery-universal

The one container image every cloud session runs in ([platform decision 0006](../../docs/decisions/0006-sessions-in-containers.md)).

- **What's in it:** Ubuntu 24.04, `mise`, and the toolchains in [`mise.toml`](mise.toml): Node 22/20, Python 3.13–3.11, Java 21/17, Go, Rust stable, .NET 8, Ruby, PHP, Bun, Deno, Maven, Gradle; pnpm/yarn/uv/poetry; Playwright's Chromium; git, build tools, ripgrep, jq, Postgres/Redis clients.
- **How a repo picks versions:** `mise` reads `.tool-versions`, `.nvmrc`, `.python-version`, `mise.toml` per directory. A monorepo's `apps/web` sees Node 22 while `services/api` sees Java 21, in the same container.
- **What the session runner adds at start:** the workspace at `/work`, read-only package caches under `/caches/*` bind-mounted from the instance, the repo's environment manifest (`.orrery/environment.toml`, or detected), and the cached writable layer for this repo's lockfiles.
- **What is not here:** Docker itself (no socket in the container), GUI browsers, databases as services (those run as sidecar containers declared in `environment.toml`).

## Build

```bash
docker build --check cloud/image                                   # lint the Dockerfile
docker build -t ghcr.io/kouji-dev/orrery-universal:2026.10 cloud/image
docker run --rm -v "$PWD:/work" ghcr.io/kouji-dev/orrery-universal:2026.10 mise ls --installed
```

The image is 10–15 GB. CI builds and pushes it (`.github/workflows/universal-image.yml`); every instance pre-pulls it on first boot, so a session never waits on a pull.

## Versioning

Tags are `YYYY.MM` plus `latest`. A session records the tag it started with in its event line
(`container started · orrery-universal:2026.10`). Bumping a toolchain is a change to `mise.toml` and a new tag; running sessions keep their container.
