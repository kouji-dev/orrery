# orrery-ext-lsp

Language-server tools: hover, definitions, references, diagnostics and symbols over a managed LSP client.

**Manifest field.** `tools` — this crate is a first-party implementation of
`ExtensionDefinition.tools`, and it loads through `orrery-host` like any third-party
extension: the ledger shows it, a deny rule disables it, `orrery ext test` runs it.

**Status.** Implemented: `hover`, `definition`, `references`, `diagnostics`,
`symbols`, `workspaceSymbols`, `status`; each is also a view call of its Editor.
Implementation plan:
[`harness/docs/plans/06-extension-host.md`](../../../docs/plans/06-extension-host.md).

See [`orrery.toml`](orrery.toml) for what it provides and what it requires.

## What it asks for, and why

| Capability | Why |
|---|---|
| `read = ["$WORKSPACE/**"]` | A language server is told about files by content; `didOpen` carries the text, which has to be read first. |
| `spawn = ["*"]` | The server binary is named by configuration — `rust-analyzer`, `gopls`, `pyright` — so the program cannot be pinned here. Policy pins it where the name is actually known. |

## Which server serves a file

By file extension: `rs` rust-analyzer, `ts tsx js jsx` typescript-language-server,
`py` pyright-langserver. `config.toml` adds or replaces one:

```toml
[extensions.lsp.servers.go]
command = "gopls"        # required: the program, on PATH or a full path
args = []                # optional
language = "go"          # optional: the LSP languageId, default the extension
```

**Limits.**
- One server per program, started in the first call's `root` (the agent's folder
  from the Editor, else the file's folder) and kept until the process stops.
- A row without `command` is skipped. Config is read at each call, but a running
  server keeps the program it was started with.
- The Editor's unsaved text goes through a reload of its view in memory (the shared value `draft`); the app hears the
  file's name while it is unsaved (`unsaved`) and asks before it quits. It keeps no local history: a second ctrl+s after
  a conflict drops the disk's version. A save keeps the file's line ends; mixed ones become CRLF throughout.
- Over 2 MB a file is not sent: the call fails with `too_large`.
- A server that exits is reported once (`not_running`) and started again on the
  next call. A server that hangs answers `timeout` after 30 s.
- `workspaceSymbols` is the server's own search; a server that offers none is
  refused with `unsupported`. No index is kept here.
- Positions are LSP's: zero-based, columns in UTF-16 units.
- A view call runs on the node of the focused agent's machine: a remote agent's
  files are served by a server installed on that machine.

## Where the framing lives, and where it should live

Plan 06 puts `Content-Length` framing in `orrery-jsonrpc`. That crate is
`publish = false`, and `cargo xtask deps-check` rule 2 forbids an extension from
depending on an unpublished core crate — a community author has to be able to
build this against crates.io. So `src/framing.rs` is sixty lines, moved from
`ade/src-tauri/src/lsp/transport.rs`. **When `orrery-jsonrpc` publishes, delete
that module and use its**: `Framed` is the only thing in the crate that touches
bytes.

## Tests

```
cargo test -p orrery-ext-lsp
```

**No process is started and nothing is installed**. The verbs run against a fake language server in the test process — the only way
`rust-analyzer`-shaped behaviour (a `LocationLink` rather than a `Location`,
diagnostics pushed some time after `didOpen`) is reachable on a machine that has
no language server on it. Framing is tested separately over `&[u8]`, because it
is the one part a fake cannot stand in for.
