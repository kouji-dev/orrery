# Binding fixtures

The contract for the binder of [decision 0122](../../../docs/decisions/0122-a2ui-is-the-ui-format.md):
an A2UI surface (its `catalogId` and `components`) plus its data model gives one bound tree.
There is one binder, run two ways, and both must pass every file here:

- Rust: `harness/core/crates/orrery-bind` (the host, ratatui). Its test
  `tests/conformance.rs` reads every `*.json` in this folder.
- TypeScript (Ink, the web shell): the same crate compiled to WebAssembly as `@getorrery/bind`
  (decision 0095); its test runs every fixture here against that build.

A change to binding behaviour changes a fixture here first, then the binder.

## A fixture

```json
{
  "name": "text-path",
  "about": "one line: what it proves",
  "structure": { "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json", "components": [
    { "id": "root", "component": "Text", "text": { "@path": "/run/name" } } ] },
  "data": { "run": { "name": "build" } },
  "now": 0,
  "bound": { "type": "text", "key": "root", "value": "build" }
}
```

- `now`: epoch ms the binder is given, for `formatRelative`.
- `bound`: the expected tree, compared as JSON values (key order does not matter). `null`
  means the root is a hidden `Show`. Every non-null `bound` must also be a typed catalog
  node (`orrery_proto::catalog::Node`): a prop has its type, so a number goes through
  `formatNumber` or `formatString` into a text prop.
- `text` (optional): the text form of the bound node (decision 0086). `""` when the root is
  hidden.
- `press` (optional): `{handle, value, pressed}`. Resolving the press of `handle` (what the
  bound tree carries in `action`) with `value` gives `pressed`: `{name, sourceComponentId,
  context}`.
- `error` instead of `bound`: `{ "path": "<JSON Pointer into the structure>" }`. Binding must
  fail there. Messages are not compared; they must say the fix.

## Rules the binder follows

- The structure is checked before any data is read (ids, `root`, children, the catalog,
  expressions, functions), so a malformed surface fails the same way whatever the data.
- The bound tree uses the clients' kinds (`box` for `Card`, `kv` for `KeyValue`); every node
  carries `key`: its component id, or `id@<item pointer>` inside a template. An action is
  that same handle.
- A plain string is literal; only `formatString` places `${…}`, and `\${` is a literal `${`.
- A template (`children: {componentId, path}`, or a value `{path, template}`) over `null` or a
  missing value gives nothing; over another non-list it fails at the template's path.
- Truthiness: false for `null`, `false`, `0`, `""`, `[]`, `{}`.
- `eq`/`ne`/`in` compare numbers by value (`1` equals `1.0`); `gt ge lt le` compare two numbers
  or two strings, and any other pair is false.
- Rounding is `floor(x + 0.5)` on a double (`formatPercent`, `formatBytes`, `formatDuration`).
- Stringifying: strings raw, `null` empty, whole numbers without `.0`.

## Limits

- Fixtures keep floats between 1e-6 and 1e21: JavaScript prints exponent form outside that,
  Rust does not.
- Placing an object or array in text prints compact JSON, whose key order may differ; no
  fixture does it, and a surface should not.
- One error per error fixture: when a surface has several faults, which one is reported first
  depends on the order of the components.
- `formatDate` is UTC only; there is no time-zone input.
- The typed check is on the bound tree only. A wrong prop reports its node's path, not the
  prop's, because serde buffers tagged nodes; the message names the type problem.
- Generated once from the old `orrery/1` set by a one-off script (plan 50 step 2); edit the
  files by hand from here on.
