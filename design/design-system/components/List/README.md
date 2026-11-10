`<ds-list>` A selectable list of ds-item rows.

## Attributes, content and events

- `<ds-list>`: attributes `boxed`, `rows`, `label`, `static`; slots `default`; events `ds-select`.
- `<ds-item>`: attributes `selected`, `icon`, `meta`, `sub`, `disabled`, `value`, `size`, `bar`; slots `default`, `start`, `end`; events none.

## Usage

- Use `boxed` or `rows` for selectable lists; selected row is `--ui-sel`.
- Use `bar` for navigation (`--panel-3`, `--hair-2`, accent bar `--ui-ind`).
- Put the title first, `meta` (`--ink-3`) last.
