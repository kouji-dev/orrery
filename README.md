# Orrery

The Orrery Harness, Orrery Cloud, the site and the mockups: one cargo workspace and one pnpm workspace.
Orrery Desktop is `harness/clients/desktop`; `orrery`, the harness, is `harness/core/crates/orrery-cli`.

| Root | What it is |
|---|---|
| `harness/` | The Orrery Harness runtime — the `orrery` CLI and its crates. Plans live in [`harness/docs/plans`](harness/docs/plans). |
| `cloud/`, `deploy/` | Orrery Cloud: the control plane, the web app, images. |
| `ui/` | The shared design system (`@getorrery/styles`, `@getorrery/ui`). |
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

## Inspiration

Orrery is heavily inspired by [Pi](https://pi.dev) and [Claude Code](https://code.claude.com). It is a separate project, not
affiliated with either.
