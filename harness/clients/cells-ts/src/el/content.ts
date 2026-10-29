/** List 1 · Content, Tier 2: what the host or an extension puts in a turn — port of `el/content.rs`. */

import {
  type Col,
  type Item,
  type Line,
  type Seg,
  type TRow,
  boxed,
  dim,
  fit,
  g,
  keys,
  len,
  lr,
  para,
  pr,
  ps,
  rule,
  sel,
  sp,
  spin,
  t,
  table as drawTable,
  wrap,
} from "../cells";
import { type Block, blocks } from "./block";
import { roundHalfAway } from "./chrome";
import { out } from "./helpers";
import { render as renderMarkdown } from "./markdown";

/** A line given as runs: `[[text, class], …]`. */
export type Runs = [string, string][];

export function runs(r: Runs): Line {
  return r.map(([x, c]) => t(x, c));
}

function errPara(e: string, w: number, m: boolean, lead: Line): Line[] {
  return para([...lead, g(m, "✗", "error", "er"), sp(1)], e, w, "er", null);
}

// ── 12 · text ───────────────────────────────────────────────────────────────

/** One run of text in a style mode. */
export interface TextItem {
  value: string;
  /** `normal`, `dim`, `success`, `warning`, `error`, `accent`; `normal` when absent. */
  style?: string;
}

/** Text nodes, in order. */
export interface TextView {
  items: TextItem[];
  caret?: boolean;
}

/** A text node: in mono, success/warning/error gain a `[word]` and accent turns bold. */
export function textLines(it: TextItem, w: number, m: boolean): Line[] {
  const style = it.style ?? "normal";
  const [c, word] =
    style === "dim"
      ? ["d", ""]
      : style === "success"
        ? ["ok", "ok"]
        : style === "warning"
          ? ["at", "warn"]
          : style === "error"
            ? ["er", "error"]
            : style === "accent"
              ? ["ac", ""]
              : ["i", ""];
  const pre: Line = m && word !== "" ? [t(`[${word}] `, "b")] : [];
  return para(pre, it.value, w, m && style === "accent" ? "b" : c, null);
}

/** Text nodes, one after another. */
export function text(p: TextView, w: number, m: boolean): Item[] {
  const o = p.items.flatMap((i) => textLines(i, w, m));
  if (p.caret && o.length > 0) o[o.length - 1].push(t(" ", "cur"));
  return out(o);
}

// ── 13 · markdown ───────────────────────────────────────────────────────────

/** Markdown, possibly still streaming. */
export interface MarkdownView {
  source: string;
  streaming?: boolean;
  link?: number | null;
  dim?: boolean;
}

/** Markdown as rows. */
export function markdown(p: MarkdownView, w: number, m: boolean): Item[] {
  let o = renderMarkdown(p.source, w, m, p.streaming ?? false, p.link ?? null);
  if (p.link != null) o.push(keys("enter open|c copy url", w, 2));
  if (p.dim) o = o.map(dim);
  return out(o);
}

// ── 14 · table ──────────────────────────────────────────────────────────────

/** A column. */
export interface Column {
  label: string;
  width: number;
  align?: string | null;
  priority?: number;
  flex?: boolean;
  trim_left?: boolean;
}

/** A cell: text, or `[text, class]`. */
export type CellV = string | [string, string];

/** A row. */
export interface RowV {
  cells: CellV[];
  disabled?: boolean;
}

/** A table node. */
export interface TableView {
  columns: Column[];
  rows?: RowV[];
  sort?: [number, boolean] | null;
  selected?: number | null;
  column?: number | null;
  /** `ready`, `loading`, `empty`, `error`; `ready` when absent. */
  state?: string;
  note?: string | null;
  error?: string | null;
}

