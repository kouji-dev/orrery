`<ds-button>` Runs an action: default, outline, ghost and the other variants, sizes, icons, loading and pressed.

## Attributes, content and events

- `<ds-button>`: attributes `variant`, `size`, `icon`, `icon-end`, `disabled`, `loading`, `pressed`, `type`, `label`, `block`; slots `default`; events none.

## Usage

- Set the main action of a view to `variant="default"` (`--ui-fill`, text `--ui-on-fill`); one per view.
- Use `outline` (`--hair`, `--ink-2`) or `ghost` (hover `--panel-3`) for the rest, `destructive` for removal.
- Give an icon-only button a `label`.
- Never style a link as a button; navigation is an `<a>` in `--ui-link`.
