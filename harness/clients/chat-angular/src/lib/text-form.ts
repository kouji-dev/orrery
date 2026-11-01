/**
 * The text form of a surface (decision 0086), line for line the Rust
 * `orrery_proto::surface::text_form`: what a client draws where nothing else
 * can be. A chart gives its values; a raster and an image, `alt`.
 *
 * And the fallback order every client follows for a placed surface:
 * native → the sender's stored fallback → the text form.
 */

import type { Placed, Surface, SurfaceKind } from "@getorrery/protocol";

/** The kinds this client draws itself. A `custom` is never one: no renderers load here. */
export const NATIVE_KINDS: ReadonlySet<string> = new Set([
  "text", "markdown", "table", "tree", "diff", "progress", "stream", "task", "question", "form", "stack",
  "chart", "raster", "image",
]);

/** A payload as `key value` lines, keys sorted (Rust `props_text`). */
export function propsText(props: unknown): string {
  if (props === null || props === undefined) return "";
  if (typeof props !== "object" || Array.isArray(props)) return JSON.stringify(props);
  const map = props as Record<string, unknown>;
  return Object.keys(map)
    .sort()
    .map((k) => `${k} ${typeof map[k] === "string" ? map[k] : JSON.stringify(map[k])}`)
    .join("\n");
}

type K<T extends string> = Extract<SurfaceKind, { t: T }>;

/** `Done`, `Running`: Rust's `{:?}` of a task status. */
const debugName = (s: string): string => s.charAt(0).toUpperCase() + s.slice(1);

export function textForm(surface: Pick<Surface, "kind">): string {
  const k = surface.kind;
  switch (k.t) {
    case "text":
    case "markdown":
      return (k as K<"text">).value;
    case "table": {
      const t = k as K<"table">;
      return [t.columns.join(" | "), ...(t.rows ?? []).map((r) => r.map((c) => c.text).join(" | "))].join("\n");
    }
    case "tree":
      return ((k as K<"tree">).nodes ?? []).map((n) => n.label).join("\n");
    case "diff": {
      const d = k as K<"diff">;
      return `${d.path} (${(d.hunks ?? []).length} hunks)`;
    }
    case "progress": {
      const p = k as K<"progress">;
      return p.done != null && p.total != null ? `${p.label} ${p.done}/${p.total}` : p.label;
    }
    case "stream":
      return `<stream ${(k as K<"stream">).id}>`;
    case "task":
      return ((k as K<"task">).items ?? []).map((i) => `[${debugName(i.status)}] ${i.label}`).join("\n");
    case "question": {
      const q = k as K<"question">;
      return `${q.prompt} [${(q.choices ?? []).map((c) => c.label).join(", ")}]`;
    }
    case "form": {
      const f = k as K<"form">;
      return `${(f.fields ?? []).length} fields, submit \`${f.submit}\``;
    }
    case "stack": {
      const s = k as K<"stack">;
      let out = s.title ?? "";
      for (const c of s.children ?? []) {
        if (out !== "") out += "\n";
        out += textForm(c);
      }
      return out;
    }
    case "custom": {
      const c = k as K<"custom">;
      return c.fallback ? textForm(c.fallback) : propsText(c.payload);
    }
    case "chart": {
      const c = k as K<"chart">;
      const unit = c.unit ?? "";
      const labels = c.labels ?? [];
      const out = c.title != null ? [c.title] : [];
      for (const s of c.series) {
        const values = (s.values ?? []).map((v, i) => (labels[i] !== undefined ? `${labels[i]} ${v}${unit}` : `${v}${unit}`));
        out.push(`${s.label}: ${values.join(", ")}`);
      }
      return out.join("\n");
    }
    case "raster":
    case "image":
      return (k as K<"image">).alt;
    default: {
      // A kind newer than this client: its fields, as a custom's payload reads.
      const { t: _t, ...rest } = k as { t: string } & Record<string, unknown>;
      return propsText(rest);
    }
  }
}

/** What to draw for a placed surface: a surface this client draws, or text. */
export type PlacedView = { surface: Surface; text?: undefined } | { surface?: undefined; text: string };

/**
 * The fallback order (decision 0086): the surface itself when this client
 * draws its kind; a custom's own fallback; the placement's stored fallback;
 * else the text form.
 */
export function placedView(surface: Surface, placed?: Pick<Placed, "fallback"> | null): PlacedView {
  const t = surface.kind.t;
  if (NATIVE_KINDS.has(t)) return { surface };
  const own = t === "custom" ? (surface.kind as K<"custom">).fallback : null;
  const fb = own ?? placed?.fallback ?? null;
  if (fb && NATIVE_KINDS.has(fb.kind.t)) return { surface: fb };
  return { text: textForm(surface) };
}