/** The table's columns and rows as the drawing primitive takes them. */
export function tableParts(p: TableView, m: boolean): [Col[], TRow[]] {
  const cols: Col[] = p.columns.map((c) => ({
    h: c.label,
    w: c.width,
    right: c.align === "right",
    p: c.priority ?? 0,
    flex: c.flex ?? false,
    trl: c.trim_left ?? false,
  }));
  const rows: TRow[] = (p.rows ?? []).map((r) => ({
    c: r.cells.map((c): [string, string | null] => (typeof c === "string" ? [c, null] : [c[0], m ? null : c[1]])),
    dis: r.disabled ?? false,
    cls: null,
  }));
  return [cols, rows];
}

/** A table: drops columns by priority; a spinner or a reason under it. */
export function table(p: TableView, w: number, m: boolean): Item[] {
  const [cols, rows] = tableParts(p, m);
  const l = drawTable(cols, rows, w, { sort: p.sort ?? null, sel: p.selected ?? null, hfocus: p.column ?? null });
  switch (p.state ?? "ready") {
    case "loading":
      l.push([sp(2), spin("d"), t(` ${p.note ?? ""}`, "d")]);
      break;
    case "empty":
      l.push([sp(2), t(p.note ?? "", "d")]);
      break;
    case "error":
      l.push(...errPara(p.error ?? "", w, m, [sp(2)]));
      break;
  }
  return out(l);
}

// ── 15 · tree ───────────────────────────────────────────────────────────────

/** A tree node. */
export interface TreeNodeV {
  label: string;
  meta?: string | null;
  dir?: boolean;
  expanded?: boolean;
  children?: TreeNodeV[];
  /** `ready`, `loading`, `empty`, `error`; `ready` when absent. */
  state?: string;
  error?: string | null;
  disabled?: boolean;
  selected?: boolean;
}

/** A tree node's view. */
export interface TreeView {
  nodes: TreeNodeV[];
}

function treeRows(n: TreeNodeV, d: number, w: number, m: boolean, o: Line[]): void {
  const ic = n.dir ? (n.expanded ? "▾" : "▸") : "·";
  const l0: Line = [t("│ ".repeat(d), "dd"), t(`${ic} `, d === 0 ? "d" : "dd"), t(n.label, n.disabled ? "dd" : "i")];
  if (n.meta != null) l0.push(t(`  ${n.meta}`, "d"));
  const l = fit(l0, w);
  o.push(n.selected ? sel(l) : l);
  if (!(n.dir && n.expanded)) return;
  const guide = t("│ ".repeat(d + 1), "dd");
  switch (n.state ?? "ready") {
    case "loading":
      o.push([guide, spin("d"), t(" loading…", "d")]);
      break;
    case "empty":
      o.push([guide, t("(empty)", "d")]);
      break;
    case "error":
      o.push(...errPara(n.error ?? "", w, m, [guide]));
      break;
    default:
      for (const c of n.children ?? []) treeRows(c, d + 1, w, m, o);
  }
}

/** A tree with `▸ ▾` and `│` guides. */
export function tree(p: TreeView, w: number, m: boolean): Item[] {
  const o: Line[] = [];
  for (const n of p.nodes) treeRows(n, 0, w, m, o);
  return out(o);
}

// ── 16 · diff ───────────────────────────────────────────────────────────────

/** A diff line. */
export interface DiffLineV {
  n: string;
  sign: string;
  text: string;
}

/** A hunk. */
export interface HunkV {
  header: string;
  context?: string;
  lines: DiffLineV[];
}

/** A file shown as a summary rather than lines. */
export interface DiffSummary {
  path: string;
  note: string;
}

/** A diff node. */
export interface DiffView {
  path: string;
  add?: number;
  del?: number;
  hunks?: HunkV[];
  /** `ready`, `streaming`, `empty`, `summary`, `error`; `ready` when absent. */
  state?: string;
  selected?: number | null;
  error?: string | null;
  summaries?: DiffSummary[];
}

/** A class for a diff sign. */
export function signClass(s: string): string {
  return s === "+" ? "addb" : s === "-" ? "delb" : "";
}

