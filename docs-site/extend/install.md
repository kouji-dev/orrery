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
orrery ext browse                # every extension, installed or not: ● installed, ○ available, ↑ update
orrery ext show buildgraph       # its folder, the copy it shadows, its tools, commands and state
orrery ext test ./my-extension   # run its tests against the mock broker
```

Extensions load from `~/.orrery/extensions` (`FROM` `user`) and the project's `.orrery/extensions` (`workspace`). Both are listed; for one id the workspace copy is used, and the user copy it hides is listed as `shadowed` right under it. `ext list` reads what each offers from the cache filled at install, so listing starts nothing; `ext test` actually starts one.

## In a session

`/extensions` opens one list of every extension, installed or not, the same rows `orrery ext browse` prints. Each row has a mark, `●` installed, `○` not installed, `↑` an update (the new version on the right), and a line under its name: installed shows its version, kinds and loaded or unloaded (an unloaded one is dimmed); not installed shows its kinds, author and description; a built-in says "comes with Orrery". Above the rows, the required roles (session store, provider, client) and what fills each, `✗` when none does.

| Key | Does |
|---|---|
| ↑ ↓ | Move |
| Tab | All · Installed · Updates |
| `/` | Search names, descriptions, authors, tags and kinds as you type |
| Enter | The row's details: version, kinds, source, repository; for an installed one, where it is from and its process |
| `r` | Fetch the list again |
| `p` | The processes, and back |
| Esc | Back from the details, then out of the search, then close |

The installed rows draw at once; the rest land when the list arrives, and a cached copy shows meanwhile. When the rows do not fit, the list shows the ones around the cursor, with `N more above` and `N more below`; the heading, the roles, the totals and the keys stay on screen.

**Limits**
- Read-only for now: installing, updating, removing and loading from the list come later; use `orrery install <id>` and `orrery remove <id>`.
- Offline it shows the cached list and its age; with nothing cached only the installed rows, and `orrery install <source>` (a git URL, a folder or `npm:<package>`) still works.
- The roles line counts what is installed and loaded by its kinds; a provider named with `--provider` that is not an extension reads as missing.
- The list is cached under `~/.orrery/registry/index-cache/` even when `--state-dir` points elsewhere.

## Skills and MCP in a session

`/mcp` and `/skills` add and remove MCP servers and skills from the TUI. A change applies from the next turn.

## When an organisation pins versions

Under a managed `[registry] unpinned = "refuse"`, every unpinned source is refused, and the ledger says why. See [Grants and the supply chain](../work-safely/supply-chain.md).

## Limits

- **Orrery's list is not signed and not reviewed.** It is trusted because only maintainers push to `kouji-dev/orrery-releases` `main`, and it is read over HTTPS. A listed extension is as trusted as its source: read the grants before you say yes.
- **A bare name from the list is unpinned.** It installs the entry's source; nothing checks a hash. A git source on a branch or tag can change under the same name.
- **Delisting does not uninstall.** An extension removed from the list keeps working where it is installed.
- **The first fetch needs the network.** With no cached copy, a bare name fails offline and names the URL; install by source instead.
- **A git source ignores `@version`.** The entry's `#ref` decides.
