`<ds-banner>` An inline message across a view, in a tone.

## Attributes, content and events

- `<ds-banner>`: attributes `tone`, `icon`, `flat`, `dismissible`; slots `default`, `action`; events `ds-close`.

## Usage

- Use for a message that stays across a view; `tone` picks the fill and line (`--attn-fill`, `--del-fill`, `--live-fill`...).
- Offer `dismissible` unless the state blocks work.
- Use `ds-toast` for transient outcomes.