/** A diff line: number, sign, text on a tinted band; long lines wrap under a `↪` gutter. */
export function diffLine(n: string, s: string, text: string, w: number, nw: number): Line[] {
  const c = signClass(s);
  const pre: Line = [t(`${pr(n, nw)} `, "dd"), t(`${s} `, c === "" ? "dd" : c)];
  const tw = w - len(pre);
  return wrap(text, tw).map((x, i) => {
    const l: Line = i === 0 ? [...pre] : [t(`${" ".repeat(nw)} `, "dd"), t("↪ ", c === "" ? "dd" : c)];
    l.push(t(ps(x, Math.max(tw, 0)), c === "" ? "i" : c));
    return l;
  });
}

/** A unified diff at every width. */
export function diff(p: DiffView, w: number, m: boolean): Item[] {
  const state = p.state ?? "ready";
  const nw = w >= 60 ? 4 : 3;
  const hd: Line = [t(p.path, "b"), t("  ", ""), t(`+${p.add ?? 0}`, "ok"), t(" ", ""), t(`−${p.del ?? 0}`, "er")];
  if (state === "empty") return out([fit([t(p.path, "b"), t("  no changes", "d")], w)]);
  if (state === "summary") return out((p.summaries ?? []).map((s) => fit([t(s.path, "b"), t(`  ${s.note}`, "d")], w)));
  if (state === "error") return out([fit(hd, w), ...errPara(p.error ?? "", w, m, [])]);
  const streaming = state === "streaming";
  const first: Line = [...hd];
  if (streaming) first.push(t("  writing…", "d"));
  const o: Line[] = [fit(first, w)];
  const hunks = p.hunks ?? [];
  const total = hunks.reduce((a, h) => a + h.lines.length, 0);
  let k = 0;
  hunks.forEach((h, hi) => {
    const l = fit([t(`${h.header} `, "ch"), t(h.context ?? "", "d")], w);
    o.push(p.selected === hi ? sel(l) : l);
    for (const dl of h.lines) {
      k += 1;
      if (streaming && k === total) {
        const c = signClass(dl.sign);
        o.push([t(`${pr(dl.n, nw)} `, "dd"), t(`${dl.sign} `, c), t(dl.text, c), t(" ", "cur")]);
      } else {
        o.push(...diffLine(dl.n, dl.sign, dl.text, w, nw));
      }
    }
  });
  if (p.selected != null) o.push(keys("enter fold|] next hunk|[ prev", w, nw + 1));
  return out(o);
}

// ── 17 · progress ───────────────────────────────────────────────────────────

/** A bar `w` wide: `━` in colour, `[####....]` in mono. */
export function bar(n: number, total: number, w: number, m: boolean, c: string): Line {
  const f = total > 0 ? Math.min(Math.max(roundHalfAway((n / total) * w), 0), w) : 0;
  if (m) return [t(`[${"#".repeat(f)}${".".repeat(w - f)}]`, "i")];
  return [t("━".repeat(f), c), t("━".repeat(w - f), "dd")];
}

/** A progress node. */
export interface ProgressView {
  label: string;
  done?: number;
  total?: number | null;
  /** `running`, `paused`, `error`, `empty`; `running` when absent. */
  state?: string;
  note?: string | null;
  error?: string | null;
}

