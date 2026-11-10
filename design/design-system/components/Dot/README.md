`<ds-dot>` An agent or machine state as a coloured dot, optionally pulsing.

## Attributes, content and events

- `<ds-dot>`: attributes `state`, `pulse`, `size`; slots —; events none.

## Usage

- Use `state` for agent and machine status; colours are `--st-*`.
- Add `pulse` only for `running` (`--dur-pulse`).
- Pair a dot with a text label; never use it as the only signal.
