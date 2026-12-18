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

To be listed, publish your extension somewhere `orrery install` can fetch it, then open a pull request that adds your entry. That is the whole process. Anyone can also install an unlisted extension straight from its repository: `orrery install github:you/buildgraph`.

## 1. Publish the package

### The zip

Publish **one zip per language** on a GitHub release, plus one `SHA256SUMS` for the release. A zip is named:

```text
<id>-<version>[-<target>]-<lang>.zip
```

| Zip | Language |
|---|---|
| `git-0.2.1-x86_64-pc-windows-msvc-rust.zip` | compiled (`rust`, `go`, ...): one zip per target Orrery ships for |
| `jira-0.4.0-node.zip` | `node`, `python`, `wasm`, `none`: one zip for every platform |

- `<lang>` is the key of the `[lang.<name>]` table in `orrery.toml` ([Manifest reference](manifest.md#langname)), never a runtime. `<target>` is present only for a compiled language.
- Read from the right: `<lang>` after the last `-`, `<version>` is the first segment that is a semver, `<id>` before it, `<target>` between.
- An id is never a semver; a language and a pre-release (`1.0.0-beta.1`) never contain `-`.
- Inside: `orrery.toml` at the root, and the program (a binary, a Node bundle with its dependencies inside, a component, files). The manifest exists only inside the zip.
- `SHA256SUMS` has a line `<sha256>  <file name>` for every zip. `orrery install` refuses a zip with no line, or a hash that differs.
- One release may carry several extensions and versions: the names carry them. The tag is yours.

`orrery install` also takes `npm:orrery-ext-buildgraph` for a Node bundle, and a git URL.

### Pack it

![Pack an extension into a release zip](../media/ext-pack.mp4)

```bash
orrery ext pack [DIR] [--lang NAME] [--target TRIPLE] [--out DIR]
```

Checks `DIR/orrery.toml` (default: the current folder), then writes the correctly named zip into `--out` (default: here). `--lang` picks a `[lang.*]` table (default: compiled, then node, then python); `--target` is a compiled language's triple (default: this machine) and is refused for a language with one zip for every platform. It only packs: nothing is built or uploaded. A missing program file or a name the zip cannot carry is refused with the fix.

Run `orrery ext check ./your-extension` first: it lists every problem `ext pack` and `orrery install` would refuse, at once, without writing anything.

### What a pack leaves out

| Left out | When |
|---|---|
| `.git` | Always. |
| The `--out` folder | When it is inside the extension's folder. |
| `target/` at the root | For a compiled language. |
| `node_modules`, at any depth | When no Node program runs: no `runtime = "node"`, no `[lang.*]` with it, no `command = "node"`. A views-only extension's `node_modules` holds the editor's types, which the app never reads. |
| What `[pack] exclude` matches | Always ([Manifest](manifest.md#pack)). |
| Links | Always: a link is never followed, so nothing outside the folder reaches the zip. |

Each left-out group is counted on stderr: `left out node_modules (no Node program): 214 files`, `left out by [pack] exclude: 3 files`. A file the manifest names (a view, a pane, a mod's JSON, the program) that would be left out, or that is a link, is refused instead, naming the file and the fix.

### The template workflow

Copy `docs-site/extend/templates/release-extension.yml` to `.github/workflows/release.yml` and keep the matrix rows for your `[lang.*]` tables. Push a tag `vX.Y.Z` matching `[extension] version`: each row builds one language (one target when compiled), packs it with `orrery ext pack`, and the last job writes `SHA256SUMS` and uploads everything to the release. Then check it:

```bash
orrery ext test ./buildgraph
orrery install github:you/buildgraph        # what a person will run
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
| `name` | yes | The name the gallery shows ([rules](#names-and-descriptions)). |
| `description` | yes | One sentence, your own words ([rules](#names-and-descriptions)). |
| `author` | yes | Your GitHub login. |
| `source` | yes | What `orrery install` takes: `github:owner/repo[#id][@version]` (or a GitHub URL), `npm:<pkg>`, or a git URL. |
| `repository` | yes | Where the code is read. |
| `version` | yes | The version a bare name installs. |
| `keywords` | no | Words the gallery searches. A keyword that names a category puts the entry under that gallery chip: `tool(s)`, `provider(s)`, `agent(s)`, `workflow(s)`, `skill(s)`, `mcp` (or `mcp-server`), `client(s)`, `view(s)`, `grader(s)`, `memory`, `session`. The first match wins; with none, the entry shows only under All. |
| `capabilities` | no | What your manifest's `[requires]` asks for, as the gallery shows it. |
| `kinds` | no | What it is, for the gallery's filters. Any of `client`, `provider`, `session-store`, `tools`, `commands`, `ui`, `agents`. Unknown values fail the list. |
| `npm` | no | The npm package, when `source` is a release zip and npm carries the same package too. |
| `builtin` | no | `true` only for Orrery's own extensions. Orrery's release writes it; you leave it out. |
| `added` | no | `YYYY-MM-DD`: when the entry was first listed. |
| `updated` | no | `YYYY-MM-DD`: when the listed version last changed. |
| `release` | no | For a `github:` source: where the listed `version`'s zip is, so `orrery install` downloads it by name and asks GitHub's API nothing. `tag` (the release tag), `lang` (the zip's language: `rust`, `go`, `node`, `python`, `wasm`, `none`) and, optionally, `sums` (the checksum asset, `SHA256SUMS` when left out). See [below](#how-a-listed-extension-installs). |

A `github:` entry with a `release`:

```json
{
  "id": "jira",
  "name": "Jira",
  "description": "Jira issues and transitions as agent tools.",
  "author": "your-github-login",
  "source": "github:you/jira",
  "repository": "https://github.com/you/jira",
  "version": "0.4.0",
  "release": { "tag": "v0.4.0", "lang": "node" }
}
```

The pull request's check also scans the entry's GitHub source and **fails when it holds no validly named zip and no `orrery.toml` in its code**, or when the extension is `hidden` (a hidden extension is never listed). An `npm:` source is skipped: the registry is the check. The check validates the file: valid JSON, `schema` 1, every required field a non-empty string, a unique `id`, a `source` in one of those forms, `kinds` from the list above, and `added` / `updated` as `YYYY-MM-DD`. A maintainer merges it.

A new version is a pull request that changes `version`. Delisting is one that removes the entry.

### Names and descriptions

The list's CI refuses an entry whose text breaks these, naming the rule:

- **Name**: what a person calls it, 2 to 32 characters, brands spelled as their owners spell them (`OpenAI`, `vLLM`), no full stop.
- **Description**: one sentence of 20 to 140 characters, capital letter first, full stop last, saying what a person gets: `Git status, diffs, commits and branches as agent tools.`
- **Never in a description**: decision or plan numbers, file paths, code or backticks, Markdown, crate or type names, how it is built, and filler such as "as an Orrery provider".

## How a listed extension installs

`orrery install buildgraph` fetches the list, finds `buildgraph`, and installs `npm:orrery-ext-buildgraph@1.2.0`, exactly as if the person had typed it: the grants are asked for, and the install is recorded `pinned: false`. `buildgraph@1.3.0` installs that version from the same source instead.

A `github:` source installs in one of two ways:

- **With `release`**, at the listed `version`: the zip's name is the one every release uses, `<id>-<version>[-<target>]-<lang>.zip` (the target is this machine's when `lang` is compiled). Orrery downloads it and the checksum file from `https://github.com/<owner>/<repo>/releases/download/<tag>/`, checks the hash, and installs. No GitHub API call. If either file is not there, or the checksum file has no line for the zip, Orrery scans the repository instead, as below, and says nothing unless that fails too.
- **Without `release`**, or at another version (`jira@0.3.0`): Orrery scans the repository through GitHub's API (its releases, then its code: two calls) to find the zip, then downloads it the same way.

Orrery's own entries carry a `release`; `cargo xtask list-entries` writes it.

## Before you publish

- Run `orrery ext test ./your-extension`. No model, no network.
- Ask only for what you need, and say why in your README. An install prompt is only meaningful if someone could have said no.
- Commit a lockfile. Your dependencies are not reviewed. See [Grants and the supply chain](../work-safely/supply-chain.md).

## Limits

- **A Node extension keeps its whole `node_modules`**, dev dependencies too: prune it (`pnpm install --prod`) or list folders in `[pack] exclude`.
- **A file the program opens at run time but the manifest does not name** is not protected from `[pack] exclude`: check the zip's list if you exclude broadly.
- **A left-out folder is counted, not read**, up to 100 000 files; past that the note says `100000+`.
- **`ext check` does not compile views**: a JSX syntax error shows when the app loads the view (`orrery ext dev`).
- **Listed is not reviewed.** The check reads the file's shape, not your code. The grant prompt and the runtime are what protect a person who installs it.
- **Not signed, not pinned.** The list is trusted because only maintainers can push to `orrery-releases` `main`, and it is read over HTTPS. An entry names a source, not a hash.
- **A git source can move.** npm never reuses a published version; a branch or tag can change. Use `#<sha>` in `source` for a reproducible install.
- **A git source ignores `@version`.** `orrery install notes@2.0.0` installs whatever the entry's `source` names.
- **Not instant.** GitHub caches raw files for a few minutes after a merge.
- **Conflicts.** Two pull requests that both append an entry conflict; rebase yours on `main`.
- **Delisting does not uninstall.** A person keeps an installed copy until they `orrery remove` it.
- **First come, first listed.** A maintainer refuses an `id` that takes another project's name.
- **Rate limit.** The list check and the install scan use GitHub's API: 60 requests an hour without a token. Set `GITHUB_TOKEN`. An `HTTP 403` with no token is that limit or a network that blocks `api.github.com`; the message says when the limit resets ("it resets in N min") when GitHub sent the time, else "within the hour".
- **A stale `release` costs the scan.** When the listed tag or zip is gone (the entry was not updated with a new release), the install falls back to the two API calls. A wrong `lang` does too. A zip that is there but fails its hash is refused, never retried by the scan.
- **API answers are cached by ETag** under `~/.orrery/registry/index-cache/`, beside the list, so a repeated scan costs a `304`, which GitHub does not count. Downloads and raw file reads are not cached. Delete the folder to forget them.
- **`release` is for the listed version only.** `orrery install jira@0.3.0` scans.
- **Private repositories.** A private repository's zips cannot be downloaded by `orrery install` (a token does not open the browser URL), with or without `release`: publish on a public release.
- **First 100 releases only.** An older release is not seen; the newest 100 and the default branch are scanned.
- **A compiled extension needs a zip per target** Orrery ships for. An install on a target with none is refused, naming the targets that exist. Linux means the static musl build.
- **Node and Python from source without a release are refused.** Publish the zip.
- **Zips are hashed, not signed.** `SHA256SUMS` catches a damaged or swapped download, not a malicious author.
- **Several extensions in one repository** install by `#id` (`github:you/tools#jira`); there is no picker yet.
- **Hidden means unlisted, not secret.** `[extension] hidden = true` keeps an extension out of the list and every browser; anyone reading the release's assets sees it. The list check refuses to list one.
- **`crate:` is gone.** It is no longer an install source or a `source` in an entry; crates.io keeps only the SDK crates.
- **No `orrery publish`.** It was removed with the signed public index (decision 0097). Open the pull request yourself.
- **One bad entry fails the whole list.** The list is read as one file, so a bad `kinds`, a bad date or a repeated `id` makes every bare-name install fail until the entry is fixed or removed. The pull-request check catches it first.
- **`kinds` is a fixed set.** A new kind value needs an Orrery release that knows it: an older build refuses the whole list over it. A build from before these fields ignores them.
- **Dates are checked for shape only.** `YYYY-MM-DD` with a month of 01-12 and a day of 01-31; `2026-02-31` passes.
- **`npm` is not checked against `source`.** A wrong package name is not caught by the check.
- **`builtin` is for Orrery's release.** A pull request from an author that sets it is refused by a maintainer.