/** Label, bar, `done/total`. */
export function progress(p: ProgressView, w: number, m: boolean): Item[] {
  const state = p.state ?? "running";
  const done = p.done ?? 0;
  const lw = w >= 60 ? 12 : 9;
  const bw = Math.max(w - (lw + 12), 0);
  const l: Line = [t(ps(p.label, lw), "i")];
  const note = p.note ?? "";
  if (p.total == null) {
    if (m) l.push(t(`[..####${".".repeat(Math.max(bw - 6, 0))}]`, "i"));
    else l.push(t("━━", "dd"), t("━━━━", "ac"), t("━".repeat(Math.max(bw - 6, 0)), "dd"));
    l.push(t(`  ${note}`, "d"));
    return out([fit(l, w)]);
  }
  const total = p.total;
  if (state === "empty") {
    l.push(...bar(0, 1, bw, m, "ac"));
    l.push(t("   0/0", "d"));
    return out([fit(l, w), [t(note, "d")]]);
  }
  const c = state === "error" ? "er" : state === "paused" ? "dd" : "ac";
  l.push(...bar(done, total, bw, m, c));
  l.push(t(pr(`${done}/${total}`, 9), "d"));
  const o: Line[] = [fit(l, w)];
  if (state === "error") o.push(...errPara(p.error ?? "", w, m, []));
  else if (state === "paused") o.push([t(note, "d")]);
  return out(o);
}

// ── 18 · stream ─────────────────────────────────────────────────────────────

/** A named output channel. */
export interface StreamView {
  name: string;
  /** `stdout` when absent. */
  channel?: string;
  /** `running`, `closed`, `error`, `detached`, `empty`; `running` when absent. */
  state?: string;
  status?: string;
  lines?: string[];
  note?: string | null;
  selected?: boolean;
}

/** Header with state; the tail under a `│`. */
export function stream(p: StreamView, w: number, m: boolean): Item[] {
  const state = p.state ?? "running";
  const status = p.status ?? "";
  const run = state === "running";
  const gc = run ? (m ? "d" : "lv") : "dd";
  const head: Line = [t(p.name, "b"), t(` · ${p.channel ?? "stdout"}`, "d")];
  const st: Line =
    state === "running" || state === "empty"
      ? [spin("lv"), t(` ${status}`, "lv")]
      : state === "error"
        ? [g(m, "■", "exit 1", "er"), t(` ${status}`, "er")]
        : state === "detached"
          ? [t(status, "d")]
          : [g(m, "■", "closed", "d"), t(` ${status}`, "d")];
  let hd = lr(head, st, w, true);
  if (p.selected) hd = sel(hd);
  const lc = state === "error" ? "er" : "d2";
  const row = (x: string, c: string) => fit([t("│ ", gc), t(x, c)], w);
  const o: Line[] = [hd];
  if (state === "empty") {
    o.push(row("no output yet", "d"));
    return out(o);
  }
  for (const x of p.lines ?? []) o.push(row(x, lc));
  if (run && o.length > 0) o[o.length - 1].push(t(" ", "cur"));
  if (p.note != null) o.push(...para([sp(2)], p.note, w, "d", null));
  if (p.selected) o.push(keys("ctrl+o full log|f follow|ctrl+b background", w, 2));
  return out(o);
}

// ── 19 · task ───────────────────────────────────────────────────────────────

/** A task item. */
export interface TaskItemV {
  text: string;
  /** `pending`, `active`, `done`, `failed`, `skipped`; `pending` when absent. */
  state?: string;
  note?: string | null;
}

/** A checklist. */
export interface TaskView {
  items?: TaskItemV[];
  selected?: number | null;
  working?: string | null;
}

/** A task's mark. */
export function tick(state: string, m: boolean): Seg {
  if (m) {
    switch (state) {
      case "done":
        return t("[x]", "i");
      case "active":
        return t("[>]", "b");
      case "failed":
        return t("[!]", "b");
      case "skipped":
        return t("[-]", "d");
      default:
        return t("[ ]", "d");
    }
  }
  switch (state) {
    case "done":
      return t("✓", "ok");
    case "active":
      return t("◼", "ac");
    case "failed":
      return t("✗", "er");
    case "skipped":
      return t("–", "dd");
    default:
      return t("○", "dd");
  }
}

