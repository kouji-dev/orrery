# Changelog

## Unreleased

- Implemented: `hover`, `definition`, `references`, `diagnostics`, over a
  managed LSP client.
- `LspTransport` is injectable, so the suite drives a fake language server
  in-process rather than requiring `rust-analyzer` to be installed.
- One server per language, kept for the life of the bundle: started per call, a
  language server re-indexes the tree on every hover.
- The document is read **through the broker**, so a server is only ever told
  about files the call was allowed to read.
- `symbols` (a file's outline, flat), `workspaceSymbols` (refused with why when the
  server offers no search) and `status` (which server, starting, indexing, ready;
  starts nothing). Every tool is a view call.
- `[extensions.lsp.servers.<ext>]` (`command`, `args`, `language`) picks a file's
  server before the built-in ones; no server, or one not installed, names the key
  and what to install.
- A crashed server is said once and started again on the next call; `$/progress`
  is accepted, so a server reports its indexing.
- Over 2 MB nothing is sent to the server. `definition` and `references` carry the
  `path` as well as the `uri`.
- The Editor view: diagnostics marked in the text, hover (ctrl+k i), definition
  (f12), references (shift+f12), outline (ctrl+shift+o), project symbols (ctrl+t),
  in the terminal and on the desktop.
