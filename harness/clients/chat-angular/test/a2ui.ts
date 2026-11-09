/**
 * A bound-node literal (what the chat draws) written as the A2UI surface that
 * binds to it (decision 0122), so the specs keep describing what is drawn
 * while the chat goes the real way: A2UI → `@getorrery/bind` → the node.
 * The same mapping `harness/clients/conformance` was converted with.
 */

export const CATALOG = "https://getorrery.dev/a2ui/catalog/v1.json";

const NAME: Record<string, string> = {
  row: "Row", column: "Column", box: "Card", tabs: "Tabs", collapsible: "Collapsible", divider: "Divider",
  text: "Text", heading: "Heading", link: "Link", badge: "Badge", callout: "Callout", kv: "KeyValue",
  code: "Code", markdown: "Markdown", table: "Table", list: "List", tree: "Tree", stream: "Stream",
  chart: "Chart", stat: "Stat", task: "Task", button: "Button", question: "Question", progress: "Progress",
  image: "Image", raster: "Raster", files: "Files", diff: "Diff", command: "Command",
};

type J = Record<string, unknown>;

/** `{$data: "/x"}` → `{"@path": "/x"}`; `${/x}` text → `formatString`. */
function val(v: unknown): unknown {
  if (typeof v === "string") return v.includes("${") ? { "@call": "formatString", args: { value: v } } : v;
  if (Array.isArray(v)) return v.map(val);
  if (v !== null && typeof v === "object") {
    const o = v as J;
    if (typeof o["$data"] === "string") return { "@path": o["$data"] };
    return Object.fromEntries(Object.entries(o).map(([k, x]) => [k, val(x)]));
  }
  return v;
}

/** The A2UI surface `{catalogId, components}` whose bound tree is `root`. */
export function a2(root: unknown): { catalogId: string; components: J[] } {
  const comps: J[] = [];
  let n = 0;
  const node = (v: J, want?: string): string => {
    const id = want ?? (typeof v["key"] === "string" ? (v["key"] as string) : `n${n}`);
    n += 1;
    const type = v["type"] as string;
    const c: J = { id };
    comps.push(c);
    if (type === "custom") {
      c["component"] = v["kind"];
      Object.assign(c, val(v["props"] ?? {}));
      if (v["fallback"]) c["metadata"] = { extensions: { dev_getorrery: { fallback: node(v["fallback"] as J) } } };
      return id;
    }
    c["component"] = NAME[type] ?? type;
    for (const [k, x] of Object.entries(v)) {
      if (k === "type" || k === "key") continue;
      if (k === "children") c["children"] = (x as J[]).map((ch) => node(ch));
      else if (k === "tabs") c["tabs"] = (x as J[]).map((t) => ({ title: t["label"], child: node({ type: "column", children: t["children"] ?? [] }) }));
      else if (type === "button" && k === "label") {
        c["child"] = node({ type: "text", value: x }, `${id}_label`);
      } else if (k === "action" || k === "rowAction") c[k] = { event: { name: x } };
      else if (type === "button" && k === "tone") c["variant"] = x;
      else if ((type === "text" || type === "markdown") && k === "value") c["text"] = val(x);
      else if (type === "stream" && k === "id") c["channel"] = x;
      else c[k] = val(x);
    }
    return id;
  };
  node(root as J, "root");
  comps.sort((a, b) => Number(a["id"] !== "root") - Number(b["id"] !== "root"));
  return { catalogId: CATALOG, components: comps };
}

/** What a press on component `id` sends as its `value` (decision 0122 §4). */
export const pressed = (id: string, context: J = {}) => ({ sourceComponentId: id, context });