/** A task row: mark, text, note. */
export function taskRow(it: TaskItemV, w: number, m: boolean): Line {
  const state = it.state ?? "pending";
  const c = state === "active" ? "b" : state === "done" ? "d" : state === "skipped" ? "dd" : state === "failed" ? "er" : "i";
  const l: Line = [tick(state, m), t(` ${it.text}`, c)];
  if (it.note != null && it.note !== "") l.push(t(`  ${it.note}`, "d"));
  return fit(l, w);
}

/** `Tasks n/m` and the items, ticking in place. */
export function task(p: TaskView, w: number, m: boolean): Item[] {
  const items = p.items ?? [];
  const done = items.filter((i) => (i.state ?? "pending") === "done").length;
  const o: Line[] = [fit([t("Tasks ", "b"), t(`${done}/${items.length}`, "d")], w)];
  if (items.length === 0) {
    o.push([sp(2), t("no tasks yet · the agent adds them as it plans", "d")]);
    return out(o);
  }
  items.forEach((it, i) => {
    const r: Line = [sp(2), ...taskRow(it, w - 2, m)];
    o.push(p.selected === i ? sel(r) : r);
  });
  if (p.working != null) o.push([sp(4), spin("ac"), t(` ${p.working}`, "d")]);
  return out(o);
}

// ── 20 · question ───────────────────────────────────────────────────────────

/** A choice. */
export interface ChoiceV {
  label: string;
  hint?: string | null;
}

/** How a question was answered, once it was. */
export interface Answered {
  prompt: string;
  answer: string;
  note?: string | null;
}

/** A question. */
export interface QuestionView {
  prompt: string;
  choices?: ChoiceV[];
  selected?: number;
  countdown?: string | null;
  error?: string | null;
  answered?: Answered | null;
}

/** `? prompt`, numbered choices, the default named. */
export function question(p: QuestionView, w: number, m: boolean): Item[] {
  const a = p.answered;
  if (a != null) {
    return out([
      fit([g(m, "✓", "done", "ok"), t(` ${a.prompt} `, "d"), t(a.answer, "i"), t(a.note != null ? `  · ${a.note}` : "", "d")], w),
    ]);
  }
  const q = fit([t("? ", "b ac"), t(p.prompt, "b")], w);
  const choices = p.choices ?? [];
  if (choices.length === 0) return out([q, [sp(2), t("type an answer in the input below", "d")]]);
  const o: Line[] = [q];
  const selected = p.selected ?? 0;
  choices.forEach((c, i) => {
    const on = i === selected;
    const l0: Line = [sp(2), t(on ? "❯ " : "  ", on ? "ac" : ""), t(`${i + 1}. `, "d"), t(c.label, on ? "b" : "i")];
    if (c.hint != null && c.hint !== "") l0.push(t(`  ${c.hint}`, "d"));
    const l = fit(l0, w);
    o.push(on ? sel(l) : l);
  });
  if (p.countdown != null) o.push([sp(4), t(p.countdown, "d")]);
  if (p.error != null) o.push([sp(2), g(m, "✗", "error", "er"), t(` ${p.error}`, "er")]);
  return out(o);
}

// ── 21 · form ───────────────────────────────────────────────────────────────

/** An option of a select or multi-select field. */
export interface Opt {
  label: string;
  on?: boolean;
}

/** A form field. */
export interface FieldV {
  label: string;
  /** `text`, `secret`, `select`, `multi`, `confirm`; `text` when absent. */
  kind?: string;
  value?: string;
  options?: Opt[];
  placeholder?: string;
  short?: string | null;
  error?: string | null;
}

/** A form. */
export interface FormView {
  fields: FieldV[];
  focused?: number | null;
  /** `editing`, `saving`, `disabled`, `sequential`; `editing` when absent. */
  state?: string;
  /** `Save` when absent. */
  submit?: string;
  busy?: string | null;
  reason?: string | null;
}

/** A secret, masked: a fixed run of dots and the last four. */
export function mask(v: string, dots: number): string {
  const c = Array.from(v);
  return "•".repeat(dots) + c.slice(Math.max(c.length - 4, 0)).join("");
}

