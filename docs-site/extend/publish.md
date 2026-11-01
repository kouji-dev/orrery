---
title: Publish an extension
section: Extend
order: 8
---

# Publish an extension

Orrery's extension list is one file, `extensions.json`, at the root of
[`kouji-dev/orrery-releases`](https://github.com/kouji-dev/orrery-releases). The gallery reads it, and `orrery install <name>` looks names up in it:

```text
https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json
```

To be listed, publish your extension somewhere `orrery install` can fetch it, then open a pull request that adds your entry. That is the whole process.

## 1. Publish the package

Anywhere `orrery install` takes:

| Source | Example |
|---|---|
| npm | `npm:orrery-ext-buildgraph` |
| crates.io | `crate:orrery-ext-buildgraph` |
| a git URL | `https://github.com/you/buildgraph.git` (add `#<tag>` or `#<sha>` to fix a version) |

`orrery.toml` must be at the package root. Check it first:

```bash
orrery ext test ./buildgraph
orrery install npm:orrery-ext-buildgraph   # what a bare-name install will run
```

## 2. Add your entry

Fork `kouji-dev/orrery-releases`, add one object to the `extensions` array of `extensions.json`, and open a pull request into `main`:

```json
{
  "id": "buildgraph",
  "name": "Buildgraph",
  "description": "Answers which targets a change rebuilds, from the build graph.",
  "author": "your-github-login",
  "source": "npm:orrery-ext-buildgraph",
  "repository": "https://github.com/you/buildgraph",
  "version": "1.2.0",
  "keywords": ["build", "bazel"],
  "capabilities": ["read", "spawn"]
}
```

| Field | Required | What |
|---|---|---|
| `id` | yes | The bare name: `orrery install buildgraph`. The `id` in your `orrery.toml`. Lowercase letters, digits and `-`; unique in the list. |
| `name` | yes | The name the gallery shows. |
| `description` | yes | One or two sentences, your own words. |
| `author` | yes | Your GitHub login. |
| `source` | yes | What `orrery install` takes: `npm:<pkg>`, `crate:<name>`, or a git URL. |
| `repository` | yes | Where the code is read. |
| `version` | yes | The version a bare name installs (for npm and crates.io). |
| `keywords` | no | Words the gallery searches. A keyword that names a category puts the entry under that gallery chip: `tool(s)`, `provider(s)`, `agent(s)`, `workflow(s)`, `skill(s)`, `mcp` (or `mcp-server`), `client(s)`, `view(s)`, `grader(s)`, `memory`, `session`. The first match wins; with none, the entry shows only under All. |
| `capabilities` | no | What your manifest's `[requires]` asks for, as the gallery shows it. |

The pull request's check validates the file: valid JSON, `schema` 1, every required field a non-empty string, a unique `id`, a `source` in one of the three forms. A maintainer merges it.

A new version is a pull request that changes `version`. Delisting is one that removes the entry.

## How a listed extension installs

`orrery install buildgraph` fetches the list, finds `buildgraph`, and installs `npm:orrery-ext-buildgraph@1.2.0`, exactly as if the person had typed it: the grants are asked for, and the install is recorded `pinned: false`. `buildgraph@1.3.0` installs that version from the same source instead.

## Before you publish

- Run `orrery ext test ./your-extension`. No model, no network.
- Ask only for what you need, and say why in your README. An install prompt is only meaningful if someone could have said no.
- Commit a lockfile. Your dependencies are not reviewed. See [Grants and the supply chain](../work-safely/supply-chain.md).

## Limits

- **Listed is not reviewed.** The check reads the file's shape, not your code. The grant prompt and the runtime are what protect a person who installs it.
- **Not signed, not pinned.** The list is trusted because only maintainers can push to `orrery-releases` `main`, and it is read over HTTPS. An entry names a source, not a hash.
- **A git source can move.** npm and crates.io never reuse a published version; a branch or tag can change. Use `#<sha>` in `source` for a reproducible install.
- **A git source ignores `@version`.** `orrery install notes@2.0.0` installs whatever the entry's `source` names.
- **Not instant.** GitHub caches raw files for a few minutes after a merge.
- **Conflicts.** Two pull requests that both append an entry conflict; rebase yours on `main`.
- **Delisting does not uninstall.** A person keeps an installed copy until they `orrery remove` it.
- **First come, first listed.** A maintainer refuses an `id` that takes another project's name.
- **No `orrery publish`.** It was removed with the signed public index (decision 0097). Open the pull request yourself.
