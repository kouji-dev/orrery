`<ds-session>` Draws a whole agent conversation and its composer from the shared session store.

## Attributes, content and events

- `<ds-session>`: attributes `sid`, `still`, `readonly`, `ro-text`; slots `dock`; events `ds-open-changes`, `ds-session-send`.

## Usage

- Fill a parent with a fixed height; the element draws the conversation and the composer.
- Pass `sid` to pick a session from the shared store; add `still` to freeze it.
