`<ds-checkbox>` A checkbox, with the mixed state.

## Attributes, content and events

- `<ds-checkbox>`: attributes `checked`, `disabled`, `label`, `indeterminate`; slots —; events none.

## Usage

- Use inside forms and for multi-select; use `indeterminate` for a partly selected group (a folder or a group of files with some staged).
- Label every checkbox: the `label` attribute, or a visually hidden text in its slot when the row already says what it is.
- It is quiet on purpose: it never draws attention away from the row it sits in.

## Look

- Unchecked: a 16 px box, radius 4, a 1 px `--check-line` border on `--panel`. No glow, no gradient.
- Checked: `--check-fill` (a muted accent) with a `--check-on` check mark. Indeterminate: the same fill with a dash.
- Hover: the border goes to `--ink-3` (unchecked only); nothing else moves.
- Focus: the standard focus outline, 2 px `--ui-focus`, 2 px off the box; the box itself keeps its colours.
- Disabled: dimmed to 45 %.
- The press area is at least 24 × 24 around the box (`.o-check` has a 24 px minimum).

## Contrast (measured, WCAG)

| | Graphite | Paper |
|---|---|---|
| Check mark on the fill (`--check-on` on `--check-fill`) | 5.97 : 1 | 6.10 : 1 |
| Unchecked border on `--bg` | 4.21 : 1 | 3.38 : 1 |
| Unchecked border on `--panel` | 4.02 : 1 | 3.71 : 1 |
| Unchecked border on `--panel-2` | 3.78 : 1 | 4.06 : 1 |
| Unchecked border on `--elev` (menus, popovers) | 3.12 : 1 | 4.24 : 1 |
| Fill against `--panel` | 5.47 : 1 | 4.98 : 1 |

The state never rests on colour alone: checked shows a check mark, indeterminate a dash, unchecked an empty box.

## Limits

- The 24 px minimum makes a checkbox row at least 24 px high; in a 22 px tree row the press area overflows the row by a pixel on each side.
- The ratios hold for the theme tokens above; a custom theme that changes `--panel` or `--elev` must check them again.
