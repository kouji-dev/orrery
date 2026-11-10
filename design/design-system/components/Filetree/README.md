`<ds-filetree>` A file tree or the changes list, with keyboard navigation.

## Attributes, content and events

- `<ds-filetree>`: attributes `files`, `selected`, `flat`, `label`, `mode`, `heading`, `nohead`; slots `empty`; events `ds-change`, `ds-select`.

## Usage

- Use for paths with git state; status letters take `--vcs-*` (A added, M modified, D deleted, R renamed).
- Pass `files` as JSON; use `mode` for the changes list with Tree / Flat.
- Rows are `--tree-row-h`.
