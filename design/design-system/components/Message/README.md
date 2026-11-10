`<ds-message>` One chat message: user, agent, tool or system.

## Attributes, content and events

- `<ds-message>`: attributes `kind`, `author`, `time`, `tone`; slots `default`; events none.

## Usage

- Pick `kind` (user, agent, tool, system); the author is `--ink`, time `--ink-3`.
- Keep the body in `--fs-body`; code goes in `ds-code`.
- Show tool activity with `ds-tool-call`, not `kind="tool"` text.
