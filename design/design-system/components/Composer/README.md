`<ds-composer>` The message box: Enter sends, Shift+Enter breaks a line, busy shows Stop.

## Attributes, content and events

- `<ds-composer>`: attributes `busy`, `placeholder`, `value`, `disabled`; slots `tools`, `meta`; events `ds-submit`, `ds-change`, `ds-stop`.

## Usage

- One composer per conversation, under the messages; Enter sends, Shift+Enter breaks a line.
- Set `busy` while the agent runs: Send becomes Stop, Esc stops.
- Put tool toggles in `tools` and context in `meta`.
