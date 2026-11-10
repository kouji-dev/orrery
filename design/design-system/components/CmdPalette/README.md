`<ds-cmd-palette>` The command palette: type to filter, arrows to move, Enter to run.

## Attributes, content and events

- `<ds-cmd-palette>`: attributes `open`, `placeholder`, `inline`; slots `default`; events `ds-close`, `ds-select`.
- `<ds-cmd-item>`: attributes `icon`, `group`, `sub`, `shortcut`, `active`, `value`; slots `default`; events none.

## Usage

- Group items with `group`; the active row is `--panel-3`.
- Give every command a `shortcut` when it has one (`--ink-3`).
- Never put destructive commands first.
