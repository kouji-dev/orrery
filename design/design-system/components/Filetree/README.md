`<ds-filetree>` A file tree, which is also the changes list: one row design, with keyboard navigation.

## Attributes, content and events

- `<ds-filetree>`: attributes `files`, `selected`, `flat`, `label`, `mode`, `heading`, `nohead`; slots `empty`; events `ds-change`, `ds-select`.

## Usage

- Use for paths with git state; status letters take `--vcs-*` (A added, M modified, D deleted, R renamed).
- Pass `files` as JSON: `[{path, status, add, del, from}]`.
- One row everywhere: chevron, folder or file icon, the name in `--font-ui` coloured by its status, `+N −N`, the status letter. Rows are `--tree-row-h`.
- `mode="tree"` or `mode="flat"` adds the changes head (`heading · N`, the totals, Tree / Flat). A flat row is the file's name, then its folder.
- `nohead` drops the head when the host draws the title and the switch itself.

## Limits

- `orr-filetree` (`@getorrery/ui`: Cloud web, the chat, the ADE) draws the same row. An app on an earlier `@getorrery/ui` still shows the previous rows (a state badge before the name, folder totals) until it takes the new version.
- Folder rows carry no totals and no state: only files do.
- With a `mode`, a file with no `status` counts as modified; give `status: ""` to list a file that did not change.
- Zero counts are not drawn: a deleted file shows `−N` only.
- An arrow in a renamed file's name (`a → b`) paints in a system face: the hosted Inter has no arrow glyph.
- `render()` rebuilds the rows: the list keeps its focus and its focused row, not its scroll position inside a long folder.
