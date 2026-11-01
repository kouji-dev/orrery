# Binding fixtures

The contract for the binders of [decision 0092](../../../docs/decisions/0092-components-are-structures-bound-to-data.md):
a structure plus data gives one bound tree. There are two binders, and both must pass every
file here, byte for byte:

- Rust: `harness/core/crates/orrery-bind` (the host, ratatui). Its test
  `tests/conformance.rs` reads every `*.json` in this folder.
- TypeScript (Ink, the web shell): the same crate compiled to WebAssembly as `@getorrery/bind` (decision 0095); its test runs every fixture here against that build.

A change to binding behaviour changes a fixture here first, then both binders.

## A fixture

```json
{
  "name": "each-nodes",
  "about": "one line: what it proves",
  "structure": { "type": "column", "children": { "$data": "/runs", "each": { "type": "text", "value": "${/name}" } } },
  "data": { "runs": [{ "name": "build" }] },
  "now": 0,
  "schema": { "...": "optional: fill its defaults into data first" },
  "bound": { "type": "column", "children": [{ "type": "text", "value": "build" }] }
}
```

- `now`: epoch ms the binder is given, for `format: "relative"`.
- `schema`: when present, apply its JSON Schema `default`s to `data` before binding.
- `bound`: the expected tree, compared as JSON values (key order does not matter). `null`
  means the root's `visible` was false. Every non-null `bound` must also be a typed catalog
  node (`orrery_proto::catalog::Node` in Rust): a prop has its catalog type, so a number goes
  through `format` or `${…}` into a string prop, and a kv `value` is a string.
- `text` (optional): the text form of the bound node (decision 0086): the lines a headless
  client prints. `""` when the root is hidden. Rust checks it, and so does the WebAssembly build.
- `error` instead of `bound`: `{ "path": "<JSON Pointer into the structure>" }`. Binding must
  fail there. Messages are not compared; they must say the fix.

## Rules both binders follow

- The structure is checked before any data is read, so a malformed binding fails the same
  way whatever the data. Catalog membership is a separate check, not part of `bind`.
- Nodes sit at the root, in `children`, in `fallback`, and in a `tabs` node's `tabs[].children`.
  A node list is a literal array or `{"$data", "each": <node>}`; never raw `$data`.
- `visible` is a condition; a node whose `visible` is false is dropped, and the key never
  reaches the output.
- A bare `{"$data"}` used as a condition, or with `then`/`else` and no op, tests truthiness:
  false for `null`, `false`, `0`, `""`, `[]`, `{}`.
- `eq`/`ne`/`in` compare numbers by value (`1` equals `1.0`); `gt ge lt le` compare two numbers
  or two strings, and any other pair is false. Several ops in one object must all hold.
- `each` over `null` or a missing value gives `[]`; over another non-array it fails at the
  binding's path.
- Rounding is `floor(x + 0.5)` on a double (`percent`, `bytes`, `duration`), never banker's
  rounding or `toFixed`.
- Stringifying: strings raw, `null` empty, whole numbers without `.0`.

## Limits

- Fixtures keep floats between 1e-6 and 1e21: JavaScript prints exponent form outside that,
  Rust does not.
- Interpolating an object or array prints compact JSON, whose key order may differ between
  binders; no fixture does it, and a structure should not.
- String order in `gt`/`lt` is by UTF-8 bytes in Rust and UTF-16 units in JS; they differ only
  above U+FFFF. No fixture compares such strings.
- One error per error fixture: when a structure has several faults, which one is reported
  first depends on key order.
- `date` is UTC only; there is no time-zone input.
- The typed check is on the bound tree only. A wrong prop reports its node's path, not the
  prop's, because serde buffers flattened and tagged nodes (Rust); the message names the
  type problem.
- `text` fixtures are few (five): the text form of every node kind is covered by the
  `text_form` unit tests in `orrery-proto`, not here.
