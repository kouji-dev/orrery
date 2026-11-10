`<ds-tabbar>` The phone's bottom tab bar.

## Attributes, content and events

- `<ds-tabbar>`: attributes `value`, `label`; slots `default`; events `ds-change`.
- `<ds-tabbar-item>`: attributes `selected`, `icon`, `value`, `disabled`, `badge`; slots `default`; events none.

## Usage

- Use only in phone layouts, at most 5 items at `--tap` height.
- Give each item an `icon` and a one-word label.
- The selected item uses `--ui-ink`.
