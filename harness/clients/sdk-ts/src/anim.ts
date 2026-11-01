/**
 * Animation definitions (decision 0043, plan 38).
 *
 * The host sends each one once, at attach, as the AG-UI `CUSTOM` event
 * `orrery.ui.anim` at `seq` 0 (outside the session's order, which starts at 1).
 * `SurfaceStore` keeps them by id; a drawer (`@getorrery/anim`) draws any of them.
 * The type is generated from `orrery-proto`; this file adds the name and a
 * parser that fails loudly, naming the field.
 */

import type { AnimDef } from "@getorrery/protocol";

export type {
  AnimDef,
  AnimGlyphs,
  AnimPixel,
  AnimPixelState,
  AnimSize,
  AnimState,
  AnimTheme,
} from "@getorrery/protocol";

/** The `Custom` name an animation definition rides under. */
export const ANIM = "orrery.ui.anim";

/** The `seq` of a frame outside the session's order: the definition, at attach. */
export const OUT_OF_ORDER = 0;

/**
 * A definition from the wire.
 *
 * Throws an `Error` naming the field that is wrong and what it must match:
 * every state has its frames in every theme, each as wide as `slots`, and the
 * template names no slot it lacks. A drawer catches it and uses its glyphs.
 */
export function parseAnim(value: unknown): AnimDef {
  const def = value as Partial<AnimDef> | null;
  if (def === null || typeof def !== "object") throw new Error("anim: not an object");
  const need = (field: string, ok: boolean): void => {
    if (!ok) throw new Error(`anim \`${String(def.id ?? "?")}\`: \`${field}\` is missing or the wrong type`);
  };
  need("id", typeof def.id === "string" && def.id !== "");
  need("viewBox", Array.isArray(def.viewBox) && def.viewBox.length === 4);
  need("template", typeof def.template === "string");
  need("slots", Array.isArray(def.slots));
  need("themes", typeof def.themes === "object" && def.themes !== null);
  need("states", typeof def.states === "object" && def.states !== null);
  const d = def as AnimDef;
  const id = d.id;
  if (Object.keys(d.themes).length === 0) {
    throw new Error(`anim \`${id}\`: \`themes\` is empty; give it at least \`graphite\``);
  }
  for (const [state, spec] of Object.entries(d.states)) {
    for (const [theme, t] of Object.entries(d.themes)) {
      const frames = t.frames?.[state];
      if (!frames) {
        throw new Error(
          `anim \`${id}\`: \`themes.${theme}.frames.${state}\` is missing; \`states.${state}\` needs its frames in every theme`,
        );
      }
      if (frames.length !== spec.frames) {
        throw new Error(
          `anim \`${id}\`: \`themes.${theme}.frames.${state}\` has ${frames.length} frames but \`states.${state}.frames\` says ${spec.frames}`,
        );
      }
      const at = frames.findIndex((f) => f.length !== d.slots.length);
      if (at >= 0) {
        throw new Error(
          `anim \`${id}\`: \`themes.${theme}.frames.${state}[${at}]\` has ${frames[at]!.length} values but \`slots\` has ${d.slots.length}`,
        );
      }
    }
    if (spec.loopFrom != null && spec.loopFrom >= spec.frames) {
      throw new Error(`anim \`${id}\`: \`states.${state}.loopFrom\` is past its last frame`);
    }
  }
  for (const m of d.template.matchAll(/\{\{([^}]*)\}\}/g)) {
    const name = m[1]!;
    const known =
      d.slots.includes(name) ||
      Object.values(d.themes).every((t) => name in (t.statics ?? {})) ||
      ((d.sizes?.length ?? 0) > 0 && d.sizes!.every((s) => name in s.statics));
    if (!known) {
      throw new Error(
        `anim \`${id}\`: \`template\` names \`{{${name}}}\`, which is in no \`slots\`, theme \`statics\` or size \`statics\``,
      );
    }
  }
  return d;
}
