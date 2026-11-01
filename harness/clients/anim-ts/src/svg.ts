import type { AnimDef, AnimTheme } from "@getorrery/protocol";

/** The theme `name` names, else the definition's first. */
export function themeOf(def: AnimDef, name: string): { name: string; theme: AnimTheme } {
  const hit = def.themes[name];
  if (hit) return { name, theme: hit };
  const first = Object.keys(def.themes)[0]!;
  return { name: first, theme: def.themes[first]! };
}

/** The state `state` names, else `idle`, else the definition's first. */
export function stateOf(def: AnimDef, state: string): string {
  if (state in def.states) return state;
  if ("idle" in def.states) return "idle";
  return Object.keys(def.states)[0] ?? state;
}

/** The slot values for a size in CSS px: the first entry whose `below` exceeds it, else the last. */
function sizeStatics(def: AnimDef, px: number): Record<string, string> {
  const sizes = def.sizes ?? [];
  const hit = sizes.find((s) => s.below != null && px < s.below) ?? sizes[sizes.length - 1];
  return hit?.statics ?? {};
}

/**
 * One frame of the definition as an SVG string: the template with every
 * `{{name}}` replaced by the frame's value for that slot, else the size's, else
 * the theme's. `px` is the size it will be drawn at (the smaller side, in
 * pixels) and picks the size entry; the default is "large". An unknown theme or
 * state falls back (first theme, `idle`); the frame wraps.
 */
export function svgFor(def: AnimDef, theme: string, state: string, frame: number, px = Number.POSITIVE_INFINITY): string {
  const t = themeOf(def, theme).theme;
  const frames = t.frames[stateOf(def, state)] ?? [];
  const row = frames.length > 0 ? frames[((frame % frames.length) + frames.length) % frames.length]! : [];
  const bySlot = new Map(def.slots.map((s, i) => [s, row[i] ?? ""]));
  const size = sizeStatics(def, px);
  return def.template.replace(/\{\{([^}]*)\}\}/g, (_, name: string) => bySlot.get(name) ?? size[name] ?? t.statics[name] ?? "");
}
