`<ds-logo>` Draws the Orrery mark in every agent state, as vector or pixel art, with the wordmark and plate. `<ds-mark>` is the old name, kept for older markup.

## Attributes, content and events

- `<ds-logo>`: attributes `state`, `type`, `size`, `wordmark`, `plate`, `label`, `color`, `shader`, `grid`; slots —; events none.
- `<ds-mark>`: attributes `state`, `type`, `size`, `wordmark`, `plate`, `label`, `color`, `shader`, `grid`; slots —; events none.

## Usage

- Pick `state` from the agent vocabulary; colour is the state token (`--st-running`, `--st-blocked`, `--st-waiting`, `--st-done`, `--st-idle`, `--st-offline`).
- Use `wordmark` for the name; the brand font is `--font-brand`.
- Use brand colours (`--brand-1..3`) only inside the mark and boot.
- Let the nearest `data-logo` choose the mark; never set it per instance.
