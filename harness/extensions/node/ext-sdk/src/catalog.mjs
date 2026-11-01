// Build a structure over the catalog `orrery/1` in code (decisions 0092,
// 0094): `catalog.<id>(props)` gives `{type: "<id>", ...props}`, plain JSON
// for `ui.show({structure})`. The types in types/index.d.ts make a wrong id
// or prop a type error; values are the host's to check, naming the path.

const IDS = [
  "row", "column", "box", "tabs", "collapsible", "divider", "text", "heading", "link", "badge",
  "callout", "kv", "code", "markdown", "table", "list", "tree", "stream", "chart", "stat", "task",
  "button", "form", "textarea", "question", "progress", "image", "raster", "files", "diff",
  "command", "custom",
];

// `c.text("${/x}")`: the prop a lone string or binding fills, per id.
const PRIMARY = { text: "value", heading: "text", badge: "text", markdown: "value", divider: "label", code: "code" };
const HOLDS_NODES = new Set(["row", "column", "box", "collapsible"]);

const isBinding = (v) => v !== null && typeof v === "object" && !Array.isArray(v) && ("$data" in v || "all" in v || "any" in v);

function build(type, first, second) {
  if (HOLDS_NODES.has(type) && (Array.isArray(first) || isBinding(first))) return { type, children: first };
  if (type in PRIMARY && (typeof first === "string" || isBinding(first))) {
    return { type, [PRIMARY[type]]: first, ...second };
  }
  const node = { type, ...first };
  if (second !== undefined) node.children = second;
  return node;
}

/** One builder per catalog id. */
export const catalog = Object.freeze(Object.fromEntries(IDS.map((id) => [id, (a, b) => build(id, a, b)])));

const op = (name) => (pointer, value) => ({ $data: pointer, [name]: value });
const combine = (name) => (...conditions) => ({ [name]: conditions });

/** Bindings (decision 0092 §2): values read from the data; no code runs. */
export const bind = Object.freeze({
  data: (pointer, options) => ({ $data: pointer, ...options }),
  // `${/ptr}` is already a binding in any string; this only names the intent.
  fmt: (template) => template,
  each: (pointer, template) => ({ $data: pointer, each: typeof template === "function" ? template(bind) : template }),
  when(condition, then, otherwise) {
    const base = typeof condition === "boolean" ? { all: [condition] } : condition;
    return otherwise === undefined ? { ...base, then } : { ...base, then, else: otherwise };
  },
  eq: op("eq"),
  ne: op("ne"),
  gt: op("gt"),
  ge: op("ge"),
  lt: op("lt"),
  le: op("le"),
  in: op("in"),
  empty: (pointer, is = true) => ({ $data: pointer, empty: is }),
  all: combine("all"),
  any: combine("any"),
});
