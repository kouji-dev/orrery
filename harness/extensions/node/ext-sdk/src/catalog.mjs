// Build an A2UI surface over our catalog in code (decisions 0122, 0123),
// instead of writing its JSON by hand. `c(id, "Text", props)` is one
// component; `surface({ id, components, data, place, title })` is the
// `createSurface` message for `ctx.ui.a2ui`. Values are literals or
// expressions (`path`, `call`, `text`); the host checks names and props
// against the catalog and names the JSON path.

export const CATALOG_ID = "https://getorrery.dev/a2ui/catalog/v1.json";

/** Our catalog's 33 components (decision 0123 §3). */
export const COMPONENTS = Object.freeze([
  "Row", "Column", "Card", "Tabs", "Collapsible", "Divider", "Show",
  "Text", "Heading", "Link", "Badge", "Callout", "KeyValue", "Code", "Markdown",
  "Table", "List", "Tree", "Stream", "Chart", "Stat", "Task",
  "Button", "TextField", "CheckBox", "ChoicePicker", "Question", "Progress",
  "Image", "Raster", "Files", "Diff", "Command",
]);

/** `{"@path": p}`: a value from the data model (relative inside a template). */
export const path = (p) => ({ "@path": p });

/** `{"@call": f, "args": args}`: one of the catalog's functions. */
export const call = (f, args = {}) => ({ "@call": f, args });

/** Text with values in it: `formatString` over `t`. */
export const text = (t) => call("formatString", { value: t });

/** One component: its id, its catalog name, its props. */
export function c(id, component, props = {}) {
  if (!COMPONENTS.includes(component)) {
    throw new TypeError(`\`${component}\` is not in our catalog: use one of ${COMPONENTS.join(", ")}`);
  }
  return { id: String(id), component, ...props };
}

/** A press: `{event: {name, context}}`. */
export const event = (name, context = {}) => ({ event: { name, context } });

/** `createSurface` for `ui.a2ui`. */
export function surface({ id, components, data, place, title }) {
  const ours = { ...(place ? { place } : {}), ...(title ? { title } : {}) };
  const meta = place || title ? { metadata: { extensions: { dev_getorrery: ours } } } : {};
  return {
    version: "1.0",
    createSurface: { surfaceId: String(id), catalogId: CATALOG_ID, components, ...(data ? { dataModel: data } : {}), ...meta },
  };
}

/** `updateDataModel`: `value` at `pointer` (`/` for the whole) of surface `id`. */
export const set = (id, pointer, value) => ({ version: "1.0", updateDataModel: { surfaceId: String(id), path: pointer, value } });

/** `updateComponents`: these replace the ones with their ids. */
export const update = (id, components) => ({ version: "1.0", updateComponents: { surfaceId: String(id), components } });

/** `deleteSurface`. */
export const remove = (id) => ({ version: "1.0", deleteSurface: { surfaceId: String(id) } });

/** The builder, as one object. */
export const a2ui = Object.freeze({ c, path, call, text, event, surface, set, update, remove, CATALOG_ID, COMPONENTS });
