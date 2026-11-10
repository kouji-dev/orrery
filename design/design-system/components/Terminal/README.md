`<ds-terminal>` Terminal output lines with an optional prompt and cursor.

## Attributes, content and events

- `<ds-terminal>`: attributes `prompt`, `cursor`, `flat`, `label`; slots `default`, `input`; events none.

## Usage

- Ground `--term-bg`, text `--term-body`, font `--font-mono`.
- Mark lines `err`, `warn`, `sys`, `ok` with the `--log-*` colours.
- Use `prompt` and `cursor` only for live input.
