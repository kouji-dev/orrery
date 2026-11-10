`<ds-consent>` Asks to run a command: allow once, always, or deny (y / a / n).

## Attributes, content and events

- `<ds-consent>`: attributes `command`, `rule`, `age`, `heading`, `decided`, `tool`; slots `default`; events `ds-select`.

## Usage

- Show the exact `command` and the `rule` that would be saved; ground `--attn-fill`, line `--attn-line`.
- Offer allow once, always, deny (y / a / n); Esc denies.
- Never default to Always.
