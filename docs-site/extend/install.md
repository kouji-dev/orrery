---
title: Install and manage
section: Extend
order: 2
---

# Install and manage extensions

## Install

![Install an extension, then remove it](../media/install-cli.mp4)

```bash
orrery install <source>
```

One argument, in four forms:

| Form | Installs from | Pinned |
|---|---|---|
| `buildgraph` · `buildgraph@1.2.0` | Orrery's extension list, which names one of the sources below; or your organisation's signed index. One of Orrery's own (`ratatui`, `builtin`, `git`, `relay`, ...) comes from its release on `kouji-dev/orrery-releases`, at this Orrery's version only. | Only from a signed index |
| `github:owner/repo` · `…#id` · `…@1.2.0` · `https://github.com/owner/repo` | A GitHub repository's release zips ([below](#from-a-github-repository)). | No (the zip is hash-checked) |
| `npm:@scope/orrery-ext-x` | npm. | No |
| `./path` · `C:\path` · `/abs/path` · `file:path` · `./path --link` | A local extension folder, a release zip (`git-0.2.2-…-rust.zip`), or a folder of extensions with `#id` (`./extensions#git`); checked like a release install ([Local extensions](#local-extensions)); `--link` links a folder for development. | A zip, against a `SHA256SUMS` beside it |

Any other git URL (`https://host/repo.git`, `…#tag`, `…#sha`) still clones the repository; only a `sha` is reproducible. `crate:` and `crates-io:` are no longer sources: a crate is source, and nothing builds a runnable extension on install. The error says to use the extension's release zip.

A bare name resolves against the first index it finds: `--index <path>`, then `[registry] index` in the managed layer, then in your user layer, then Orrery's extension list:

```text
https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json
```

- **A list** (any index ending in `.json`, Orrery's included) names a source for each extension. `orrery install buildgraph` prints `buildgraph is listed as npm:orrery-ext-buildgraph@1.2.0` and installs that, exactly as if you had typed it: unpinned, grants asked. The [gallery](/extensions/) shows the same list, grouped by the categories authors name in `keywords` (`tools`, `mcp`, ...). How to get listed: [Publish an extension](publish.md).
- **A signed index** (`index.toml`, with `[registry] key`) pins a version and a `sha256` and lists what the extension asks for. It is what an organisation uses to say "these versions and nothing else"; see [Grants and the supply chain](../work-safely/supply-chain.md#for-an-organisation).

### From a GitHub repository

```bash
orrery install github:you/buildgraph            # the newest release for this machine
orrery install github:you/tools#jira@0.4.0     # one extension of several, at a version
```

Orrery scans the repository without downloading a zip:

- **Releases:** the asset names (`<id>-<version>[-<target>]-<lang>.zip`, see [Publish](publish.md#the-zip)) give each extension's versions, targets and language.
- **Code:** the default branch's file tree is listed once and every `orrery.toml` is read raw.
- The two are joined per extension: released for this machine, in the code only, or released for other targets only.

It then downloads the zip and the release's `SHA256SUMS`, and **refuses** unless:

- the zip's sha256 is the one in `SHA256SUMS` (a missing file or line is refused, naming what the author must publish);
- the `orrery.toml` inside agrees with the name: id, version, language, and for a compiled language the target;
- it is a zip for this machine: a compiled language needs its target's zip, any other language one platform-free zip.

Consent comes after the download and the check, and nothing runs before it. The install is then recorded in `config.toml` as `extensions.<id>.source`, `version` and `granted`.

**Token.** Unauthenticated, GitHub allows 60 API requests an hour; a scan uses two. Set `GITHUB_TOKEN`, or sign in with `gh auth login` and Orrery reads `gh auth token`. The token is sent to GitHub and never stored.

A URL is fetched by `orrery install` itself over HTTPS, cached by ETag under `<state-dir>/registry/index-cache/`, and the fetch is recorded in the audit stream. Offline, the cached copy is used, with a warning. A managed `[registry] public = false` turns Orrery's list off.

### Flags

| Flag | Meaning |
|---|---|
| `--to user\|workspace` | Which layer. `user` (`~/.orrery/extensions/`) by default. |
| `--user` | Same as `--to user`. |
| `--link` | Link a local folder instead of copying it: a symlink, or on Windows without Developer Mode a directory junction. |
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

At a terminal, without `--yes`, the install asks once the package is downloaded and verified, before anything is placed or started. The question lists what it requests and, for each mod it declares, its reach card (the hosts it fetches from, the files it reads, the keys it sends, whether it sends prompts):

```text
pr-board 0.1.0
 pr-board 0.1.0 requests:
   run.send
[surface.board] reaches fetches from api.github.com · reads nothing · sends keys nothing · sends prompts to the agent, labelled as its own
Install it? [y/N]
```

`y` grants everything it requests and installs it. Anything else is a no: nothing is placed or started, and the command exits 4 with `orrery install <source> --yes` as the way to skip the question. `/extensions` asks the same, once for the whole batch, with the same reach cards.

Without a terminal, nobody is asked: requests are denied by default, and the extension installs anyway with less: the tools that need it are disabled, and the ledger records `degraded`. Its program is not started at install (it starts in its first session, with only what was granted). Pass `--yes` to grant everything.

Your answers are saved in the layer's `config.toml`, beside where the extension came from, and a load grants that list and nothing more:

```toml
[extensions.anthropic]
source = "github:kouji-dev/orrery-releases"
version = "0.3.6"
granted = ["creds(anthropic)", "net(api.anthropic.com)"]
```

- `granted` lists what you said yes to, one `aspect(target)` each, `aspect(*)` for a whole aspect. A `net`, `creds`, `model` or `run.send`
  missing from it is not granted at load, whatever the rules say. (`tool`, `read`, `write` and `spawn` are always
  the rules'.) An install from before this has no `granted` and gets what it declares, as before.
- Edit `granted` to change them. Only the user, organisation and managed layers count, so a repository's `config.toml` cannot grant anything.
- **Nobody asked keeps your answers.** A reinstall with no terminal and no `--yes`, and the update of one of Orrery's own a start does, keep the old `granted`. If the new version asks for a new host or key, the install says so, it runs without it (one of Orrery's own then also loses the `net` and `creds` it gets for its name), and `orrery install <id>` asks you.
- The package's program runs with your rights. `orrery install` starts it once, to learn what it offers, only after you answered `y` at a terminal or passed `--yes`; otherwise its first session starts it.
- **Orrery's own ids are not for look-alikes.** `anthropic`, `builtin`, `ratatui`, `claude-code`, `relay`, `acp` and the rest install only from Orrery's releases, a folder under `[registry] extensionSources` (the dev home's build) or a signed index. A package from anywhere else that names itself with one is refused before anything is placed, `--force` or not, so a look-alike never gets the real one's grants. Give it an id of its own.

## Remove

```bash
orrery remove buildgraph
orrery remove buildgraph --from workspace
```

When it is installed at both layers, `remove` asks which instead of guessing.

Its settings, the `[extensions.buildgraph]` table of your user `config.toml`, are kept: installing it again picks them back up. `orrery remove buildgraph --purge-config` deletes that table too. One of Orrery's own is turned off rather than removed, and keeps its table whatever is passed, since that is where `enabled = false` lives.

## Inspect

![List and inspect extensions](../media/ext-cli.mp4)

```bash
orrery ext list                  # every extension: where it comes from (FROM), its process, state and memory
orrery ext browse                # every extension, installed or not: ● installed, ○ available, ↑ update
orrery ext show buildgraph       # its folder, the copy it shadows, its tools, commands and state
orrery ext test ./my-extension   # run its tests against the mock broker
```

Extensions load from `~/.orrery/extensions` (`FROM` `user`) and the project's `.orrery/extensions` (`workspace`). Both are listed; for one id the workspace copy is used, and the user copy it hides is listed as `shadowed` right under it. `ext list` reads what each offers from the cache filled at install, so listing starts nothing; `ext test` actually starts one.

## In a session

![Install an extension from the list](../media/extensions-install.mp4)

`/extensions` opens one list of every extension, installed or not, the same rows `orrery ext browse` prints. A search box sits at the top, the filters **All · Installed · Updates** (with their counts) under it, then the rows. Each row is two lines:

```
● git (0.2.2)                                         ↑ 0.2.3
  tools · by kouji-dev · Git status, diffs, commits and branches as agent tools.
```

The mark is `●` installed, `○` not installed, `↑` an update (its version on the right); `✓` before it means selected; an unloaded row is dimmed and says `unloaded`. The second line is its kinds, its author and its description. Above the rows, the required roles (session store, provider, client) and what fills each, `✗` when none does.

Focus moves between the filters, the search box under them and the list (the list has it when the screen opens). There is no key to search: move to the box and type.

| Key | On the list | In the search box | On the filters |
|---|---|---|---|
| ↑ ↓ (j k on the list) | move; ↑ on the first row goes to the search box | ↑ the filters, ↓ the list | ↓ the search box |
| ← → | the previous / next filter | move in the text | the previous / next filter |
| Tab | the next filter | the next filter | the next filter |
| typing | — | filters live: names, descriptions, authors, tags, kinds | — |
| Space | select or unselect the row | types a space | — |
| `i` `u` `x` `l` | install, update, remove, load or unload the selection (else the row) | types the letter | — |
| Enter | the row's details | the list | the list |
| `r` · `p` | fetch the list again · the processes (also `/ps`) | | |
| Esc | clear the selection, then close | empty it, then the list | the list |

Acting on several asks once: one question lists each extension and what it asks for, then **Install all**, **Choose which** (leave any out) or **Cancel**. Each then shows its step (download, verify, consent, install) and ✓ or ✗ with its fix; a failure does not stop the others, and a summary ends it ("3 installed, 1 failed: see its fix. Type /extensions reload to attach them."). The list stays usable meanwhile.

### Attaching: `/extensions reload`

Installing does not change the running session. What you install or update (from the list, `orrery install` in another terminal, Orrery Desktop or Cloud, or a hand edit of `config.toml`) reaches it when you type:

```
/extensions reload
```

It attaches what is installed and not attached, restarts what was updated, retries what failed to start, and detaches what was removed, then says what changed:

```
Attached: anthropic, git.
Restarted (updated): lsp.
Did not start: broken. `orrery ext ps` says why; fix it and reload again.
```

Everything an extension serves follows: its tools, its slash commands, its providers (`/providers`, `/model`) and its interceptors (a guard is asked from the agent's next call, a change to the context or the request from its next request to the model). It starts with its settings as `[extensions.<id>]` holds them at that moment. Closing the list with something still unattached reminds you once. A new session starts with everything installed.

A removal is the exception: removing or turning one off (`x` in the list, `orrery remove`, `enabled = false`) detaches it at once.

The installed rows draw at once; the rest land when the list arrives, and a cached copy shows meanwhile. When the rows do not fit, the list shows the ones around the cursor, with `N more above` and `N more below`; the heading, the roles, the totals and the keys stay on screen.

**Limits**
- One batch at a time; installs go to the user layer (`orrery install --to workspace` for the project's).
- Nothing installed attaches until `/extensions reload`; a session left open keeps an updated extension's old version until then.
- A reload does not change an extension that is attached and not updated: a setting or a permission you change for it counts in the next session. A rule you add under `[permissions]` counts in the next session too, for every extension.
- While a reload updates a guard, calls made meanwhile are not guarded, and if it does not start again the session goes on without it. The answer says so (`Did not start`).
- Removing the extension that serves the model in use leaves the session without it: the next turn fails, and `/model` picks another.
- A session looks for removed extensions every 2 s (a config read).
- A built-in is turned off rather than removed (as `orrery remove` does), and updates only with Orrery.
- From the list, sources other than Orrery's folders or releases and `github:` (an `npm:` or git entry) fail with `orrery install <id>` as the fix.
- A batch keeps running if you close the list; its progress is then not shown.
- At 40 columns the second line keeps the kinds and the author only.
- Offline it shows the cached list and its age; with nothing cached only the installed rows, and `orrery install <source>` (a git URL, a folder or `npm:<package>`) still works.
- The roles line counts what is installed and loaded by its kinds; a provider named with `--provider` that is not an extension reads as missing.
- The list is cached under `~/.orrery/registry/index-cache/` even when `--state-dir` points elsewhere.

## Skills and MCP in a session

`/mcp` and `/skills` add and remove MCP servers and skills from the TUI. A change applies from the next turn.

## When an organisation pins versions

Under a managed `[registry] unpinned = "refuse"`, every unpinned source is refused, and the ledger says why. See [Grants and the supply chain](../work-safely/supply-chain.md).

## Orrery's own extensions follow it

After an upgrade, the next `orrery` or `orrery run` brings Orrery's own extensions to its version, on one line:

```text
⣎⣹ Updating · ratatui 1 of 3 · downloading · 2s
✓ Updated ratatui, openai-compat, builtin · 4s
```

Turn it off with `orrery config set registry.autoUpdate false`, or by hand:

```toml
[registry]
autoUpdate = false
```

Then `orrery install <id>` updates one, and `orrery ext list` shows each version.

### Limits

- **Only what came from Orrery's releases.** A folder install, a link, an extension turned off and a run with `[registry] extensionSources` are left alone. So are other authors' extensions.
- **Only forward.** An extension newer than this `orrery` is left as it is, so two Orrery versions on one machine do not keep replacing each other's copies.
- **Swapped in whole.** The new copy lands beside the old one and replaces it last; a crash midway leaves the old one working, and an update refused after the swap (a client failing its fixtures, a receipt that cannot be written) puts the old one back. A crash after the swap leaves a hidden `.<id>.old-<pid>` folder beside it, safe to delete.
- **It grants nothing new.** What the new version newly asks for stays off until `orrery install <id>` asks you.
- **A failure does not stop the start.** It opens with what is there, warns with the commands, and tries again in an hour. Offline, one try can take up to 20 seconds.
- **Another `orrery` running on Windows** holds its programs, so the update fails and tries again later.
- **A script's first run after an upgrade downloads.** Set `registry.autoUpdate = false` where a run must not touch the network.

## What the first run installs

The `orrery` download is the binary alone. A new install fetches three of Orrery's own extensions the first time you run `orrery`, without asking: `ratatui` (the terminal client), `openai-compat` (a provider) and `builtin` (the read, write, edit, bash, grep and glob tools), from the release at this Orrery's version. In a terminal, one line changes in place until it ends on `✓` or `✗`:

```text
⣎⣹ Installing defaults · ratatui 1 of 3 · downloading · 2s
✓ Installed ratatui, openai-compat, builtin · 7s
```

When stderr is not a terminal, or with `--json`, it prints one plain line per extension instead.

If one fails, nothing opens and `orrery` exits 6. You see one `orrery install <id>` per extension that failed, and the reason. The others stay installed, and the next `orrery` fetches only what is missing. Ctrl+C keeps what finished and exits 130.

 The session store is linked into `orrery`. It creates `~/.orrery/` and `~/.orrery/config.toml` when missing, records each install there and sets `[ui] default`; an existing `config.toml` is never overwritten, only missing keys are added. The provider is set up by `/providers` (or `--provider` for one run, which then installs no provider). `orrery run -p` and `--json` install the provider and the tools, never the client. Every other built-in (`git`, `agents`, `subagents`, `workflows`, ...) is `orrery install <id>`.

`openai-compat` is the only provider installed by default: set its base URL and key, or pick another with `/model` or `--provider`. Others are one `orrery install` away.

## Local extensions

`orrery install <path>` checks what it installs the way an install from a release does, and refuses
with the fix:

| Path | Checked |
|---|---|
| an extension folder (`orrery.toml` at its root) | the manifest parses (unknown fields warn), its `api` is not newer than this Orrery, the program `[process]` names exists, the language chosen exists |
| a release zip | the same, the name against the manifest's id, version, language and target, and the hash against a `SHA256SUMS` beside it when there is one |
| a folder of extensions | `<path>#<id>` picks one; without `#id` the error lists the ids |

Consent comes before anything runs. The install is recorded as `[extensions.<id>] source = "path:<absolute path>"` with its `version`.

`[registry] extensionSources` makes a folder of extensions the place Orrery's own come from, instead
of the release on GitHub: the first run, `orrery install <id>` and updates install from it, and the
list shows what it holds. A dev build is tested this way; a mirror or an offline machine can be too.

## Limits

- **An install from a folder copies through links.** A dependency pnpm links is copied whole into the extension, so a large `node_modules` makes a large install. A link back up the tree is skipped; a link to nothing fails, naming it.
- **Rate limit.** 60 GitHub requests an hour without a token; with one, 5000. A rate-limited scan says so and names `GITHUB_TOKEN` and `gh auth login`.
- **Private repositories.** The scan works with a token, but the zips download by their browser URL, which a token does not open: such an install fails at the download. Install from a path, or make the release public.
- **First 100 releases only**, and a repository tree GitHub truncates may miss a manifest.
- **GitHub only.** Another host needs `npm:`, a git URL or a path.
- **A folder is not hash-checked.** It has no `SHA256SUMS`; install the release zip to have the hash checked.
- **Linked folders are not copied.** `orrery install <folder>` fails with `Access is denied` on a folder holding a link to a directory, such as a `node_modules` made by pnpm on Windows. Install from the release zip or `npm:`, or use `npm install --install-links` in the folder first.
- **`--link` on Windows is a junction when symlinks need rights.** Without Developer Mode a symlink fails (`os error 1314`), so the link is a directory junction, which needs none. A junction takes a local folder only: one on a network share fails, with what Windows said. `orrery remove` takes the junction away, never your folder.
- **A path source must stay put.** `[extensions.<id>] source = "path:…"` is where an update looks again; a moved folder is reported missing.
- **`extensionSources` serves Orrery's own ids only.** A third party's id still resolves through its list entry.
- **Linux means musl.** Zips for Linux are the static musl builds; another libc is not matched.
- **No zip for this machine.** A compiled extension released for other targets only is refused, naming the targets that exist and the repository. It is never built on install.
- **No release, code only.** A `node` or `python` extension found only in a repository's code is refused for now; install it from a path or from `npm:`.
- **Several extensions in one repository.** The install lists them as `orrery install github:owner/repo#id` and stops; there is no picker yet, so name the `#id`.
- **Hidden is unlisted, not secret.** A hidden extension (`relay`) is installed only by naming it; anyone reading a release's assets sees it.
- **The first run needs the network.** Offline, a new install says what is missing and the commands to run. Three extensions are installed that you did not choose; each is listed in `/extensions` and removable.
- **A slow link can fail a download.** Each request gives up after 20 seconds, whole zip included; the line says `slow connection` after 10. Install from a folder with `[registry] extensionSources` on a link that slow.
- **The first-run line uses text marks.** A braille ring, `✓` and `✗`, or `[loading]`, `[done]` and `[error]` with no colour: the image mark needs a client, and none is installed yet. Below 60 columns it drops the step, and it is cut rather than wrapped on a terminal narrower than the line.
- **Ctrl+C during the first run.** It takes effect at once before an extension is being placed, and after that extension otherwise. When stderr is not a terminal it is the ordinary Ctrl+C, and an install killed while placing can leave a partial folder: delete it from `~/.orrery/extensions` and run `orrery` again.
- **Built-ins match the running Orrery.** One of Orrery's own never installs at another version; update Orrery to update it. Installs from harness-v0.2.x keep unpacked extensions beside the old `orrery` until you reinstall.
- A first run that installs the defaults is specified and lands in the same release as the zips.

- **Orrery's list is not signed and not reviewed.** It is trusted because only maintainers push to `kouji-dev/orrery-releases` `main`, and it is read over HTTPS. A listed extension is as trusted as its source: read the grants before you say yes.
- **A bare name from the list is unpinned.** It installs the entry's source; nothing checks a hash. A git source on a branch or tag can change under the same name.
- **The question is all or nothing.** `y` grants every request; there is no per-request answer at the terminal yet. An install run again asks again and replaces `granted`.
- **`granted` is in your config file:** whoever can edit your user, organisation or managed layer can widen it, as with any other key. A trusted workspace's `granted` is ignored.
- **The program never starts before a yes.** With no terminal and no `--yes`, what it offers is learned in its first session instead of at install, so that first start is slower.
- **Delisting does not uninstall.** An extension removed from the list keeps working where it is installed.
- **The first fetch needs the network.** With no cached copy, a bare name fails offline and names the URL; install by source instead.
- **A git source ignores `@version`.** The entry's `#ref` decides.
- **The question is a plain line.** `orrery install` asks on stdout and reads stdin; a redirected stdin or stdout counts as no terminal, so everything is denied unless `--yes`.
- **`granted` matches the ask's text exactly.** A new version that writes the same ask differently (a wider scope) reads as new and is asked again.
- **The program starts with your full rights** once you say yes or pass `--yes`, whatever you granted: grants limit what it may do through Orrery, not what its process can do.
- **A release zip unpacks to 1 GiB at most,** all entries together, and two entries may not share one stream of data. Past that the whole package is refused before anything lands.
