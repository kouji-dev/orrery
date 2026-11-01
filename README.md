# Orrery

The Orrery Harness, Orrery Cloud, the site and the mockups: one cargo workspace and one pnpm workspace.
The desktop app (ADE) is its own repository, [`kouji-dev/orrery-ade`](https://github.com/kouji-dev/orrery-ade)
([platform decision 0027](docs/decisions/0027-repositories-and-builds.md)).

| Root | What it is |
|---|---|
| `harness/` | The Orrery Harness runtime — the `orrery` CLI and its crates. Plans live in [`harness/docs/plans`](harness/docs/plans). |
| `cloud/`, `deploy/` | Orrery Cloud: the control plane, the web app, images. |
| `ui/` | The shared design system (`@getorrery/styles`, `@getorrery/ui`); the ADE carries a copy. |
| `landing/`, `docs-site/` | The site and the docs app (getorrery.dev). |
| `design/` | The mockups, one design with the Design canvas. |
| `docs/` | The platform's vision, decisions and plans. |

## Cargo

The repo root is a virtual cargo workspace (`resolver = "2"`). Run cargo **from the root**, into the shared
target folder (`CLAUDE.md`), and name crates with `-p`:

```bash
cargo check -p orrery-cli
cargo test -p orrery-cli
cargo clippy --workspace -- -D warnings
```

Shared version pins live in the root `[workspace.dependencies]`; members take them with `{ workspace = true }`.

## Node / pnpm

```bash
pnpm install                      # from the root
pnpm design                       # serve design/ on :4400
pnpm release:harness patch        # bump orrery-cli + orrery-relay, tag harness-vX.Y.Z, push
```
