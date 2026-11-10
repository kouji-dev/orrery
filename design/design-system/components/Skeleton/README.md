`<ds-skeleton>` Placeholder lines while content loads.

## Attributes, content and events

- `<ds-skeleton>`: attributes `lines`, `w`, `h`, `circle`; slots —; events none.

## Usage

- Match the shape of the content it stands for (`lines`, `w`, `h`, `circle`); ground `--panel-3`.
- Never show one for longer than the load; swap to `ds-empty` on failure.
