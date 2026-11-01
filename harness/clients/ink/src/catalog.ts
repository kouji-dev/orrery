/**
 * The catalog `orrery/1` drawn in Ink (plan 42 W4.1, rows 1–30): the port of
 * `orrery-cells`' `catalog.rs`, row for row — the same glyphs, widths, reflow,
 * overflow and keys, held to the ratatui snapshots by `test/catalog.test.tsx`.
 *
 * A `component` node names a structure (`/ui/components/<name>`) and its data
 * (`/data/<owner>/<id>`); {@link bound} binds them with `@getorrery/bind` and
 * {@link draw} draws the bound tree. What stays in this client ({@link View}):
 * the focused control, the selected tab, open or closed, a cursor, what is
 * typed and not sent — keyed by the node's `key`, else its JSON path. Never
 * sent: only a committed action leaves, as `ui.intent {node, action, value}`.
 *
 * Limits (as `catalog.rs`'s):
 * - A `column`'s `wrap` is ignored; `maxRows` counts rows, not children.
 * - A focused `link` sends `open` with its href; the host opens it.
 * - Typing (a `textarea`, a form's text or number field, a free `question`)
 *   is an inner mode: Esc leaves it first, then is the host's. The caret is
 *   always at the end.
 * - A form's `pattern` is checked on submit against the whole value by
 *   `@getorrery/bind`'s `matchPattern` (Rust `regex` syntax, as ratatui); one that
 *   does not compile shows its fix under the field. `required` is checked too.
 * - A table row's `key` is what `rowAction` sends; a row without one sends its index.
 * - `align: center` draws left; `priority` drops the lowest first, then the rightmost.
 * - A `stream`'s timestamp is `HH:MM:SS` in the local zone (`TZ`); lines are
 *   cut, never wrapped.
 * - A `stat` change leads with `▲`/`▼` from its sign; one with no non-zero
 *   digit has none.
 * - A `row` without `wrap` or `weight` that overflows: one-row children keep
 *   their widths and the row ends in `…` at the edge; taller ones are squeezed.
 * - An `image` is a picture where the terminal shows its type (`picture.ts`,
 *   as ratatui: Kitty PNG, iTerm2 any), else its title and alt.
 * - A `custom` is drawn by the component registered for its kind
 *   (`createClient`, decision 0093) as plain text, else by its fallback, else
 *   its props as text. A drawn one takes no focus: its fallback's controls are
 *   not on screen.
 */

import { type Line, el, flow, flowItems, from, g, hfit, keys, len, lr, open, pad, para, plain, ps, pr, rule, sel, soft, sp, spin, t, tr, trL, boxed, segWidth, type BoxKind, type Item } from "@getorrery/cells";
import { BindError, type Json, bindChecked, matchPattern, textForm } from "@getorrery/bind";
import type { CatalogNode, FormField, Status, TreeNode, UiDoc } from "@getorrery/protocol";

import { imageLines } from "./picture.js";
import { componentLines as drawnBy, rendererFor } from "./registry.js";

/** A bound catalog node. */
export type Node = CatalogNode;

/** One component's local state. */
export interface View {
  /** The control with the keys while the component has focus. */
  focus?: string | null;
  /** A `tabs`' selected tab, by tab key. */
  tabs?: Record<string, string>;
  /** A `collapsible`'s open, once a person toggled it. */
  open?: Record<string, boolean>;
  /** A `list`'s, `table`'s, `tree`'s, `files`', `question`'s or `form`'s cursor, by index. */
  cursor?: Record<string, number>;
  /** What was typed or chosen and not sent: a `textarea`'s text, a form field's (`<form>/<name>`), a multi `question`'s picks. */
  values?: Record<string, unknown>;
  /** The input being typed into (its value key): the inner mode Esc leaves. */
  typing?: string | null;
  /** What the last submit found wrong with a form field, shown under it until it is edited. */
  errors?: Record<string, string>;
}

/** An input is being typed into: the host sends characters and Esc to it rather than taking them. */
export function typing(view: View): boolean {
  return view.typing != null;
}

type Of<T extends string> = Extract<Node, { type: T }>;

// ── Binding ─────────────────────────────────────────────────────────────────

/** What a component node is, bound. */
export type Bound = { k: "waiting" } | { k: "hidden" } | { k: "refused"; why: string } | { k: "node"; node: Node };

/** Bind a component's structure (`doc.components[component]`) to its data. */
export function bound(doc: UiDoc, component: string, data: Json, nowMs = Date.now()): Bound {
  const structure = doc.components?.[component];
  if (structure === undefined) return { k: "waiting" };
  try {
    // Typed-checked, so `textForm` (the crate's, decision 0095) never meets an unchecked tree.
    const n = bindChecked(structure as Json, data, { nowMs });
    return n === null ? { k: "hidden" } : { k: "node", node: n as Node };
  } catch (e) {
    return { k: "refused", why: e instanceof BindError ? e.toString() : String(e) };
  }
}