function fieldValue(f: FieldV, m: boolean): string {
  const kind = f.kind ?? "text";
  const value = f.value ?? "";
  const opts = f.options ?? [];
  if (kind === "secret" && value !== "") return mask(value, 12);
  if (kind === "select") return `${value} ▾`;
  if (kind === "multi") {
    return opts.map((o) => (m ? `[${o.on ? "x" : " "}] ${o.label}` : `${o.on ? "■" : "□"} ${o.label}`)).join(m ? " " : "  ");
  }
  if (kind === "confirm") {
    return opts.map((o) => (m ? `(${o.on ? "•" : " "}) ${o.label}` : `${o.on ? "●" : "○"} ${o.label}`)).join(m ? " " : "  ");
  }
  return value;
}

/** Every field at once (a label column at ≥60 columns, stacked below), or one question per line in the sequential fallback. */
export function form(p: FormView, w: number, m: boolean): Item[] {
  return out(formLines(p, w, m, true));
}

/** {@link form} as lines; `submit` false leaves the submit row off. */
export function formLines(p: FormView, w: number, m: boolean, submit: boolean): Line[] {
  const state = p.state ?? "editing";
  if (state === "sequential") {
    const n = p.focused ?? p.fields.length;
    return p.fields.slice(0, n + 1).map((f, i) => {
      const l: Line = [t("? ", "b ac"), t(`${f.label} `, "b")];
      const value = f.value ?? "";
      if (i < n) {
        const v = (f.kind ?? "text") === "secret" ? mask(value, 8) : (f.short ?? value);
        l.push(t(v, "i"));
      } else {
        l.push(t(`(${f.short ?? value}) `, "d"));
        l.push(t(" ", "cur"));
      }
      return l;
    });
  }
  const wide = w >= 60;
  const lw = 14;
  const dis = state === "disabled";
  const o: Line[] = [];
  p.fields.forEach((f, i) => {
    const on = p.focused === i && !dis;
    const v = fieldValue(f, m);
    const shown = v === "" ? (f.placeholder ?? "") : v;
    const vc = dis ? "dd" : v === "" ? "d" : "i";
    const arrow = t(on ? "❯ " : "  ", on ? "ac" : "");
    if (wide) {
      const r0: Line = [arrow, t(ps(f.label, lw), on ? "b" : "d"), t(shown, vc)];
      if (on && state !== "saving") r0.push(t(" ", "cur"));
      const r = fit(r0, w);
      o.push(on ? sel(r) : r);
    } else {
      o.push(fit([arrow, t(f.label, on ? "b" : "d")], w));
      const r = fit([sp(4), t(shown, vc)], w);
      o.push(on ? sel(r) : r);
    }
    if (f.error != null) o.push(...errPara(f.error, w, m, [sp(wide ? lw + 2 : 4)]));
  });
  if (submit) {
    o.push(
      state === "saving"
        ? [sp(2), spin("lv"), t(` ${p.busy ?? ""}`, "d")]
        : [sp(2), t(`[ ${p.submit ?? "Save"} ]`, dis ? "dd" : "b"), dis ? t(`  ${p.reason ?? ""}`, "d") : sp(0)],
    );
  }
  return o;
}

// ── 22 · stack / section ────────────────────────────────────────────────────

/** A titled group of calls. */
export interface StackView {
  title: string;
  count?: string | null;
  blocks?: Block[];
}

/** A rule with the title, then the calls under it. */
export function stack(p: StackView, w: number, m: boolean): Item[] {
  const o: Line[] = [rule(w, [t(p.title, "b")], p.count != null ? [t(p.count, "d")] : null, "dd", "─")];
  const bs = p.blocks ?? [];
  if (bs.length === 0) o.push([sp(2), t("no calls yet", "d")]);
  else o.push(...blocks(bs, w, m));
  return out(o);
}

// ── 23 · list ───────────────────────────────────────────────────────────────

