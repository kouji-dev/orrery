/**
 * The custom-renderer registry.
 *
 * The one thing this client can do that the ratatui one will not: draw an
 * extension's `custom` surface with the extension's own React component.
 *
 * ```ts
 * registerRenderer("buildgraph.flamegraph", Flamegraph);
 * ```
 *
 * Phase 4 scope is this registry and the fallback path: a `custom` surface
 * whose kind nobody registered draws its `fallback` subtree, so a missing or
 * refused renderer degrades rather than blanks.
 *
 * # Why a third party's bundle still does not load here
 *
 * Plan 15 landed `orrery-registry` — ed25519 signature verification, a keyring
 * with rotation, and the `install`/`remove` verbs — and `Aspect.Render` exists
 * in `orrery-proto`, so the grant this would run under is real. Two things
 * between that and `import()`ing a stranger's component are still genuinely
 * missing, and neither is work this file can do:
 *
 * 1. **The client has no filesystem contract with the kernel.** Everything this
 *    process gets arrives over `--endpoint` / `$ORRERY_ENDPOINT` as AG-UI
 *    frames — deliberately, because that is the whole contract a third-party
 *    client implements. No frame announces "extension X holds `render` and its
 *    renderer entry is at <path>"; `AguiEvent.Custom` carries a name and a
 *    value and nothing about where code lives. Reaching into
 *    `~/.orrery/extensions/` instead would make this client's contract the
 *    filesystem, which is the contract the endpoint replaced.
 * 2. **Verification would have to happen twice.** `orrery-registry` verifies
 *    with `ring` at install time and writes no receipt beside the unpacked
 *    bundle — `orrery.toml` is the only file it puts there. A loader in this
 *    process therefore has nothing to trust, and re-implementing ed25519 in TS
 *    would make the same trust decision in a second place, which is precisely
 *    what a single signed index exists to prevent.
 *
 * A third, smaller one: `import()` in this process hands the module the
 * client's own Node privileges, so a denied `render` grant would be
 * unenforceable rather than merely degraded.
 *
 * The unblocking change is a host-side one — an install receipt plus a frame
 * (or an endpoint method) that names the verified renderer bundles this session
 * may load. Until that exists, `registerRenderer` is how a renderer gets in:
 * an embedder that compiles the component in has already made the trust
 * decision itself.
 */

import { EventEmitter } from "node:events";

import { type Line, from, t } from "@getorrery/cells";
import { Box, render } from "ink";
import { type ComponentType, createElement } from "react";

/** What a custom renderer is handed. */
export interface CustomProps {
  /** `<ext>.<name>`, so two extensions cannot claim one renderer. */
  kind: string;
  /** The node's `props` (a surface's `payload`): what the component draws from. */
  props: Record<string, unknown>;
  /** The same object as `props`, under the surface's name for it. */
  payload: Record<string, unknown>;
  /** The column budget. */
  width: number;
  /** Where an answer goes, if the renderer collects one. */
  onIntent?: (surface: string, value: unknown) => void;
  /** The surface's id, when it has one. */
  id?: string | null;
}

/** A registered renderer. */
export type CustomRenderer = ComponentType<CustomProps>;

const RENDERERS = new Map<string, CustomRenderer>();

/** Register a renderer for one `custom` kind. Last registration wins. */
export function registerRenderer(kind: string, renderer: CustomRenderer): void {
  RENDERERS.set(kind, renderer);
}

/** The renderer for a kind, if anyone registered one. */
export function rendererFor(kind: string): CustomRenderer | undefined {
  return RENDERERS.get(kind);
}

/** Every registered kind, for `orrery ext list` and for tests. */
export function registered(): string[] {
  return [...RENDERERS.keys()].sort();
}

/** Forget every renderer. Tests use it; nothing else should. */
export function clearRenderers(): void {
  RENDERERS.clear();
  DRAWN.clear();
  PENDING.clear();
}

/** What a component drew, by kind, width and props. */
const DRAWN = new Map<string, Line[]>();
/** Draws asked for while Ink was rendering: they land after it. */
const PENDING = new Set<string>();
/** Who to tell when a pending draw lands (the full screen, to redraw). */
const LANDED = new Set<() => void>();

/** Call `f` whenever a draw asked for during a render lands; returns the unsubscribe. */
export function onDrawn(f: () => void): () => void {
  LANDED.add(f);
  return () => {
    LANDED.delete(f);
  };
}

/**
 * The rows a registered component draws for `kind` at `width`, as cells: how
 * the full screen and the catalog (which draw rows, not React) show it, its
 * colours and styles as classes. Null when no component is registered for
 * `kind` (the fallback order applies).
 *
 * The component is rendered once by a throwaway Ink instance and its rows kept
 * (decision 0093). Outside a render that is synchronous: the full screen draws
 * once before each frame it is handed (`prewarm`), so a component is on the
 * first frame. Asked while Ink is itself rendering (a resize, a key that moves
 * a pane), the render lands right after: null (the fallback) until then, and
 * `onDrawn` listeners redraw.
 */