/** The component's owner, from its name: `ci-watch.panel` is `ci-watch`'s. */
function owner(component: string): string {
  return component.split(/[.#]/)[0] ?? component;
}

/** A component node as rows (board H2-39 for its states). */
export function componentLines(b: Bound, component: string, view: View, active: boolean, w: number, m: boolean): Line[] {
  switch (b.k) {
    case "waiting":
      return [[spin("lv"), t(` ${owner(component)} loading`, "d")]];
    case "hidden":
      return [];
    case "refused":
      return [
        ...el.errLines(`${component} refused · ${b.why}`, w, m),
        ...para([sp(2)], `Nothing of it is drawn. Tell its author, or /ext disable ${owner(component)}.`, w, "d"),
      ];
    case "node":
      return draw(b.node, view, active, w, m);
  }
}

// ── Handles and controls ────────────────────────────────────────────────────

function handle(n: Node, path: string): string {
  return n.key ?? (path === "" ? "/" : path);
}

function isOpen(n: Node, h: string, view: View): boolean {
  return n.type === "collapsible" ? (view.open?.[h] ?? n.open ?? false) : false;
}

function tabAt(n: Node, h: string, view: View): number {
  if (n.type !== "tabs") return 0;
  const by = (k: string | null | undefined) => {
    const i = k == null ? -1 : n.tabs.findIndex((tb) => tb.key === k);
    return i < 0 ? null : i;
  };
  return by(view.tabs?.[h]) ?? by(n.selected) ?? 0;
}

function cursorAt(n: Node, h: string, view: View): number {
  if (n.type !== "list") return 0;
  const c = view.cursor?.[h];
  if (c !== undefined && c < n.items.length) return c;
  const s = n.selected == null ? -1 : n.items.findIndex((i) => i.value === n.selected);
  if (s >= 0) return s;
  const f = n.items.findIndex((i) => !i.disabled);
  return f >= 0 ? f : 0;
}

/** The children drawn now, with their paths: a closed collapsible's are not, a `tabs`' are its selected tab's. */
function kids(n: Node, path: string, view: View): [Node, string][] {
  const each = (c: Node[] | null | undefined, base: string): [Node, string][] => (c ?? []).map((k, i) => [k, `${base}/children/${i}`]);
  switch (n.type) {
    case "row":
    case "column":
    case "box":
      return each(n.children, path);
    case "collapsible":
      return isOpen(n, handle(n, path), view) ? each(n.children, path) : [];
    case "tabs": {
      const i = tabAt(n, handle(n, path), view);
      const tb = n.tabs[i];
      return tb ? each(tb.children, `${path}/tabs/${i}`) : [];
    }
    case "custom":
      return n.fallback && !rendererFor(n.kind) ? [[n.fallback as Node, `${path}/fallback`]] : [];
    default:
      // `stack`, the legacy name, is not in the typed union.
      return (n as { type: string }).type === "stack" ? each((n as { children?: Node[] }).children, path) : [];
  }
}

function listStyle(n: Extract<Node, { type: "list" }>): string {
  return n.style ?? (n.action != null ? "select" : "bullet");
}

function focusable(n: Node): boolean {
  switch (n.type) {
    case "button":
      return !n.disabled;
    case "list":
      return listStyle(n) === "select" && n.items.some((i) => !i.disabled);
    case "collapsible":
    case "link":
    case "form":
    case "textarea":
    case "question":
      return true;
    case "tabs":
      return n.tabs.length > 1;
    case "table":
      return n.rowAction != null && (n.rows ?? []).length > 0;
    case "tree":
      return n.action != null && n.nodes.length > 0;
    case "files":
      return n.action != null && n.files.length > 0;
    default:
      return false;
  }
}

function controls(n: Node, path: string, view: View, out: [string, Node][]): void {
  if (focusable(n)) out.push([handle(n, path), n]);
  for (const [k, p] of kids(n, path, view)) controls(k, p, view, out);
}

/** The focusable controls in Tab order. */
export function controlHandles(root: Node, view: View): string[] {
  const v: [string, Node][] = [];
  controls(root, "", view, v);
  return v.map(([h]) => h);
}

// ── Keys ────────────────────────────────────────────────────────────────────

/**
 * A key inside a focused component (board H2-38). `{ch}` is a typed
 * character; `submit` is the client's submit chord (Enter while typing).
 */
export type CKey = "up" | "down" | "left" | "right" | "enter" | "space" | "tab" | "backtab" | "esc" | "backspace" | "submit" | { ch: string };

/** What a key did: moved local state, a committed action, or not this component's. */
export type Reply = { k: "moved" } | { k: "act"; action: string; value: unknown } | { k: "pass" };

const MOVED: Reply = { k: "moved" };
const PASS: Reply = { k: "pass" };

/** Focus the first control when none is focused (F6 entering the surface). */
export function enter(root: Node, view: View): void {
  const c = controlHandles(root, view);
  if (!(view.focus != null && c.includes(view.focus))) view.focus = c[0] ?? null;
}

/** Apply a key to the focused control. */
export function key(root: Node, view: View, k: CKey): Reply {
  const ctl: [string, Node][] = [];
  controls(root, "", view, ctl);
  if (ctl.length === 0) return PASS;
  const i = view.focus == null ? -1 : ctl.findIndex(([h]) => h === view.focus);
  if (i < 0) {
    view.focus = ctl[0]![0];
    return MOVED;
  }
  const [h, n] = ctl[i]!;
  const step = (back: boolean): Reply => {
    view.typing = null;
    view.focus = ctl[back ? (i + ctl.length - 1) % ctl.length : (i + 1) % ctl.length]![0];
    return MOVED;
  };
  const ch = typeof k === "object" ? k.ch : null;
  // Typing is an inner mode: it takes every key but Tab, Esc and Submit.
  const tk = view.typing;
  if (tk != null && (tk === h || tk.startsWith(`${h}/`))) {
    const cur = view.values?.[tk];
    let text = typeof cur === "string" ? cur : startText(n, h, tk, view);
    if (ch !== null) text += ch;
    else if (k === "space") text += " ";
    else if (k === "backspace") text = Array.from(text).slice(0, -1).join("");
    else if (k === "enter" && n.type === "textarea") text += "\n";
    else if (k === "enter" || k === "esc") {
      view.typing = null;
      return MOVED;
    } else if (k === "submit") return submit(n, h, view);
    else if (k === "tab" || k === "backtab") return step(k === "backtab");
    else return MOVED;
    if (view.errors) delete view.errors[tk];
    (view.values ??= {})[tk] = text;
    return MOVED;
  }
  view.typing = null;
  if (k === "tab") return step(false);
  if (k === "backtab") return step(true);
  if (k === "esc" || k === "backspace") return PASS;
  if ((n.type === "textarea" || n.type === "form" || n.type === "question") && k === "submit") return submit(n, h, view);
  if (n.type === "textarea" && (k === "enter" || ch !== null)) {
    if (ch !== null) (view.values ??= {})[h] = startText(n, h, h, view) + ch;
    view.typing = h;
    return MOVED;
  }
  if (n.type === "link" && k === "enter") return { k: "act", action: "open", value: n.href };
  const vert = k === "up" || k === "down";
  if (n.type === "table" && vert) return moveCursor(view, h, (n.rows ?? []).length, k);
  if (n.type === "files" && vert) return moveCursor(view, h, n.files.length, k);
  if (n.type === "table" && n.rowAction != null && k === "enter") {
    const rows = n.rows ?? [];
    const j = at(view, h, rows.length);
    const r = rows[j];
    // The row's key names it (decision 0092 §6); else its index.
    return { k: "act", action: n.rowAction, value: r && !Array.isArray(r) ? r.key : j };
  }
  if (n.type === "files" && n.action != null && k === "enter") {
    return { k: "act", action: n.action, value: n.files[at(view, h, n.files.length)]!.path };
  }
  if (n.type === "tree" && (vert || k === "left" || k === "right" || k === "enter")) {
    const vis: [string, TreeNode][] = [];
    treeVisible(n.nodes, "", h, view, vis);
    const [p, tn] = vis[at(view, h, vis.length)]!;
    const ok = `${h}#${p}`;
    const isOpenNow = view.open?.[ok] ?? tn.expanded ?? false;
    if (vert) return moveCursor(view, h, vis.length, k);
    if (k === "right" && !isOpenNow && (tn.children ?? []).length > 0) {
      (view.open ??= {})[ok] = true;
      return MOVED;
    }
    if (k === "left" && isOpenNow) {
      (view.open ??= {})[ok] = false;
      return MOVED;
    }
    if (k === "enter" && n.action != null) return { k: "act", action: n.action, value: tn.id ?? tn.label };
    return MOVED;
  }
  if (n.type === "question") {
    const choices = n.choices ?? [];
    if (choices.length > 0 && (vert || k === "space" || k === "enter")) {
      // The cursor starts on the default, as drawn.
      const c = (view.cursor ??= {});
      if (c[h] === undefined) c[h] = Math.max(choices.findIndex((x) => x.value === n.default), 0);
      if (vert) return moveCursor(view, h, choices.length, k);
      if (k === "space" && n.multi) {
        (view.values ??= {})[h] = toggle(view.values[h], choices[at(view, h, choices.length)]!.value);
        return MOVED;
      }
      return k === "enter" ? submit(n, h, view) : PASS;
    }
    if (choices.length === 0 && (k === "enter" || ch !== null)) {
      if (ch !== null) (view.values ??= {})[h] = ch;
      view.typing = h;
      return MOVED;
    }
  }
  if (n.type === "form") {
    const r = formKey(n.fields, h, view, k);
    if (r) return r;
    if (k === "enter") return submit(n, h, view);
    if (k === "up") return step(true);
    if (k === "down") return step(false);
    return PASS;
  }
  if (n.type === "list" && vert) {
    const a = cursorAt(n, h, view);
    let next = a;
    if (k === "up") for (let j = a - 1; j >= 0; j--) { if (!n.items[j]!.disabled) { next = j; break; } }
    else for (let j = a + 1; j < n.items.length; j++) { if (!n.items[j]!.disabled) { next = j; break; } }
    (view.cursor ??= {})[h] = next;
    return MOVED;
  }
  if (n.type === "list" && n.action != null && k === "enter") {
    const it = n.items[cursorAt(n, h, view)];
    return it && !it.disabled ? { k: "act", action: n.action, value: it.value } : MOVED;
  }
  if (n.type === "tabs" && (k === "left" || k === "right")) {
    const a = tabAt(n, h, view);
    const j = k === "left" ? Math.max(a - 1, 0) : Math.min(a + 1, n.tabs.length - 1);
    (view.tabs ??= {})[h] = n.tabs[j]!.key;
    return MOVED;
  }
  if (n.type === "collapsible" && (k === "enter" || k === "space")) {
    (view.open ??= {})[h] = !isOpen(n, h, view);
    return MOVED;
  }
  if (n.type === "button" && (k === "enter" || k === "space")) return { k: "act", action: n.action, value: null };
  if (k === "up") return step(true);
  if (k === "down") return step(false);
  return PASS;
}

/** A cursor over `n` entries, kept in range. */
function at(view: View, h: string, n: number): number {
  return Math.min(view.cursor?.[h] ?? 0, Math.max(n - 1, 0));
}

function moveCursor(view: View, h: string, n: number, k: "up" | "down"): Reply {
  const c = at(view, h, n);
  (view.cursor ??= {})[h] = k === "up" ? Math.max(c - 1, 0) : Math.min(c + 1, Math.max(n - 1, 0));
  return MOVED;
}

/** A list of picks with `v` added, or taken out. */
function toggle(picks: unknown, v: string): string[] {
  const a = Array.isArray(picks) ? (picks as string[]) : [];
  return a.includes(v) ? a.filter((x) => x !== v) : [...a, v];
}

function picked(v: unknown, value: string): boolean {
  return Array.isArray(v) && v.includes(value);
}

/** What a value key starts as before anything is typed: the node's own value. */
function startText(n: Node, h: string, tk: string, view: View): string {
  if (n.type === "textarea") return n.value ?? "";
  if (n.type === "form") {
    const f = n.fields.find((x) => `${h}/${x.name}` === tk);
    const v = f ? fieldValue(f, tk, view) : "";
    return typeof v === "string" ? v : "";
  }
  return "";
}

/** A form field's value now: what was typed or chosen, else its default. */
function fieldValue(f: FormField, fk: string, view: View): unknown {
  const v = view.values?.[fk];
  if (v !== undefined) return v;
  const d = f.default ?? null;
  if (f.kind.t === "bool") return d === "true";
  if (f.kind.t === "choice" && f.multi) return (d ?? "").split(",").map((x) => x.trim()).filter((x) => x !== "");
  return d ?? "";
}

function numText(v: number): string {
  return Number.isInteger(v) && Math.abs(v) < 1e15 ? String(Math.trunc(v)) : String(v);
}

/** A number as Rust's `str::parse::<f64>` reads it, trimmed; null when it is not one. */
function parseNum(s: unknown): number | null {
  if (typeof s !== "string" || s.trim() === "") return null;
  const x = Number(s.trim());
  return Number.isNaN(x) ? null : x;
}

/** A key on a form's field (its cursor: the field, or `fields.length` for the submit row). Null: the form's own meaning applies. */
function formKey(fields: FormField[], h: string, view: View, k: CKey): Reply | null {
  const cur = (view.cursor ??= {});
  const c = Math.min(cur[h] ?? 0, fields.length);
  if (k === "up" && c > 0) {
    cur[h] = c - 1;
    return MOVED;
  }
  if (k === "down" && c < fields.length) {
    cur[h] = c + 1;
    return MOVED;
  }
  const f = fields[c];
  if (!f) return null;
  const fk = `${h}/${f.name}`;
  const v = fieldValue(f, fk, view);
  const ch = typeof k === "object" ? k.ch : null;
  const kind = f.kind;
  const side = k === "left" || k === "right";
  let nv: unknown;
  if ((kind.t === "text" || kind.t === "secret" || kind.t === "number") && (k === "enter" || ch !== null)) {
    view.typing = fk;
    nv = ch !== null ? `${typeof v === "string" ? v : ""}${ch}` : v;
  } else if (kind.t === "number" && side) {
    const st = f.step ?? 1;
    let x = parseNum(v) ?? f.min ?? 0;
    x = k === "left" ? x - st : x + st;
    if (f.min != null) x = Math.max(x, f.min);
    if (f.max != null) x = Math.min(x, f.max);
    nv = numText(x);
  } else if (kind.t === "bool" && (k === "enter" || k === "space" || side)) {
    nv = v !== true;
  } else if (kind.t === "choice" && kind.choices.length > 0 && f.multi && side) {
    const oc = `${fk}#`;
    const o = at(view, oc, kind.choices.length);
    cur[oc] = k === "left" ? Math.max(o - 1, 0) : Math.min(o + 1, kind.choices.length - 1);
    return MOVED;
  } else if (kind.t === "choice" && kind.choices.length > 0 && f.multi && (k === "space" || k === "enter")) {
    nv = toggle(v, kind.choices[at(view, `${fk}#`, kind.choices.length)]!.value);
  } else if (kind.t === "choice" && kind.choices.length > 0 && (side || k === "enter")) {
    const n = kind.choices.length;
    const now = kind.choices.findIndex((x) => x.value === v);
    const j = now < 0 ? 0 : k === "left" ? Math.max(now - 1, 0) : k === "enter" ? (now + 1) % n : Math.min(now + 1, n - 1);
    nv = kind.choices[j]!.value;
  } else if (k === "enter") {
    // Enter on a field never submits: only on the submit row.
    return MOVED;
  } else return null;
  if (view.errors) delete view.errors[fk];
  (view.values ??= {})[fk] = nv;
  return MOVED;
}

/** What is wrong with `text` against a field's `pattern` (whole value, by `@getorrery/bind`'s `matchPattern`, as ratatui and the web shell), `null` when it matches. A pattern that does not compile shows its fix. */
function patternError(pattern: string, text: string, error: string | undefined): string | null {
  try {
    return matchPattern(pattern, text) ? null : (error ?? `must match \`${pattern}\``);
  } catch (e) {
    return e instanceof BindError ? e.message : String(e);
  }
}

/** Send what the focused input holds. A form with an empty required field, or one that misses its pattern, moves to it and sends nothing. */
function submit(n: Node, h: string, view: View): Reply {
  view.typing = null;
  if (n.type === "textarea") {
    const v = view.values?.[h];
    return { k: "act", action: n.action, value: { [n.name]: typeof v === "string" ? v : startText(n, h, h, view) } };
  }
  if (n.type === "form") {
    const errors = (view.errors ??= {});
    for (const f of n.fields) delete errors[`${h}/${f.name}`];
    const out: Record<string, unknown> = {};
    for (const [i, f] of n.fields.entries()) {
      const fk = `${h}/${f.name}`;
      let v = fieldValue(f, fk, view);
      const empty = (typeof v === "string" && v.trim() === "") || (Array.isArray(v) && v.length === 0);
      if (f.required && empty) {
        (view.cursor ??= {})[h] = i;
        return MOVED;
      }
      const why = f.pattern != null && typeof v === "string" && !empty ? patternError(f.pattern, v, f.error ?? undefined) : null;
      if (why != null) {
        errors[fk] = why;
        (view.cursor ??= {})[h] = i;
        return MOVED;
      }
      const x = f.kind.t === "number" ? parseNum(v) : null;
      if (x !== null && Number.isFinite(x)) v = Number.isInteger(x) && Math.abs(x) < 1e15 ? Math.trunc(x) : x;
      out[f.name] = v;
    }
    return { k: "act", action: n.action ?? "submit", value: out };
  }
  if (n.type === "question") {
    const choices = n.choices ?? [];
    const v = view.values?.[h];
    const value = choices.length === 0 ? (v ?? "") : n.multi ? (v ?? []) : choices[at(view, h, choices.length)]!.value;
    return { k: "act", action: "answer", value };
  }
  return MOVED;
}

/** A tree's rows as drawn now, with their index paths (`/0/2`). */
function treeVisible(nodes: TreeNode[], p: string, h: string, view: View, out: [string, TreeNode][]): void {
  nodes.forEach((n, i) => {
    const q = `${p}/${i}`;
    out.push([q, n]);
    if (view.open?.[`${h}#${q}`] ?? n.expanded ?? false) treeVisible(n.children ?? [], q, h, view, out);
  });
}

function treeV(n: TreeNode, p: string, h: string, view: View, cur: string | null): el.content.TreeNodeV {
  const open = view.open?.[`${h}#${p}`] ?? n.expanded ?? false;
  const ch = n.children ?? [];
  return {
    label: n.label,
    meta: !open && ch.length > 0 ? String(ch.length) : null,
    dir: ch.length > 0 || open,
    expanded: open,
    children: ch.map((c, i) => treeV(c, `${p}/${i}`, h, view, cur)),
    state: open && ch.length === 0 ? "empty" : "ready",
    error: null,
    disabled: false,
    selected: cur === p,
  };
}

// ── Drawing ─────────────────────────────────────────────────────────────────

interface Cx {
  view: View;
  active: boolean;
  m: boolean;
  /** Boxes around this node: a nested box takes square corners. */
  depth: number;
}

const on = (cx: Cx, h: string) => cx.active && cx.view.focus === h;

/** A bound catalog node as rows at `w`; `active` draws `view.focus`. */
export function draw(n: Node, view: View, active: boolean, w: number, m: boolean): Line[] {
  return node(n, "", { view, active, m, depth: 0 }, w);
}

function linesOf(items: Item[], w: number): Line[] {
  const o: Line[] = [];
  for (const i of flowItems(items, w)) if (i.k === "line") o.push(i.line);
  return o;
}

const loadingRow = (): Line => [spin("lv"), t(" loading", "d")];
const emptyRow = (empty: string | null | undefined): Line => [t(empty ?? "nothing yet", "d")];

/** A tone's glyph, class and word: the glyph carries it without colour. */
function tone(tn: string | null | undefined): [string, string, string] {
  switch (tn) {
    case "success":
      return ["✓", "ok", "ok"];
    case "error":
      return ["✗", "er", "error"];
    case "warning":
      return ["!", "at", "warn"];
    case "info":
      return ["●", "lv", "info"];
    default:
      return ["·", "d", "note"];
  }
}

/** `from.text_style`: a text style as a `text` element's mode. */
function textStyle(s: string | null | undefined): string {
  return s === "muted" ? "dim" : s === "emphasis" || s === "code" ? "accent" : s === "error" || s === "success" || s === "warning" ? s : "normal";
}

/** `from.cell_class`: a text style as a cell class. */
function cellClass(s: string | null | undefined): string | null {
  const c: Record<string, string> = { muted: "d", emphasis: "b", code: "ac", error: "er", success: "ok", warning: "at" };
  return s == null ? null : (c[s] ?? null);
}

function node(n: Node, path: string, cx: Cx, w: number): Line[] {
  const h = handle(n, path);
  const m = cx.m;
  const column = (gap: number): Line[] => {
    const o: Line[] = [];
    kids(n, path, cx.view).forEach(([k, p], i) => {
      if (i > 0) for (let j = 0; j < gap; j++) o.push([]);
      o.push(...node(k, p, cx, w));
    });
    return o;
  };
  switch (n.type) {
    case "button":
      return [hfit(button(n.label, n.tone, n.disabled ?? false, on(cx, h)), w)];
    case "list":
      return list(n, h, listStyle(n), cx, w);
    case "command":
      return command(n.line, n.output ?? "", n.exit ?? null, n.status ?? null, w, m);
    case "collapsible": {
      const open = isOpen(n, h, cx.view);
      const lit = on(cx, h);
      const body = (n.children ?? []).flatMap((k, i) => node(k, `${path}/children/${i}`, cx, Math.max(w - 2, 0)));
      const count = body.length === 0 ? "  empty" : `  ${body.length} lines`;
      const hd = hfit([t(open ? "▾ " : "▸ ", "d"), t(n.title, lit ? "b" : "i"), t(count, "d")], w);
      const o = [lit ? sel(hd) : hd];
      if (open) o.push(...body.map((l) => [t("│ ", "dd"), ...l]));
      return o;
    }
    case "row":
      return row(kids(n, path, cx.view), n.gap ?? 2, n.wrap ?? false, n.maxRows ?? null, cx, w);
    case "column": {
      // shortcut: a column's `wrap` is ignored (it already stacks); maxRows cuts rows.
      const o = column(n.gap ?? 0);
      if (n.maxRows != null) {
        const max = Math.max(n.maxRows, 1);
        if (o.length > max) {
          const more = o.length - (max - 1);
          o.length = max - 1;
          o.push([t(`+${more} more`, "d")]);
        }
      }
      return o;
    }
    case "box": {
      const ctl: [string, Node][] = [];
      controls(n, path, cx.view, ctl);
      const focus = cx.active && ctl.some(([c]) => cx.view.focus === c);
      const inner: Cx = { ...cx, depth: cx.depth + 1 };
      const body = kids(n, path, cx.view).flatMap(([k, p]) => node(k, p, inner, Math.max(w - 4, 0)));
      const k: BoxKind = focus ? "heavy" : cx.depth > 0 ? "square" : "round";
      const c = focus ? (m ? "i" : "ac") : "dd";
      return boxed(body, w, { k, c, t: n.title != null ? [t(n.title, "b")] : null });
    }
    case "divider":
      return [rule(w, n.label != null ? [t(n.label, "d")] : null, null, "dd", "─")];
    case "tabs": {
      const o = tabStrip(n.tabs.map((tb) => tb.label), tabAt(n, h, cx.view), w, on(cx, h));
      o.push(...column(0));
      return o;
    }
    case "heading": {
      const level = n.level ?? 1;
      const o = para([], n.text, w, "b ac");
      const k = Math.min(Math.max(Math.max(0, ...o.map(len)), 1), Math.max(w, 1));
      if (level === 1) o.push([t("━".repeat(k), "ac")]);
      else if (level === 2) o.push([t("─".repeat(k), "dd")]);
      return o;
    }
    case "text": {
      const spans = n.spans ?? [];
      if (spans.length === 0) return el.content.textLines({ value: n.value ?? "", style: textStyle(n.style) }, w, m);
      const base = cellClass(n.style) ?? "i";
      const l: Line = [];
      for (const s of spans) {
        switch (s.style) {
          case "bold":
            l.push(t(s.text, "b"));
            break;
          case "dim":
          case "elapsed":
            l.push(t(s.text, "d"));
            break;
          case "code":
            l.push(m ? t(`\`${s.text}\``, "b") : t(s.text, "ac"));
            break;
          case "kbd":
            l.push(t("[", "dd"), t(s.text, "d2"), t("]", "dd"));
            break;
          case "file":
            l.push(t(s.text, "ac u"));
            break;
          default:
            l.push(t(s.text, base));
        }
      }
      // Continuations start at the text's left edge, not under its first word.
      return flowFlat(l, w);
    }
    case "badge": {
      const [gl, c] = tone(n.tone ?? "neutral");
      return [hfit([t(`${gl} ${n.text}`, c)], w)];
    }
    case "callout": {
      const [gl, c, word] = tone(n.tone);
      const mark: Line = [g(m, gl, word, c), sp(1)];
      if (n.title != null) return [hfit([...mark, t(n.title, "b")], w), ...para([sp(2)], n.text, w, "i")];
      return para(mark, n.text, w, "i");
    }
    case "kv": {
      const items = n.items ?? [];
      if (items.length === 0) return [n.loading ? loadingRow() : emptyRow(n.empty)];
      const cc = (s: string) => Array.from(s).length;
      const lw = Math.max(Math.min(Math.max(0, ...items.map((i) => cc(i.label))), Math.floor(w / 3)), 1);
      // At 40 columns a value that would wrap under a narrow label column
      // goes under its label instead, for every pair alike.
      const stacked = w < 52 && items.some((i) => lw + 2 + cc(i.value) > w);
      const o: Line[] = [];
      for (const it of items) {
        if (stacked) {
          o.push([t(tr(it.label, w), "d")]);
          o.push(...para([sp(2)], it.value, w, "i"));
        } else o.push(...para([t(ps(it.label, lw), "d"), sp(2)], it.value, w, "i"));
      }
      if (n.loading) o.push(loadingRow());
      return o;
    }
    case "link": {
      const l: Line = [t(n.label, "ac u")];
      if (n.href !== n.label) l.push(sp(1), t(`(${n.href})`, "d"));
      return [on(cx, h) ? sel(hfit(l, w)) : hfit(l, w)];
    }
    case "code": {
      const first = n.start ?? 1;
      const rows = n.code.replace(/\n+$/, "").split("\n");
      const nw = String(Math.max(first + rows.length - 1, 1)).length;
      const hl = n.highlight ?? [];
      const o: Line[] = [[t("┌ ", "dd"), t(n.language ?? "", "d")]];
      rows.forEach((r, i) => {
        const num = first + i;
        const hi = hl.includes(num);
        const l: Line = [hi ? t("┃ ", m ? "i" : "ac") : t("│ ", "dd")];
        if (n.lineNumbers) l.push(t(`${pr(String(num), nw)} `, hi ? "b" : "d"));
        l.push(t(r, hi ? "b" : "i"));
        o.push(hfit(l, w));
      });
      o.push([t("└", "dd")]);
      return o;
    }
    case "table":
      return table(n, on(cx, h) && n.rowAction != null ? at(cx.view, h, (n.rows ?? []).length) : null, w, m);
    case "tree": {
      if (n.nodes.length === 0) return [n.loading ? loadingRow() : emptyRow(n.empty)];
      const vis: [string, TreeNode][] = [];
      treeVisible(n.nodes, "", h, cx.view, vis);
      const cur = on(cx, h) && n.action != null ? vis[at(cx.view, h, vis.length)]![0] : null;
      const o = linesOf(el.content.tree({ nodes: n.nodes.map((c, i) => treeV(c, `/${i}`, h, cx.view, cur)) }, w, m), w).map((l) => hfit(l, w));
      if (n.loading) o.push(loadingRow());
      return o;
    }
    case "stream": {
      const lines = n.lines ?? [];
      if (lines.length === 0) return [n.loading ? loadingRow() : emptyRow(n.empty)];
      const o = lines.map((l): Line => {
        const r: Line = [];
        if (l.ts != null) r.push(t(hms(l.ts), "dd"), sp(1));
        let c = "d2";
        if (l.level != null) {
          const [gl, lc, word] = level(l.level);
          r.push(g(m, gl, word, lc), sp(1));
          c = l.level === "error" ? "er" : l.level === "debug" ? "d" : "d2";
        }
        r.push(t(l.text, c));
        return hfit(r, w);
      });
      if (n.loading) o.push(loadingRow());
      return o;
    }
    case "stat": {
      if (n.value === "") return [[t(tr(n.label, w), "d")], n.loading ? loadingRow() : emptyRow(n.empty)];
      const c = n.tone != null ? tone(n.tone)[1] : "d";
      const v: Line = [t(n.value, "b")];
      if (n.change != null) v.push(t(` ${trend(n.change)}${n.change}`, m ? "d" : c));
      const o: Line[] = [[t(tr(n.label, w), "d")], hfit(v, w)];
      if (n.loading) o.push(loadingRow());
      return o;
    }
    case "files": {
      if (n.files.length === 0) return [n.loading ? loadingRow() : emptyRow(n.empty)];
      const cur = on(cx, h) && n.action != null ? at(cx.view, h, n.files.length) : null;
      const o = n.files.map((f, i) => fileRow(f, cur === i, w, m));
      if (n.loading) o.push(loadingRow());
      return o;
    }
    case "task": {
      if (n.items.length === 0) return [n.loading ? loadingRow() : emptyRow(n.empty)];
      const o: Line[] = [];
      n.items.forEach((it, i) => {
        // A pipeline joins its steps with `│`, so the order reads top to bottom.
        if (i > 0 && n.style === "pipeline") o.push([t("│", "dd")]);
        o.push(el.content.taskRow({ text: it.label, state: taskState(it.status), note: null }, w, m));
      });
      if (n.loading) o.push(loadingRow());
      return o;
    }
    case "form":
      return form(n.fields, n.submit, h, cx, w, m);
    case "textarea": {
      const lit = on(cx, h);
      const typing = lit && cx.view.typing === h;
      const v = cx.view.values?.[h];
      const text = typeof v === "string" ? v : (n.value ?? "");
      const iw = Math.max(w - 4, 1);
      const body: Line[] =
        text === "" && !typing
          ? [[t(tr(n.placeholder ?? "", iw), "d")]]
          : text.split("\n").flatMap((l) => (l === "" ? [[]] : para([], l, iw, "i")));
      if (typing) {
        const last = body[body.length - 1];
        if (last && len(last) < iw) last.push(t(" ", "cur"));
        else if (last) body.push([t(" ", "cur")]);
      }
      const tall = Math.max(n.rows ?? 3, 1);
      // Taller than its rows: the end stays in view, the rest is counted.
      if (body.length > tall) {
        const cut = body.length - tall + 1;
        body.splice(0, cut, [t(`↑ ${cut} more`, "d")]);
      }
      while (body.length < tall) body.push([]);
      const k: BoxKind = lit ? "heavy" : cx.depth > 0 ? "square" : "round";
      const c = lit ? (m ? "i" : "ac") : "dd";
      const o = boxed(body, w, { k, c, t: n.label != null ? [t(n.label, "b")] : null });
      if (lit) o.push(keys(typing ? "esc done|enter new line" : "enter type", w, 2));
      return o;
    }
    case "question": {
      const lit = on(cx, h);
      const choices = n.choices ?? [];
      if (choices.length === 0) {
        const tv = cx.view.values?.[h];
        const typed = typeof tv === "string" ? tv : "";
        const typing = lit && cx.view.typing === h;
        const o = para([t("? ", "b ac")], n.prompt, w, "b");
        const a: Line = [sp(2), t(typed === "" && !typing ? "enter to type an answer" : typed, typed === "" ? "d" : "i")];
        if (typing) a.push(t(" ", "cur"));
        o.push(hfit(a, w));
        return o;
      }
      const picks = cx.view.values?.[h];
      const qv: el.content.QuestionView = {
        prompt: n.prompt,
        choices: choices.map((c) => {
          const p = picked(picks, c.value);
          return {
            label: n.multi ? `${m ? (p ? "[x]" : "[ ]") : p ? "■" : "□"} ${c.label}` : c.label,
            hint: n.default === c.value ? "default" : null,
          };
        }),
        selected: cx.view.cursor?.[h] ?? Math.max(choices.findIndex((c) => c.value === n.default), 0),
        countdown: null,
        error: null,
        answered: null,
      };
      return linesOf(el.content.question(qv, w, m), w).map((l) => hfit(l, w));
    }
    case "progress":
      if (n.total == null) return [hfit([spin("lv"), t(` ${n.label}`, "i")], w)];
      return linesOf(
        el.content.progress({ label: n.label, done: n.done ?? 0, total: n.total, state: n.total === 0 ? "empty" : "running", note: null, error: null }, w, m),
        w,
      );
    case "chart": {
      if (n.series.every((s) => (s.values ?? []).length === 0)) return [n.loading ? loadingRow() : emptyRow(n.empty)];
      const o = open.chart({ t: "chart", kind: n.kind, title: n.title ?? null, unit: n.unit ?? null, series: n.series, labels: n.labels ?? [] }, w, m);
      if (n.loading) o.push(loadingRow());
      return o;
    }
    case "raster":
      return open.raster({ t: "raster", w: n.w, h: n.h, cells: n.cells, labels: n.labels ?? null, legend: n.legend ?? null, alt: n.alt }, w, m);
    case "image":
      return imageLines({ t: "image", mime: n.mime, data: n.data, alt: n.alt, title: n.title ?? null, w: n.w ?? null, h: n.h ?? null }, w, m);
    case "diff":
      return from.surfaceLines({ kind: { t: "diff", path: n.path, hunks: n.hunks ?? [] } }, {}, w, m);
    case "custom": {
      // A registered component draws its kind (decision 0093).
      const drawn = drawnBy(n.kind, (n.props ?? {}) as Record<string, unknown>, w);
      if (drawn) return drawn.map((l) => hfit(l, w));
      // Else drawn by its fallback (focus included), else its props as text (decision 0093).
      const fb = n.fallback ? node(n.fallback as Node, `${path}/fallback`, cx, Math.max(w - 4, 0)) : [];
      const rows = fb.map((l) => l.flatMap((s): [string, string][] => (s.k === "t" ? [[s.text, s.cls]] : [])));
      const props: [string, string][] =
        !n.fallback && n.props != null && typeof n.props === "object"
          ? Object.entries(n.props).map(([k, v]): [string, string] => [k, typeof v === "string" ? v : JSON.stringify(v)])
          : [];
      props.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
      return linesOf(el.content.custom({ ns: n.kind, fallback: rows, props, state: "fallback", note: null, keys: null }, w, m), w).map((l) => hfit(l, w));
    }
    case "markdown":
      return linesOf(el.content.markdown({ source: n.value, streaming: n.complete === false, link: null, dim: false }, w, m), w);
    default: {
      if ((n as { type: string }).type === "stack") {
        const title = (n as { title?: string | null }).title;
        return [...(title != null ? [rule(w, [t(title, "b")], null, "dd", "─")] : []), ...column(0)];
      }
      // A kind newer than this build: its text form (decision 0086).
      const s = textForm(n as unknown as Json).replace(/\n$/, "");
      return s === "" ? [] : s.split("\n").flatMap((l) => flow([t(l, "i")], w));
    }
  }
}

/** `[ Label ]`; danger leads with `!`, focus fills it (board H1-Content-24). */
function button(label: string, tn: string | null | undefined, disabled: boolean, lit: boolean): Line {
  const lab = tn === "danger" ? `! ${label}` : label;
  if (lit) return [t(`[ ${lab} ]`, "b sel")];
  const c = disabled ? "dd" : tn === "primary" ? "b ac" : tn === "danger" ? "er" : "i";
  return [t("[ ", "dd"), t(lab, c), t(" ]", "dd")];
}

function list(n: Extract<Node, { type: "list" }>, h: string, style: string, cx: Cx, w: number): Line[] {
  if (n.items.length === 0) return [n.loading ? loadingRow() : emptyRow(n.empty)];
  const narrow = w < 52;
  const focus = on(cx, h);
  const at = cursorAt(n, h, cx.view);
  const o: Line[] = [];
  n.items.forEach((it, i) => {
    const lit = style === "select" && focus && i === at;
    const lead = style === "bullet" ? "• " : style === "number" ? `${pr(String(i + 1), 2)}. ` : lit ? "❯ " : "  ";
    const lw = Array.from(lead).length;
    const disabled = it.disabled ?? false;
    const detail = disabled && cx.m ? (it.detail != null ? `${it.detail} · disabled` : "disabled") : (it.detail ?? "");
    const lc = disabled ? "dd" : lit ? "b" : "i";
    let rows: Line[];
    if (narrow || detail === "") {
      rows = [hfit([t(lead, lit ? "ac" : "d"), t(it.label, lc)], w)];
      if (detail !== "") rows.push(hfit([sp(lw), t(detail, "d")], w));
    } else rows = [hfit([t(lead, lit ? "ac" : "d"), t(ps(it.label, 18), lc), t(detail, "d")], w)];
    o.push(...(lit ? rows.map(sel) : rows));
  });
  if (n.loading) o.push(loadingRow());
  return o;
}

function command(line: string, output: string, exit: number | null, status: string | null, w: number, m: boolean): Line[] {
  const state =
    status === "running" || status === "pending"
      ? "running"
      : status === "failed" || (exit !== null && exit !== 0)
        ? "error"
        : status === "done" || exit === 0
          ? "ok"
          : // Nothing says how it went: no mark at all, rather than a guess.
            "blocked";
  const out = output.replace(/\n+$/, "");
  const view = {
    cmd: line,
    state,
    status: exit !== null ? `exit ${exit}` : "",
    output: out === "" ? [] : out.split(/\r?\n/),
    note: null,
    selected: false,
  };
  return linesOf(soft(() => el.content.command(view, w, m)), w);
}

/**
 * Children side by side (board H1-Content-22 `rowL`): `wrap` packs them into
 * rows by natural width, `maxRows` keeps that many and counts the rest;
 * without wrap a `weight` shares the width, else natural widths, squeezed.
 */
function row(ks: [Node, string][], gap: number, wrap: boolean, maxRows: number | null, cx: Cx, w: number): Line[] {
  if (ks.length === 0) return [];
  let oneLine = true;
  const nat = ks.map(([k, p]) => {
    const d = node(k, p, cx, w);
    if (d.length > 1) oneLine = false;
    return Math.min(Math.max(Math.max(0, ...d.map(len)), 1), Math.max(w, 1));
  });
  const join = (idx: number[], ws: number[]): Line[] => {
    const drawn = idx.map((i, j) => node(ks[i]![0], ks[i]![1], cx, ws[j]!));
    const ht = Math.max(0, ...drawn.map((d) => d.length));
    return Array.from({ length: ht }, (_, r) => {
      const l: Line = [];
      drawn.forEach((d, j) => {
        if (j > 0) l.push(sp(gap));
        const cell = hfit(d[r] ?? [], ws[j]!);
        l.push(...(j + 1 < drawn.length ? pad(cell, ws[j]!) : cell));
      });
      return l;
    });
  };
  if (wrap) {
    const rows: number[][] = [];
    let cur: number[] = [];
    let used = 0;
    nat.forEach((cw, i) => {
      if (cur.length > 0 && used + gap + cw > w) {
        rows.push(cur);
        cur = [];
        used = 0;
      }
      used += (cur.length === 0 ? 0 : gap) + cw;
      cur.push(i);
    });
    rows.push(cur);
    const keep = maxRows === null ? rows.length : Math.min(Math.max(maxRows, 1), rows.length);
    let more = rows.slice(keep).reduce((a, r) => a + r.length, 0);
    rows.length = keep;
    // `maxRows` is a ceiling: the `+N more` tag goes on the last kept row,
    // giving up its items until it fits.
    if (more > 0) {
      const last = rows[rows.length - 1];
      if (last) {
        const width = (r: number[]) => r.reduce((a, i) => a + nat[i]!, 0) + gap * Math.max(r.length - 1, 0);
        while (last.length > 1 && width(last) + 2 + `+${more + 1} more`.length > w) {
          last.pop();
          more += 1;
        }
      }
    }
    const out = rows.flatMap((r) => join(r, r.map((i) => nat[i]!)));
    if (more > 0) {
      const tag = t(`+${more} more`, "d");
      const last = out[out.length - 1];
      if (last && len(last) + 2 + segWidth(tag) <= w) last.push(sp(2), tag);
      else out.push([tag]);
    }
    return out;
  }
  const avail = Math.max(w - gap * (ks.length - 1), 0);
  const weights = ks.map(([k]) => k.weight ?? 0);
  const tw = weights.reduce((a, b) => a + b, 0);
  const fixed = nat.reduce((a, x, i) => a + (weights[i] === 0 ? x : 0), 0);
  const total = nat.reduce((a, b) => a + b, 0);
  let ws: number[];
  if (tw > 0) {
    // Unweighted children keep their natural width; the weighted share the rest.
    const rest = Math.max(avail - fixed, 0);
    ws = nat.map((x, i) => (weights[i] === 0 ? x : Math.floor((rest * weights[i]!) / tw)));
  } else if (total <= avail) ws = [...nat];
  else if (oneLine) {
    // One-row children keep their widths and the row is cut at the edge:
    // only the last one shown ends in `…` (board H1-Content-42).
    return join(ks.map((_, i) => i), nat).map((l) => hfit(l, w));
  } else ws = nat.map((x) => Math.floor((x * avail) / Math.max(total, 1)));
  return join(ks.map((_, i) => i), ws);
}

/**
 * The labels over a rule, `━` under the selected one (board H1-Content-35
 * `tabStrip`). Overflow keeps the selected tab in view and counts what it
 * cuts on each side: `‹ +1 … +2 ›`; it never wraps.
 */
function tabStrip(tabs: string[], s0: number, w: number, focus: boolean): Line[] {
  const n = tabs.length;
  if (n === 0) return [[], [t("─".repeat(w), "dd")]];
  const s = Math.min(s0, n - 1);
  const lab = tabs.map((x) => ` ${x} `);
  const cc = (x: string) => Array.from(x).length;
  const sum = (a: number, b: number) => lab.slice(a, b + 1).reduce((x, l) => x + cc(l), 0);
  const room = (a: number, b: number) => Math.max(w - ((a > 0 ? 5 : 0) + (b < n - 1 ? 5 : 0)), 0);
  let [a, b] = [0, n - 1];
  while (sum(a, b) > room(a, b) && b > a) {
    if (b > s) b -= 1;
    else a += 1;
  }
  const top: Line = a > 0 ? [t(`‹ +${a} `, "d")] : [];
  const bot: Line = a > 0 ? [t("─".repeat(5), "dd")] : [];
  for (let i = a; i <= b; i++) {
    const lit = i === s;
    const l = lab[i]!;
    top.push(t(l, lit ? (focus ? "b ac" : "b") : "d"));
    bot.push(lit ? t("━".repeat(cc(l)), focus ? "ac" : "i") : t("─".repeat(cc(l)), "dd"));
  }
  if (b < n - 1) top.push(t(` +${n - 1 - b} ›`, "d"));
  bot.push(t("─".repeat(Math.max(w - len(bot), 0)), "dd"));
  return [hfit(top, w), hfit(bot, w)];
}

/** A log level's glyph, class and word: the glyph carries it without colour. */
function level(lv: string): [string, string, string] {
  switch (lv) {
    case "error":
      return ["✗", "er", "error"];
    case "warn":
      return ["!", "at", "warn"];
    case "info":
      return ["●", "lv", "info"];
    default:
      return ["·", "dd", "debug"];
  }
}

/** Epoch ms as `HH:MM:SS`, local time (the reader's clock, board H1-Content-49), as `catalog.rs`'s `hms`. */
function hms(ms: number): string {
  const d = new Date(ms);
  const p = (x: number) => String(x).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

/** `▲ ` up, `▼ ` down, nothing for zero: a `stat` change's direction from its sign, so its tone survives no colour. */
export function trend(change: string): string {
  if (!/[1-9]/.test(change)) return "";
  const c = change.trimStart()[0];
  return c === "+" ? "▲ " : c === "-" || c === "−" ? "▼ " : "";
}

/** `flow` without the hanging indent (`cells`' `flow_flat`): every continuation starts at the left edge. */
function flowFlat(l: Line, w: number): Line[] {
  if (len(l) <= w) return [l];
  const it: { ch: string; cls: string }[] = [];
  for (const s of l) if (s.k === "t") for (const ch of s.text) it.push({ ch, cls: s.cls });
  const cw = (u: { ch: string; cls: string }) => len([t(u.ch, u.cls)]);
  const build = (us: typeof it): Line => {
    const o: Line = [];
    for (const u of us) {
      const last = o[o.length - 1];
      if (last?.k === "t" && last.cls === u.cls) o[o.length - 1] = t(last.text + u.ch, u.cls);
      else o.push(t(u.ch, u.cls));
    }
    return o;
  };
  const out: Line[] = [];
  let rest = it;
  while (rest.length > 0) {
    let n = 0;
    let used = 0;
    let br: number | null = null;
    while (n < rest.length && used + cw(rest[n]!) <= w) {
      if (rest[n]!.ch === " ") br = n;
      used += cw(rest[n]!);
      n++;
    }
    if (n >= rest.length) {
      out.push(build(rest));
      break;
    }
    const cut = br != null && br > 0 ? br : Math.max(n, 1);
    out.push(build(rest.slice(0, cut)));
    rest = rest.slice(cut);
    let s = 0;
    while (s < rest.length && rest[s]!.ch === " ") s++;
    rest = rest.slice(s);
  }
  return out;
}

/** `from.task_state`: a status as a task row's state. */
function taskState(s: Status): string {
  return s === "running" ? "active" : s === "done" ? "done" : s === "failed" ? "failed" : s === "cancelled" ? "skipped" : "pending";
}

/** `❯ M src/webhooks/retry.rs      +12 −3`: the status as a letter (it reads without colour), the path cut from the left so its end stays. */
function fileRow(f: Of<"files">["files"][number], lit: boolean, w: number, m: boolean): Line {
  const [gl, c] = f.status === "added" ? ["A", "ok"] : f.status === "deleted" ? ["D", "er"] : f.status === "renamed" ? ["R", "lv"] : ["M", "at"];
  const right: Line = [];
  if (f.add != null) right.push(t(`+${f.add}`, m ? "d" : "ok"));
  if (f.del != null) {
    if (right.length > 0) right.push(sp(1));
    right.push(t(`−${f.del}`, m ? "d" : "er"));
  }
  const room = Math.max(w - (4 + len(right) + (right.length > 0 ? 1 : 0)), 0);
  const left: Line = [t(lit ? "❯ " : "  ", "ac"), t(gl!, m ? "b" : c!), sp(1), t(trL(f.path, Math.max(room, 1)), lit ? "b" : f.status === "deleted" ? "d" : "i")];
  const l = lr(left, right, w, true);
  return lit ? sel(l) : l;
}

/** A catalog table through the table element: priority drops the lowest first, then the rightmost; the first column stays. */
function table(n: Of<"table">, cur: number | null, w: number, m: boolean): Line[] {
  const columns = n.columns;
  const rows = n.rows ?? [];
  const nc = columns.length;
  const prio = (j: number) => {
    const c = columns[j]!;
    return typeof c === "string" ? Infinity : (c.priority ?? Infinity);
  };
  const order = Array.from({ length: Math.max(nc - 1, 0) }, (_, i) => i + 1);
  order.sort((a, b) => (prio(a) < prio(b) ? -1 : prio(a) > prio(b) ? 1 : b - a));
  // The element drops the highest `priority` first and never drops 0.
  const drop = new Array<number>(nc).fill(0);
  order.forEach((j, k) => (drop[j] = nc - k));
  const title = (c: (typeof columns)[number]) => (typeof c === "string" ? c : c.title);
  const cells = (r: (typeof rows)[number]) => (Array.isArray(r) ? r : r.cells);
  const text = (c: string | { text: string }) => (typeof c === "string" ? c : c.text);
  const cc = (s: string) => Array.from(s).length;
  const cols: el.content.Column[] = columns.map((c, j) => ({
    label: title(c),
    width: Math.min(Math.max(cc(title(c)), ...rows.map((r) => { const x = cells(r)[j]; return x === undefined ? 0 : cc(text(x)); })), 40),
    align: typeof c !== "string" && c.align === "right" ? "right" : null,
    priority: drop[j]!,
    flex: j === 0,
    trim_left: false,
  }));
  const rv: el.content.RowV[] = rows.map((r) => ({
    cells: cells(r).map((x): el.content.CellV => {
      if (typeof x === "string") return x;
      const k = cellClass(x.style);
      return k === null ? x.text : [x.text, k];
    }),
    disabled: false,
  }));
  const [state, note] = n.loading ? ["loading", "loading"] : rv.length === 0 ? ["empty", n.empty ?? "nothing yet"] : ["ready", null];
  return linesOf(el.content.table({ columns: cols, rows: rv, sort: null, selected: cur, column: null, state: state!, note }, w, m), w).map((l) => hfit(l, w));
}

/** `◉ on` or `○ off`; `■ a  □ b` for picks, `›` before the one under the cursor. */
function choiceText(opts: [string, boolean][], cur: number | null, radio: boolean, m: boolean): string {
  return opts
    .map(([l, sel], i) => {
      const mark = m ? (radio ? (sel ? "(•)" : "( )") : sel ? "[x]" : "[ ]") : radio ? (sel ? "●" : "○") : sel ? "■" : "□";
      return `${cur === i ? "›" : ""}${mark} ${l}`;
    })
    .join("  ");
}

/** A catalog form through the form element; the cursor's row is the field, or the submit row after the last. */
function form(fields: FormField[], submitLabel: string, h: string, cx: Cx, w: number, m: boolean): Line[] {
  const lit = on(cx, h);
  const c = Math.min(cx.view.cursor?.[h] ?? 0, fields.length);
  const fv: el.content.FieldV[] = fields.map((f, i) => {
    const fk = `${h}/${f.name}`;
    const v = fieldValue(f, fk, cx.view);
    const s = typeof v === "string" ? v : "";
    let kind = "text";
    let value = s;
    const k = f.kind;
    if (k.t === "secret") kind = "secret";
    else if (k.t === "bool") {
      const b = v === true;
      value = f.style === "toggle" ? (m ? (b ? "[on]" : "[off]") : b ? "◉ on" : "○ off") : choiceText([["", b]], null, false, m).trimEnd();
    } else if (k.t === "choice" && f.multi) {
      value = choiceText(k.choices.map((ch) => [ch.label, picked(v, ch.value)]), lit && c === i ? at(cx.view, `${fk}#`, k.choices.length) : null, false, m);
    } else if (k.t === "choice" && f.style === "radio") {
      value = choiceText(k.choices.map((ch) => [ch.label, v === ch.value]), null, true, m);
    } else if (k.t === "choice") {
      kind = "select";
      value = k.choices.find((ch) => v === ch.value)?.label ?? s;
    }
    const range =
      f.min != null && f.max != null ? `${numText(f.min)}–${numText(f.max)}` : f.min != null ? `≥ ${numText(f.min)}` : f.max != null ? `≤ ${numText(f.max)}` : null;
    return {
      label: f.label,
      kind,
      value,
      options: [],
      placeholder: f.placeholder ?? range ?? "",
      short: null,
      // The client's own after a refused submit, else the sender's.
      error: cx.view.errors?.[fk] ?? f.error ?? null,
    };
  });
  const o = el.content.formLines({ fields: fv, focused: lit && c < fields.length ? c : null, state: "editing", submit: submitLabel, busy: null, reason: null }, w, m, true).map((l) => hfit(l, w));
  if (lit && c === fields.length && o.length > 0) o.push(sel(o.pop()!));
  return o;
}

/** Element ids `@getorrery/cells` does not draw and Ink does (as `orrery-cells`' `el::render`): the catalog kinds new to the TUI, from `{node, view?, active?}`. */
export const NODE_ELEMENTS: readonly string[] = ["row", "column", "box", "tabs", "divider", "heading", "link", "badge", "callout", "kv", "code", "stat", "files", "textarea"];
/** And decision 0090's, from their surface's fields. */
export const OPEN_ELEMENTS: readonly string[] = ["chart", "raster", "image"];

/** One of {@link NODE_ELEMENTS} or {@link OPEN_ELEMENTS} drawn from its props; null for any other id. */
export function element(id: string, props: unknown, w: number, m: boolean): Line[] | null {
  const p = (props ?? {}) as { node?: Node; view?: View; active?: boolean };
  if (NODE_ELEMENTS.includes(id)) return p.node ? draw(p.node, structuredClone(p.view ?? {}), p.active ?? false, w, m) : [];
  if (id === "chart") return open.chart({ t: "chart", ...(props as object) } as Parameters<typeof open.chart>[0], w, m);
  if (id === "raster") return open.raster({ t: "raster", ...(props as object) } as Parameters<typeof open.raster>[0], w, m);
  if (id === "image") return open.image({ t: "image", ...(props as object) } as Parameters<typeof open.image>[0], w, m);
  return null;
}

/** The rows as plain text, each trimmed: what the parity test compares. */
export function plainRows(rows: Line[]): string[] {
  return rows.map((l) => plain(l).replace(/\s+$/, ""));
}