/** A list item. */
export interface ListItemV {
  label: string;
  detail?: string;
  disabled?: boolean;
}

/** A navigable list. */
export interface ListView {
  items?: ListItemV[];
  selected?: number;
  /** `ready`, `loading`, `empty`, `error`, `disabled`; `ready` when absent. */
  state?: string;
  note?: string | null;
  error?: string | null;
}

/** `❯` and a band on the cursor; disabled rows dim with their reason. */
export function list(p: ListView, w: number, m: boolean): Item[] {
  const state = p.state ?? "ready";
  if (state === "empty") return out([[sp(2), t(p.note ?? "", "d")]]);
  const disAll = state === "disabled";
  const lw = w >= 60 ? 16 : 13;
  const selected = p.selected ?? 0;
  const o: Line[] = (p.items ?? []).map((it, i) => {
    const on = i === selected && !it.disabled && !disAll;
    const off = (it.disabled ?? false) || disAll;
    const l = fit(
      [t(on ? "❯ " : "  ", on ? "ac" : ""), t(ps(it.label, lw), off ? "dd" : on ? "b" : "i"), t(it.detail ?? "", off ? "dd" : "d")],
      w,
    );
    return on ? sel(l) : l;
  });
  if (state === "loading") o.push([sp(2), spin("d"), t(` ${p.note ?? ""}`, "d")]);
  else if (state === "error") o.push(...errPara(p.error ?? "", w, m, [sp(2)]));
  return out(o);
}

// ── 24 · button ─────────────────────────────────────────────────────────────

/** A button. */
export interface ButtonV {
  label: string;
  primary?: boolean;
  busy?: string | null;
  disabled?: boolean;
}

/** A row of buttons. */
export interface ButtonView {
  buttons: ButtonV[];
  focused?: number | null;
  pressed?: number | null;
  error?: string | null;
  note?: string | null;
}

/** `[ Label ]`s; focus fills one with the accent. */
export function button(p: ButtonView, w: number, m: boolean): Item[] {
  const l: Line = [];
  p.buttons.forEach((b, i) => {
    if (i > 0) l.push(sp(2));
    if (p.focused === i) {
      l.push(t(`[ ${b.label} ]`, "btn"));
    } else if (p.pressed === i) {
      l.push(t("[ ", "dd"), spin("ac"), t(` ${b.busy ?? ""} `, "d"), t(" ]", "dd"));
    } else {
      const c = b.disabled ? "dd" : b.primary ? "b" : "i";
      l.push(t("[ ", "dd"), t(b.label, c), t(" ]", "dd"));
    }
  });
  const o: Line[] = [fit(l, w)];
  if (p.error != null) o.push(...errPara(p.error, w, m, []));
  else if (p.note != null) o.push([t(p.note, "d")]);
  return out(o);
}

// ── 25 · command ────────────────────────────────────────────────────────────

/** An output line: text, or `[text, class]`. */
export type OutLine = string | [string, string];

function parts(x: OutLine, dflt: string): [string, string] {
  return typeof x === "string" ? [x, dflt] : [x[0], x[1]];
}

/** A shell line. */
export interface CommandView {
  cmd: string;
  /** `running`, `ok`, `error`, `blocked`; `running` when absent. */
  state?: string;
  status?: string;
  output?: OutLine[];
  note?: string | null;
  selected?: boolean;
}

