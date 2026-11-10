`<ds-tool-call>` A tool call row with its state, argument, time and output.

## Attributes, content and events

- `<ds-tool-call>`: attributes `name`, `state`, `arg`, `time`, `open`, `compact`, `meta`; slots `default`; events `ds-change`.

## Usage

- Show `name`, `state` (running, ok, error) and `arg`; state colour is `--st-running`, `--sem-add`, `--sem-del`.
- Use `compact` for dense lists; output opens on click.
- Show a `time` once finished.