export function componentLines(kind: string, props: Record<string, unknown>, width: number): Line[] | null {
  const Component = RENDERERS.get(kind);
  if (!Component) return null;
  if (width < 1) return [];
  const key = `${kind}|${width}|${JSON.stringify(props)}`;
  const hit = DRAWN.get(key);
  if (hit) return hit;
  if (PENDING.has(key)) return null;
  // shortcut: a whole-cache reset bounds memory; an LRU if props churn this much.
  if (DRAWN.size > 256) DRAWN.clear();
  let ink: ReturnType<typeof render> | null = null;
  let inRender = false;
  const stdout = Object.assign(new EventEmitter(), {
    columns: width,
    rows: 1000,
    isTTY: false,
    write(s: string): boolean {
      if (DRAWN.has(key)) return true;
      DRAWN.set(key, rowsOf(s));
      if (inRender) {
        PENDING.delete(key);
        queueMicrotask(() => {
          ink?.unmount();
          for (const f of LANDED) f();
        });
      }
      return true;
    },
  });
  const tree = createElement(Box, { width, flexDirection: "column" }, createElement(Component, { kind, props, payload: props, width }));
  ink = render(tree, { stdout: stdout as unknown as NodeJS.WriteStream, debug: true, exitOnCtrlC: false, patchConsole: false });
  const drawn = DRAWN.get(key);
  if (drawn) {
    ink.unmount();
    return drawn;
  }
  // Inside a render: unmounting now would write the empty tree. Wait for it.
  inRender = true;
  PENDING.add(key);
  return null;
}

// The shared renderer draws a registered kind wherever it meets one (a thread
// surface, a stack's child), not only the full screen's panes (decision 0093).
from.setCustomDraw(componentLines);

const ROLE: Record<number, string> = { 31: "er", 32: "ok", 33: "at", 34: "ch", 35: "ac", 36: "lv", 90: "dd", 91: "er", 92: "ok", 93: "at", 94: "ch", 95: "ac", 96: "lv" };
const BASE = [0x000000, 0xcd0000, 0x00cd00, 0xcdcd00, 0x0000ee, 0xcd00cd, 0x00cdcd, 0xe5e5e5, 0x7f7f7f, 0xff0000, 0x00ff00, 0xffff00, 0x5c5cff, 0xff00ff, 0x00ffff, 0xffffff];
const hex6 = (n: number): string => n.toString(16).padStart(6, "0");
/** An xterm 256-colour index as RGB. */
function x256(i: number): number {
  if (i < 16) return BASE[i]!;
  if (i >= 232) {
    const v = 8 + (i - 232) * 10;
    return (v << 16) | (v << 8) | v;
  }
  const c = i - 16;
  const lv = (x: number): number => (x === 0 ? 0 : 55 + x * 40);
  return (lv(Math.floor(c / 36)) << 16) | (lv(Math.floor(c / 6) % 6) << 8) | lv(c % 6);
}

/**
 * Ink's output as rows of classed runs: a named colour as the theme's role
 * (red `er`, green `ok`, yellow `at`, blue `ch`, magenta `ac`, cyan `lv`, gray
 * `dd`), an RGB or 256 colour as `fg#`/`bg#` (as a raster's pixels), and bold,
 * dim, italic, underline, strikethrough, inverse. Mono drops the colours.
 */
export function rowsOf(out: string): Line[] {
  const text = out.replace(/\n+$/, "");
  if (text === "") return [];
  return text.split("\n").map((row) => {
    const line: Line = [];
    const st = { b: false, d: false, it: false, u: false, st: false, inv: false, fg: "", bg: "" };
    const cls = (): string =>
      [st.b && "b", st.d && "d", st.it && "it", st.u && "u", st.st && "st", st.inv && "inv", st.fg, st.bg].filter(Boolean).join(" ");
    // eslint-disable-next-line no-control-regex
    const parts = row.split(/\x1b\[([0-9;]*)m/);
    for (let i = 0; i < parts.length; i++) {
      if (i % 2 === 0) {
        if (parts[i] !== "") line.push(t(parts[i]!, cls()));
        continue;
      }
      const c = parts[i]!.split(";").map((x) => Number(x || 0));
      for (let j = 0; j < c.length; j++) {
        const n = c[j]!;
        if (n === 0) Object.assign(st, { b: false, d: false, it: false, u: false, st: false, inv: false, fg: "", bg: "" });
        else if (n === 1) st.b = true;
        else if (n === 2) st.d = true;
        else if (n === 3) st.it = true;
        else if (n === 4) st.u = true;
        else if (n === 7) st.inv = true;
        else if (n === 9) st.st = true;
        else if (n === 22) st.b = st.d = false;
        else if (n === 23) st.it = false;
        else if (n === 24) st.u = false;
        else if (n === 27) st.inv = false;
        else if (n === 29) st.st = false;
        else if (n === 39) st.fg = "";
        else if (n === 49) st.bg = "";
        else if (ROLE[n]) st.fg = ROLE[n]!;
        else if ((n >= 30 && n <= 37) || (n >= 90 && n <= 97)) st.fg = "";
        else if (n >= 40 && n <= 47) st.bg = `bg#${hex6(BASE[n - 40]!)}`;
        else if (n >= 100 && n <= 107) st.bg = `bg#${hex6(BASE[n - 92]!)}`;
        else if ((n === 38 || n === 48) && c[j + 1] === 5) {
          st[n === 38 ? "fg" : "bg"] = `${n === 38 ? "fg" : "bg"}#${hex6(x256(c[j + 2] ?? 0))}`;
          j += 2;
        } else if ((n === 38 || n === 48) && c[j + 1] === 2) {
          const rgb = ((c[j + 2] ?? 0) << 16) | ((c[j + 3] ?? 0) << 8) | (c[j + 4] ?? 0);
          st[n === 38 ? "fg" : "bg"] = `${n === 38 ? "fg" : "bg"}#${hex6(rgb)}`;
          j += 4;
        }
      }
    }
    // Ink pads to the width: trailing blanks are not the component's.
    const last = line[line.length - 1];
    if (last?.k === "t") {
      const trimmed = last.text.replace(/\s+$/, "");
      if (trimmed === "") line.pop();
      else line[line.length - 1] = t(trimmed, last.cls);
    }
    return line;
  });
}
