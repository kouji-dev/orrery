# orrery-ext-git

Git tools over gitoxide, reusing the knowledge in ade/src-tauri/src/git/.

**Manifest field.** `tools` — this crate is a first-party implementation of
`ExtensionDefinition.tools`, and it loads through `orrery-host` like any third-party
extension: the ledger shows it, a deny rule disables it, `orrery ext test` runs it.

**Status.** Implemented: read verbs `status`, `log`, `show`, `diff`, `blame` (gitoxide) and write verbs `commit`, `push`, `pr` (system `git` / `gh`, through the broker's `spawn`).
Implementation plan:
[`harness/docs/plans/06-extension-host.md`](../../../docs/plans/06-extension-host.md).

See [`orrery.toml`](orrery.toml) for what it provides and what it requires.

## What it asks for, and why

| Capability | Why |
|---|---|
| `read = ["$WORKSPACE/**"]` | It reports on the tree: status, log, show, diff, blame. Nothing outside the workspace is any of its business. |
| `write = ["$WORKSPACE/.git/**"]` | The repository's own `.git` (what `commit` changes) and nothing else. The worktree stays unwritable: "can commit" is not "can edit"; that is `builtin.write`'s job. |
| `spawn = ["git", "gh"]` | `commit` and `push` run `git`, `pr` runs `gh pr create`. Argv only, never a shell, so a message cannot become a command. Push and PRs need credential helpers and `gh auth`, which gitoxide does not speak. |

## The write verbs and permissions

| Tool | Input | Runs |
|---|---|---|
| `git.commit` | `message`, `paths?`, `all?` | `git commit [-a] -m <message> [-- <paths>]` (paths are `git add`ed first) |
| `git.push` | `remote?`, `branch?` | `git push [<remote|origin> <branch>]` |
| `git.pr` | `title`, `body?`, `base?` | `gh pr create --title <t> --body <b> [--base <base>]` |

They are **asked by default**: the permission floor never allows them, so
`allow = ["tool(*)"]` alone still asks. Name them to decide
(platform decision 0008 §4; consent per harness decision 0041):

```toml
[permissions]
allow = ["tool(git.commit)"]   # go ahead
ask   = ["tool(git.push)"]     # ask each time (the default)
deny  = ["tool(git.pr)"]       # refuse; the message names this key
```

The prompt shows the exact command; a refusal says which key to change. With
nobody to answer (`orrery run`) an ask is refused.

## How a policy check happens when gitoxide uses `std::fs`

gitoxide opens the object database itself, which the broker cannot mediate. So
before any verb touches a repository, the bundle asks the broker to read the
repository marker — a real, policy-checked `read` call against that path. A
**denial** stops the verb and becomes `Outcome::Denied`, and lands in the ledger.
Anything else does not, because the probe asks "may I", not "is it there".

## Tests

```
cargo test -p orrery-ext-git
```

The read verbs and the write verbs (`tests/write_verbs.rs`: argv, a real commit with a hostile message, the refusal without `spawn`). The refusal path runs against the mock broker in
`orrery-ext-api::testing`; the five verbs run against a real repository built in
a temp directory with the system `git` binary — deliberately not with gitoxide,
because a test that built its commits with the library under test could not catch
a library that writes and reads its own mistake consistently.

No network, and nothing outside the temp directory.

## The person's own actions (core's `orrery-workspace`)

They are not in this extension: core's `orrery-workspace` holds them, and this
crate no longer re-exports it (an extension depends on core only through
published crates; `cargo xtask deps-check`). A library, not tools: `read`, `commit` and
`push` are what the node runs when the **person** opens a file, commits or
pushes on a session's workspace (`workspace.read`, `workspace.commit`,
`workspace.push`; harness decision 0051). The node reaches them through
`orrery-harness` (invariant 5); there is no policy token and no consent
prompt, and the node audits each as the person's (`person.action`). Errors
are `WorkspaceError` values with a stable `code()`.

| Function | Does |
|---|---|
| `read(root, path)` | the file's text: inside `root` only (symlinks out refused), at most 1 MiB, UTF-8 only |
| `commit(root, message, paths?)` | `git add -A [-- paths]` then `git commit -m` → the new sha; every change when `paths` is absent |
| `push(root)` | `git push`, or `git push --set-upstream origin HEAD` with no upstream → `{ok, output}` |
