`<ds-meter>` A usage bar that turns attention, then danger, as it fills.

## Attributes, content and events

- `<ds-meter>`: attributes `value`, `max`, `tone`, `label`, `size`; slots —; events none.

## Usage

- Set `value` and `max`; the tone turns `--sem-attn` at 75% and `--sem-del` at 90%.
- Add a `label`.
- Never use a meter for progress to completion; use a spinner or text.