/** `$ command`, the output tail, exit status and time. */
export function command(p: CommandView, w: number, m: boolean): Item[] {
  const state = p.state ?? "running";
  const status = p.status ?? "";
  const output = p.output ?? [];
  const st: Line =
    state === "running"
      ? [spin("lv"), t(` ${status}`, "lv")]
      : state === "error"
        ? [g(m, "✗", "exit 1", "er"), t(` ${status}`, "er")]
        : state === "blocked"
          ? [t(status, "d")]
          : [g(m, "✓", "exit 0", "ok"), t(` ${status}`, "d")];
  let hd = lr([t("$ ", "d"), t(p.cmd, "b")], st, w, true);
  if (p.selected) hd = sel(hd);
  const o: Line[] = [hd];
  if (p.note != null) {
    o.push(...para([sp(2)], p.note, w, "d", null));
    return out(o);
  }
  if (output.length === 0) o.push(fit([t("  ", ""), t("(no output)", "d")], w));
  const run = state === "running";
  output.forEach((x, i) => {
    const [text, c] = parts(x, "d2");
    if (run && i + 1 === output.length) o.push([sp(2), t(text, c), t(" ", "cur")]);
    else o.push(fit([t("  ", ""), t(text, c)], w));
  });
  if (p.selected) o.push(keys("ctrl+o full output|r rerun|c copy", w, 2));
  return out(o);
}

// ── 26 · collapsible ────────────────────────────────────────────────────────

/** A titled group that opens and closes. */
export interface CollapsibleView {
  title: string;
  count?: string;
  open?: boolean;
  /** `ready`, `loading`, `empty`, `error`, `disabled`; `ready` when absent. */
  state?: string;
  body?: OutLine[];
  note?: string | null;
  selected?: boolean;
}

/** `▸ Title  count`, one row closed. */
export function collapsible(p: CollapsibleView, w: number, m: boolean): Item[] {
  let o: Line[];
  switch (p.state ?? "ready") {
    case "loading":
      o = [fit([t("▾ ", "d"), t(p.title, "i"), t("  ", ""), spin("d"), t(" loading", "d")], w)];
      break;
    case "empty":
      o = [fit([t("▸ ", "dd"), t(p.title, "d"), t("  empty", "d")], w)];
      break;
    case "error":
      o = [fit([t("▾ ", "d"), t(p.title, "i")], w), ...errPara(p.note ?? "", w, m, [sp(2)])];
      break;
    case "disabled":
      o = [fit([t("▸ ", "dd"), t(p.title, "dd"), t(`  ${p.note ?? ""}`, "d")], w)];
      break;
    default: {
      let hd = fit([t(p.open ? "▾ " : "▸ ", "d"), t(p.title, "i"), t(`  ${p.count ?? ""}`, "d")], w);
      if (p.selected) hd = sel(hd);
      o = [hd];
      if (p.open) {
        for (const x of p.body ?? []) {
          const [text, c] = parts(x, "d2");
          o.push([t("│ ", "dd"), t(text, c)]);
        }
      }
    }
  }
  return out(o);
}

// ── 27 · custom ─────────────────────────────────────────────────────────────

/** An extension's node, drawn by its fallback. */
export interface CustomView {
  ns: string;
  fallback?: Runs[];
  props?: [string, string][];
  /** `fallback`, `loading`, `error`, `disabled`; `fallback` when absent. */
  state?: string;
  note?: string | null;
  keys?: string | null;
}

/** A dashed box titled with the namespace. */
export function custom(p: CustomView, w: number, m: boolean): Item[] {
  const state = p.state ?? "fallback";
  const focused = p.keys != null;
  const c = focused ? (m ? "i" : "ac") : state === "error" ? "er" : "dd";
  const fb = p.fallback ?? [];
  const body: Line[] =
    fb.length === 0
      ? [...(p.props ?? []).map(([k, v]): Line => [t(`${k} `, "d"), t(v, "i")]), [t("(no fallback supplied · showing props)", "d")]]
      : fb.map(runs);
  const note = p.note ?? "";
  if (state === "loading") body.push([spin("d"), t(` ${note}`, "d")]);
  else if (state === "error") body.push(...errPara(note, w - 4, m, []));
  else if (state === "disabled") body.push([t(note, "d")]);
  if (p.keys != null) body.push(keys(p.keys, w - 4, 0));
  return out(boxed(body, w, { k: "dashed", t: [t(p.ns, "d")], r: [t("ext", "d")], c }));
}
