`<ds-toast>` A transient message in a tone, with an action slot.

## Attributes, content and events

- `<ds-toast>`: attributes `tone`, `heading`, `icon`, `persistent`; slots `default`, `action`; events `ds-close`.

## Usage

- Report an outcome with `tone` (info, ok, warn, error); surface `--elev`.
- Offer at most one `action`.
- Use `persistent` only for errors the person must act on.
