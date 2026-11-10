`<ds-diff>` A unified or split diff with folded context and change jumps.

## Attributes, content and events

- `<ds-diff>`: attributes `lines`, `mode`, `whole`, `file`, `context`, `lang`, `nonum`; slots `default`; events `ds-select`, `ds-change`.

## Usage

- Added and removed lines use `--code-add-bg` / `--code-del-bg` with their ink tokens.
- Pass `lines` JSON or a slotted `<pre>` of unified text; set `mode="split"` for side by side.
- Fold context beyond `context` lines.
