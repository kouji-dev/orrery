---
title: Install and manage
section: Extend
order: 2
---

# Install and manage extensions

## Install

```bash
orrery install <source>
```

One argument, in seven forms:

| Form | Installs from | Pinned |
|---|---|---|
| `buildgraph` · `buildgraph@1.2.0` | Orrery's extension list, which names one of the sources below; or your organisation's signed index. | Only from a signed index |
| `github:owner/repo` · `…#tag` · `…#sha` | A git host. Only a `sha` is reproducible. | No |
| `https://host/repo.git` | Any git URL. | No |
| `crate:orrery-ext-x` (also `crates-io:`) | crates.io. | No |
| `npm:@scope/orrery-ext-x` | npm. | No |
| `./path` · `../path` · `file:path` · `/abs/path` | A local folder. | No |
| `./path --link` | A symlink to a local folder, for development. | No |

A bare name resolves against the first index it finds: `--index <path>`, then `[registry] index` in the managed layer, then in your user layer, then Orrery's extension list:

```text
https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json
```

- **A list** (any index ending in `.json`, Orrery's included) names a source for each extension. `orrery install buildgraph` prints `buildgraph is listed as npm:orrery-ext-buildgraph@1.2.0` and installs that, exactly as if you had typed it: unpinned, grants asked. The [gallery](/extensions/) shows the same list, grouped by the categories authors name in `keywords` (`tools`, `mcp`, ...). How to get listed: [Publish an extension](publish.md).
- **A signed index** (`index.toml`, with `[registry] key`) pins a version and a `sha256` and lists what the extension asks for. It is what an organisation uses to say "these versions and nothing else"; see [Grants and the supply chain](../work-safely/supply-chain.md#for-an-organisation).

A URL is fetched by `orrery install` itself over HTTPS, cached by ETag under `<state-dir>/registry/index-cache/`, and the fetch is recorded in the audit stream. Offline, the cached copy is used, with a warning. A managed `[registry] public = false` turns Orrery's list off.

### Flags

| Flag | Meaning |
|---|---|
| `--to user\|workspace` | Which layer. `user` (`~/.orrery/extensions/`) by default. |
| `--user` | Same as `--to user`. |
| `--link` | Symlink a local folder instead of copying it. |
| `--yes` | Grant everything the extension asks for, without asking. |
| `--force` | Replace an existing install. |
| `--index <path>` | An index file to resolve bare names against: an `extensions.json` list or a signed `index.toml`. |

### Grants

Installing shows what the extension asks for, as a list of capabilities:

```text
 buildgraph 1.2.0 requests:
   read     $WORKSPACE/**
   spawn    java
```

A request you do not grant is denied, and the extension installs anyway with less: the tools that need it are disabled, and the ledger records `degraded`. Without a terminal, requests are denied by default; pass `--yes` to grant them.

On an upgrade, a capability the old version did not ask for is marked new and defaults to deny.

## Remove

```bash
orrery remove buildgraph
orrery remove buildgraph --from workspace
```

When it is installed at both layers, `remove` asks which instead of guessing.

## Inspect

```bash
orrery ext list                  # every extension: where it comes from (FROM), its process, state and memory
orrery ext show buildgraph       # its folder, the copy it shadows, its tools, commands and state
orrery ext test ./my-extension   # run its tests against the mock broker
```

Extensions load from `~/.orrery/extensions` (`FROM` `user`) and the project's `.orrery/extensions` (`workspace`). Both are listed; for one id the workspace copy is used, and the user copy it hides is listed as `shadowed` right under it. `ext list` reads what each offers from the cache filled at install, so listing starts nothing; `ext test` actually starts one.

## In a session

`/mcp` and `/skills` add and remove MCP servers and skills from the TUI. A change applies from the next turn.

## When an organisation pins versions

Under a managed `[registry] unpinned = "refuse"`, every unpinned source is refused, and the ledger says why. See [Grants and the supply chain](../work-safely/supply-chain.md).

## Limits

- **Orrery's list is not signed and not reviewed.** It is trusted because only maintainers push to `kouji-dev/orrery-releases` `main`, and it is read over HTTPS. A listed extension is as trusted as its source: read the grants before you say yes.
- **A bare name from the list is unpinned.** It installs the entry's source; nothing checks a hash. A git source on a branch or tag can change under the same name.
- **Delisting does not uninstall.** An extension removed from the list keeps working where it is installed.
- **The first fetch needs the network.** With no cached copy, a bare name fails offline and names the URL; install by source instead.
- **A git source ignores `@version`.** The entry's `#ref` decides.
