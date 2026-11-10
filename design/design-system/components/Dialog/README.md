`<ds-dialog>` A modal dialog with a heading, a body and a footer slot.

## Attributes, content and events

- `<ds-dialog>`: attributes `open`, `heading`, `size`, `sub`, `icon`, `tone`, `inline`; slots `default`, `head`, `foot`; events none.

## Usage

- Use for a decision that blocks the work; surface `--panel`, border `--hair-2`, radius `--r-xl`, `--shadow`, scrim `--scrim`.
- Put the safe action first in the foot, the risky one last in `destructive`.
- Inside a frame, wrap in `.o-sheet-host` or set `inline`.
- Never open a dialog from a dialog.
