---
title: Grants and the supply chain
section: Work safely
order: 2
---

# Grants and the supply chain

Installing an extension means running someone else's code. This page says what Orrery checks, and what it does not.

## Grants

An extension has no capability except through a token the policy engine issues for one specific call. Its manifest lists what it asks for (`[requires]`), and you decide at install:

```text
 buildgraph 1.2.0 requests:
   read     $WORKSPACE/**
   spawn    java
```

- **Denying does not fail the install.** The tools that need the denied capability are disabled and never offered to the model; the rest work. The ledger records `degraded`.
- **An upgrade shows a diff.** A capability the old version did not ask for is marked new and defaults to deny.
- **Every call is checked and audited.** File, process, network and credential access go through `ctx`, under your permission rules. `orrery ledger --subject ext:<id>` shows what an extension did and what was refused.

## The runtime is the boundary

| Runtime | What actually contains it |
|---|---|
| `wasm` | Not runnable yet: no Orrery build can load one, and it is skipped with "no host". Planned as a real sandbox. |
| `node` · `python` · `process` | Capabilities are withheld, not sandboxed. The extension runs as a child process with no handles, but a determined one can reach around the SDK: a native addon, a subprocess of its own. |
| `native` | Compiled into the harness. No boundary. |

No runtime that runs today sandboxes the code. If you do not trust it, do not install it: read the code and the grants it asks for first.

## Pinned and unpinned

| Source | Checked |
|---|---|
| A bare name from your organisation's signed index | Index signature, then the pinned sha256, then the manifest's requests against the index's copy. Nothing runs before the signature check. |
| A bare name from Orrery's extension list | The list is fetched over HTTPS from `kouji-dev/orrery-releases`, where only maintainers can push. It is not signed and pins nothing: the name becomes the entry's source, below. |
| `npm:`, `github:` (release zips: hash-checked against `SHA256SUMS`, not signed), a git URL, a local path, `--link` | No signature and no hash. Installed `pinned: false`, and the ledger says so. |

**A signed index is how an organisation trusts an extension; the other sources are how you try one.** A mismatch between what a signed index says an extension asks for and what its manifest asks for is a hard failure: it is a sign of tampering.

Orrery's list (`https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json`) is a directory, not a review: an author lists an extension with a pull request, and the check reads the file's shape, not the code. Read the code, and the grants it asks for, before you install.

## What a pin does not cover

**A pin does not cover an extension's transitive dependencies.** A signed index pins the extension's own package by hash. The npm packages or crates it depends on are pinned only by its own lockfile, which is not part of the review. A malicious dependency deep in that tree is still a hole.

No runtime that runs today closes it: `node`, `python`, `process` and `native` all run a dependency with the extension's own reach. A `wasm` runtime would, once it can run.

## For an organisation

An administrator pins a version set with a signed index and turns everything else off, in the managed layer:

```toml
# managed.toml — not overridable by users
[registry]
index    = "https://registry.corp.internal/orrery/index.toml"   # or a path
key      = "<public key, hex>"
unpinned = "refuse"     # refuse | warn | allow
```

- `refuse`: anything not in the index is refused at install and skipped at load, with the reason and the index in the ledger. Only an extension in `~/.orrery/extensions` can pass at load: a repository's own `.orrery/extensions` is skipped, whatever receipt it carries, since nothing signs a receipt.
- `warn`: installs, with a loud ledger entry.
- `allow`: the default.

Make and sign the index with `orrery registry init`, `add`, `sign` and `verify`; all of them work offline. The signing key is a file and a secret.

![Make and sign an index for your organisation](../media/registry-sign.mp4)

## Report a problem

Open an issue on [`kouji-dev/orrery-releases`](https://github.com/kouji-dev/orrery-releases/issues). A listed extension that should not be is removed from `extensions.json` by a pull request; a bare name then no longer resolves to it. In your organisation's signed index, a revoked version goes in its `revoked` list, and clients refuse to load it after their next index fetch.

## Limits

- **Orrery's list is unsigned.** A compromised maintainer account, or GitHub itself, could change what a name resolves to. If that is in your threat model, run your own signed index with `[registry] index` and `key`, and set `public = false`.
- **Removing an entry does not reach installed copies.** Only a signed index's `revoked` list stops one from loading.
- **No pin from the list.** An npm or crates.io version cannot be republished; a git branch or tag can move.
- **Dependencies are not reviewed**, by the list or by a signed index.
- **A gallery category is the author's own keyword.** `tools` or `mcp` in `keywords` files an entry under that chip; nobody checks that it fits.
