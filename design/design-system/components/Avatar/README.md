`<ds-avatar>` Initials on a tone, for a person or an agent.

## Attributes, content and events

- `<ds-avatar>`: attributes `name`, `tone`, `size`, `square`; slots —; events none.

## Usage

- Pass `name`; initials are drawn on an identity tone `--id-1..7`, hashed from the name when `tone` is absent.
- Use `square` for agents, round for people.
- Never recolour with a state colour.
