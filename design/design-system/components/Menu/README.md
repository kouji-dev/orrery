`<ds-menu>` A menu of ds-menu-item rows, moved with the arrow keys.

## Attributes, content and events

- `<ds-menu>`: attributes `label`; slots `default`; events none.
- `<ds-menu-item>`: attributes `icon`, `shortcut`, `danger`, `disabled`, `checked`, `value`; slots `default`; events `ds-select`.
- `<ds-menu-sep>`: attributes —; slots —; events none.
- `<ds-menu-label>`: attributes —; slots `default`; events none.

## Usage

- Lead every item with an `icon`, then the text; shortcuts are `--ink-3`.
- Surface is `--elev`; hover `--elev-hover`.
- Mark removal `danger` and keep it last, after a `ds-menu-sep`.
