/**
 * From what the host sent to what the design draws — port of
 * `harness/clients/cells/src/from.rs`.
 *
 * The protocol carries surfaces, turns and UI nodes; the design draws
 * elements. This is the one place a TypeScript client turns the first into
 * the second, so two clients cannot map a diff or a tool call differently.
 * Only types are imported from `@getorrery/client` and `@getorrery/protocol`: this
 * package stays pure drawing.
 */

import type { SurfaceView, TurnView } from "@getorrery/client";
import type { Field, Status, Surface, SurfaceKind, TextStyle, TreeNode, TurnMeta, UiDoc } from "@getorrery/protocol";

import { type Item, type Line, flow, flowItems, g, hfit, items, keys, para, res, rule, soft, sp, t, tr, user, sel } from "./cells";
import { type Block, type OutcomeKind, type ToolSt, blocks } from "./el/block";
import { type FoldView, fold } from "./el/chrome";
import * as content from "./el/content";
import { render as renderMarkdown } from "./el/markdown";
import * as open from "./open";
import { BadProps, render } from "./el/mod";

/**
 * What the client knows about a surface that the host does not: the cursor
 * in a question, the focused field, whether a tool call is expanded.
 */
export interface Local {
  /** The choice under the cursor in a question. */
  choice?: number | null;
  /** The field with focus in a form, and what is typed in it. */
  field?: [number, string] | null;
  /** A tool call's whole result, not its preview. */
  expanded?: boolean;
  /** The row under the cursor in a list or table. */
  row?: number | null;
  /** How long a tool call took, or has run: `0.4s`. */
  dur?: string | null;
}

function textStyle(s: TextStyle | null | undefined): string {
  switch (s) {
    case "muted":
      return "dim";
    case "emphasis":
    case "code":
      return "accent";
    case "error":
      return "error";
    case "success":
      return "success";
    case "warning":
      return "warning";
    default:
      return "normal";
  }
}

function cellClass(s: TextStyle | null | undefined): string | null {
  switch (s) {
    case "muted":
      return "d";
    case "emphasis":
      return "b";
    case "code":
      return "ac";
    case "error":
      return "er";
    case "success":
      return "ok";
    case "warning":
      return "at";
    default:
      return null;
  }
}

function taskState(s: Status): string {
  switch (s) {
    case "running":
      return "active";
    case "done":
      return "done";
    case "failed":
      return "failed";
    case "cancelled":
      return "skipped";
    default:
      return "pending";
  }
}

function treeNode(n: TreeNode): content.TreeNodeV {
  const children = n.children ?? [];
  return {
    label: n.label,
    meta: !n.expanded && children.length > 0 ? String(children.length) : null,
    dir: children.length > 0 || n.expanded,
    expanded: n.expanded,
    children: children.map(treeNode),
    state: n.expanded && children.length === 0 ? "empty" : "ready",
    error: null,
    disabled: false,
    selected: false,
  };
}

/** Model prose, markdown, under a `●` gutter; the caret after it while it streams. */
export function proseMd(src: string, streaming: boolean, w: number, m: boolean): Line[] {
  const body = renderMarkdown(src.replace(/\n+$/, ""), Math.max(w - 2, 0), m, streaming, null);
  const o: Line[] = [];
  body.forEach((l, i) => {
    o.push(...flow([i === 0 ? t("● ", "i") : sp(2), ...l], w));
  });
  return o;
}

/** Keys sorted, as `serde_json`'s map orders them. */
function sorted(o: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const k of Object.keys(o).sort()) out[k] = o[k];
  return out;
}

/**
 * A tool call's argument summary: the first string argument (a path, a
 * command), else the arguments compacted.
 */
export function argsSummary(raw0: string): string {
  const raw = raw0.trim();
  let v: unknown;
  try {
    v = JSON.parse(raw);
  } catch {
    return raw.split("\n")[0] ?? "";
  }
  if (v !== null && typeof v === "object" && !Array.isArray(v)) {
    const o = sorted(v as Record<string, unknown>);
    for (const x of Object.values(o)) if (typeof x === "string") return x.split("\n")[0] ?? "";
    return JSON.stringify(o);
  }
  return JSON.stringify(v);
}

/** How many result rows a folded tool call previews. Decision 0024 folds a call to its head row alone. */
export const PREVIEW_ROWS = 3;

/** The class of the zero-width mark a foldable surface's first row carries: `fold:<surface id>`. */
export const FOLD_MARK = "fold:";

/** The surface id a row's fold mark names, when it has one. */
export function foldMark(l: Line): string | null {
  for (const s of l) {
    if (s.k !== "t" || s.text !== "") continue;
    const k = s.cls.split(/\s+/).find((c) => c.startsWith(FOLD_MARK) && c.length > FOLD_MARK.length);
    if (k !== undefined) return k.slice(FOLD_MARK.length);
  }
  return null;
}

/** A tool's short name for its line: `builtin.bash` is `bash`. */
export function toolName(name: string): string {
  return name.startsWith("builtin.") ? name.slice("builtin.".length) : name;
}

/** A tool's word on its line: core's `skill.load` is `Skill` and `tools.search` is `Search` (board H2-Agent-13); anything else, its short name. */
export function toolLabel(name: string): string {
  return name === "skill.load" ? "Skill" : name === "tools.search" ? "Search" : toolName(name);
}

/**
 * A call's main argument, for its one line (decision 0024): `bash` → the
 * command, `read` / `write` / `edit` → the path, `glob` / `grep` → the
 * pattern, a skill's load → its name, a search → its query, anything else →
 * its first string argument. First line only.
 */
export function mainArg(name: string, raw: string): string {
  const short = toolName(name);
  const key =
    short === "bash"
      ? "command"
      : short === "read" || short === "write" || short === "edit"
        ? "path"
        : short === "glob" || short === "grep"
          ? "pattern"
          : short === "skill.load"
            ? "name"
            : short === "tools.search"
              ? "query"
              : null;
  if (key !== null) {
    try {
      const v = JSON.parse(raw.trim()) as unknown;
      if (v !== null && typeof v === "object" && !Array.isArray(v)) {
        const x = (v as Record<string, unknown>)[key];
        if (typeof x === "string") return x.split("\n")[0] ?? "";
      }
    } catch {
      // Not JSON: the summary below takes its first line.
    }
  }
  return argsSummary(raw);
}

function linesOf(its: Item[]): Line[] {
  const o: Line[] = [];
  for (const i of its) if (i.k === "line") o.push(i.line);
  return o;
}

/**
 * A tool call: its head row, then its result under `⎿`. A note says what
 * happened to the context, folded or not; it takes the `⎿` when nothing else
 * has, but a cut sits under the preview it speaks of.
 */
export function toolCall(name: string, status: Status | null | undefined, children: Surface[], local: Local, w: number, m: boolean, note?: SurfaceView["note"]): Line[] {
  const first = children[0]?.kind;
  const raw = first?.t === "text" ? first.value : "";
  const args = mainArg(name, raw);
  const st: ToolSt =
    status == null || status === "running" || status === "pending"
      ? "run"
      : status === "failed"
        ? "err"
        : status === "cancelled"
          ? "deny"
          : "ok";
  const o = blocks([{ b: "tool", name: toolLabel(name), args, st, dur: local.dur ?? null, sel: false }], w, m);
  const head = o.length;
  const c = st === "err" ? "er" : "d";
  const open = local.expanded === true;
  if (open && raw.trim() !== "") for (const l of raw.trim().split(/\r?\n/)) o.push(...para([sp(4)], l, w, "dd", null));
  children.slice(1).forEach((r, k) => {
    // Folded, a call is its head row: its output is not laid out.
    const agent = r.kind.t === "custom" && r.kind.kind === AGENT_RESULT_KIND;
    if (!open && !agent) return;
    if (r.kind.t === "text") {
      const lines = r.kind.value.replace(/\s+$/, "").split(/\r?\n/);
      const all = r.kind.value.trim() === "" ? [] : lines;
      const cls = cellClass(r.kind.style) ?? c;
      all.forEach((l, i) => o.push(...res(l, w, cls, i === 0 && k === 0)));
    } else if (r.kind.t === "custom" && r.kind.kind === AGENT_RESULT_KIND) {
      // An attached agent's result unfolds with its call (decision 0021).
      agentResult(r.kind.payload, local.expanded === true, Math.max(w - 4, 0)).forEach((l, i) => {
        // Its header opens the same fold as the call's line: an unnamed mark the turn names (see `marked`).
        const lead: Line = i === 0 ? [t("", FOLD_MARK)] : [];
        o.push([...lead, t(i === 0 && k === 0 ? "  ⎿ " : "    ", "dd"), ...l]);
      });
    } else {
      surfaceLines(r, {}, Math.max(w - 4, 0), m).forEach((l, i) => {
        o.push([t(i === 0 && k === 0 ? "  ⎿ " : "    ", "dd"), ...l]);
      });
    }
  });
  if (note != null) {
    const elbow = o.length === head && note.kind !== "cut";
    o.push([t(elbow ? "  ⎿ " : "    ", "dd"), t(tr(w >= 64 ? note.text : note.short, Math.max(w - 4, 0)), "d")]);
  }
  return o;
}

/** A foldable surface's rows, the first carrying the zero-width fold mark that names it. */
function marked(rows: Line[], id: string): Line[] {
  const named = `${FOLD_MARK}${id}`;
  // Rows inside it that open the same fold carry an unnamed mark: name it.
  const out = rows.map((row) => row.map((s) => (s.k === "t" && s.text === "" && s.cls === FOLD_MARK ? t("", named) : s)));
  if (out.length > 0 && foldMark(out[0]!) === null) out[0] = [t("", named), ...out[0]!];
  return out;
}

/** The custom surface kind the host uses for input that joined a run. */
export const STEER_KIND = "orrery.steer";

/**
 * The custom surface kind an attached agent's result is (decision 0021):
 * `{ name, state, ms, text }`, drawn folded — `▸ code-reviewer · done · 12s` —
 * over the first line of what it said; unfolded, all of it.
 */
export const AGENT_RESULT_KIND = "orrery.agent-result";

/** An attached agent's result, folded or not. */
function agentResult(payload: unknown, expanded: boolean, w: number): Line[] {
  const p = (payload ?? {}) as { name?: string; state?: string; ms?: number; text?: string };
  const state = p.state ?? "";
  const elapsed = typeof p.ms === "number" ? ` · ${took(p.ms)}` : "";
  // While it runs the block is `● name · running` over its step; stopped,
  // `■ name · stopped`; ended, its result, folded (decision 0025: one block
  // from spawn to end). The state is always a word, for no colour.
  const fold = expanded ? "▾ " : "▸ ";
  const [mark, markCls, cls, shown] =
    state === "running"
      ? ["● ", "lv", "d", ""]
      : state === "stopped" || state === "cancelled"
        ? ["■ ", "dd", "d", elapsed]
        : [fold, "dd", state === "done" ? "d" : "er", elapsed];
  const o: Line[] = [[t(mark, markCls), t(p.name ?? "", "b"), t(` · ${state}${shown}`, cls)]];
  if (state === "running") {
    const step = (p.text ?? "").trim().split("\n")[0] ?? "";
    if (step !== "") o.push([sp(2), t(tr(step, Math.max(w - 2, 0)), "d")]);
    return o;
  }
  const lines = (p.text ?? "").trimEnd().split("\n").filter((l, i, all) => all.length > 1 || l !== "");
  const cap = expanded ? lines.length : 1;
  for (const l of lines.slice(0, cap)) o.push([sp(2), t(tr(l, Math.max(w - 2, 0)), "d")]);
  if (lines.length > cap) o.push([sp(2), t(`+${lines.length - cap} lines · ctrl+o`, "dd")]);
  return o;
}

/** A surface as the element that draws its kind. */
export { propsEntries, propsText, textForm } from "./open";

export function surfaceLines(s: Surface, local: Local, w: number, m: boolean): Line[] {
  return soft(() => linesOf(flowItems(surfaceItems(s, local, w, m), w)));
}

function surfaceItems(s: Surface, local: Local, w: number, m: boolean): Item[] {
  const k: SurfaceKind = s.kind;
  switch (k.t) {
    case "text":
      return content.text({ items: [{ value: k.value, style: textStyle(k.style) }], caret: false }, w, m);
    case "markdown":
      return items(proseMd(k.value, !k.complete, w, m));
    case "table": {
      const rows = k.rows ?? [];
      const widths = k.columns.map((h, j) =>
        Math.min(Math.max(Array.from(h).length, ...rows.map((r) => (r[j] ? Array.from(r[j]!.text).length : 0))), 40),
      );
      return content.table(
        {
          columns: k.columns.map((h, j) => ({ label: h, width: widths[j]!, align: null, priority: j, flex: j === 0, trim_left: j === 0 })),
          rows: rows.map((r) => ({
            cells: r.map((c): content.CellV => {
              const cls = cellClass(c.style);
              return cls != null ? [c.text, cls] : c.text;
            }),
            disabled: false,
          })),
          sort: null,
          selected: local.row ?? null,
          column: null,
          state: "ready",
          note: null,
          error: null,
        },
        w,
        m,
      );
    }
    case "tree":
      return content.tree({ nodes: (k.nodes ?? []).map(treeNode) }, w, m);
    case "diff": {
      let add = 0;
      let del = 0;
      const hs: content.HunkV[] = (k.hunks ?? []).map((h) => {
        let old = h.old_start;
        let nw = h.new_start;
        const lines = (h.lines ?? []).map((l): content.DiffLineV => {
          let n: number;
          let sign: string;
          if (l.kind === "add") {
            add += 1;
            nw += 1;
            n = nw - 1;
            sign = "+";
          } else if (l.kind === "remove") {
            del += 1;
            old += 1;
            n = old - 1;
            sign = "-";
          } else {
            old += 1;
            nw += 1;
            n = nw - 1;
            sign = " ";
          }
          return { n: String(n), sign, text: l.text };
        });
        return { header: `@@ -${h.old_start},${h.old_lines} +${h.new_start},${h.new_lines} @@`, context: "", lines };
      });
      return content.diff(
        {
          path: k.path,
          add,
          del,
          state: hs.length === 0 ? "empty" : s.status === "running" ? "streaming" : "ready",
          hunks: hs,
          selected: null,
          error: null,
          summaries: [],
        },
        w,
        m,
      );
    }
    case "progress":
      return content.progress(
        {
          label: k.label,
          done: k.done ?? 0,
          total: k.total ?? null,
          state: s.status === "failed" ? "error" : "running",
          note: k.total == null ? "working" : null,
          error: null,
        },
        w,
        m,
      );
    case "stream":
      return content.stream(
        {
          name: k.id,
          channel: "stdout",
          state:
            s.status == null || s.status === "running" || s.status === "pending"
              ? "empty"
              : s.status === "failed"
                ? "error"
                : "closed",
          status: "",
          lines: [],
          note: null,
          selected: false,
        },
        w,
        m,
      );
    case "task":
      return content.task(
        { items: (k.items ?? []).map((i) => ({ text: i.label, state: taskState(i.status), note: null })), selected: null, working: null },
        w,
        m,
      );
    case "question": {
      const choices = k.choices ?? [];
      const dflt = k.default ?? null;
      const at = dflt != null ? choices.findIndex((c) => c.value === dflt) : -1;
      return content.question(
        {
          prompt: k.prompt,
          choices: choices.map((c) => ({ label: c.label, hint: dflt === c.value ? "default" : null })),
          selected: local.choice ?? (at >= 0 ? at : 0),
          countdown: null,
          error: null,
          answered: null,
        },
        w,
        m,
      );
    }
    case "form":
      return content.form(formView(k.fields ?? [], k.submit, local), w, m);
    case "stack": {
      const o: Line[] = [];
      if (k.title != null) o.push(rule(w, [t(k.title, "b")], null, "dd", "─"));
      if (!k.collapsed) for (const c of k.children ?? []) o.push(...surfaceLines(c, local, w, m));
      return items(o);
    }
    case "custom": {
      // Input that joined the running turn (decision 0008): `↳ steer: …`
      // (L2·16), or `⎿ queued: …` for a task that runs next.
      if (k.kind === AGENT_RESULT_KIND) return items(agentResult(k.payload, local.expanded === true, w));
      if (k.kind === STEER_KIND) {
        const p = (k.payload ?? {}) as { text?: string; target?: string };
        const text = p.text ?? "";
        const b: Block = p.target === "queue" ? { b: "queued", text } : { b: "steer", text, pending: false };
        return items(blocks([b], w, m));
      }
      // The client's own component first (decision 0093).
      const own = customLines(k.kind, k.payload, w);
      if (own) return items(own);
      // Without a fallback, the payload's props as `key value` lines
      // (decision 0086).
      const rows = (k.fallback ? surfaceLines(k.fallback, local, Math.max(w - 4, 0), m) : []).map((l) => {
        const r: [string, string][] = [];
        for (const s of l) if (s.k === "t") r.push([s.text, s.cls]);
        return r;
      });
      const props = k.fallback ? [] : open.propsEntries(k.payload);
      return content.custom({ ns: k.kind, fallback: rows, props, state: "fallback", note: null, keys: null }, w, m);
    }
    case "chart":
      return items(open.chart(k, w, m));
    case "raster":
      return items(open.raster(k, w, m));
    case "image":
      return items(open.image(k, w, m));
    default:
      // A kind newer than this build: its text form (decision 0086).
      return items(open.textForm(s).split("\n").map((l): Line => [t(l, "i")]));
  }
}

/**
 * How a client draws its own `custom` kinds (decision 0093): the rows for a
 * kind's props at a width, null for a kind it does not know. The port of the
 * crate's `catalog::CustomDraw`.
 */
export type CustomDraw = (kind: string, props: Record<string, unknown>, w: number) => Line[] | null | undefined;

let customDraw: CustomDraw | null = null;

/**
 * Install the client's own components: every `custom` surface of a kind it
 * draws is drawn by it, at the width it is given (a stack's child at the
 * child's), with its own classes. One per process; null removes it.
 */
export function setCustomDraw(f: CustomDraw | null): void {
  customDraw = f;
}

/** The installed hook's rows for `kind`, each cut to `w`; null when it does not draw `kind`. */
export function customLines(kind: string, props: unknown, w: number): Line[] | null {
  const rows = customDraw?.(kind, (props ?? {}) as Record<string, unknown>, w);
  return rows ? rows.map((l) => hfit(l, w)) : null;
}

/** A form surface's view model, with the client's focus and typing. */
export function formView(fields: Field[], submit: string, local: Local): content.FormView {
  return {
    fields: fields.map((f, i): content.FieldV => {
      // Nothing typed yet shows the field's pre-filled value: it is what
      // Enter keeps (decision 0020, `x-seed`).
      const typed = local.field != null && local.field[0] === i && local.field[1] !== "" ? local.field[1] : null;
      const value = typed ?? f.default ?? "";
      let kind = "text";
      let options: content.Opt[] = [];
      if (f.kind.t === "secret") kind = "secret";
      else if (f.kind.t === "bool") {
        kind = "confirm";
        options = [
          { label: "yes", on: value === "true" },
          { label: "no", on: value !== "true" },
        ];
      } else if (f.kind.t === "choice") kind = "select";
      return { label: f.label, kind, value, options, placeholder: "", short: null, error: null };
    }),
    focused: local.field != null ? local.field[0] : null,
    state: "editing",
    submit,
    busy: null,
    reason: null,
  };
}

/** A turn's rows: the prompt, the reasoning fold, what came back, the outcome. */
export interface TurnOpts {
  /** The line that started it. */
  echo?: string | null;
  /** Its reasoning is open. */
  foldOpen?: boolean;
  /** The clock now, for a fold still thinking. */
  nowMs?: number;
  /** The host's facts about it. */
  meta?: TurnMeta | null;
  /** A surface not drawn here (the dock has it). */
  hidden?: string | null;
  /** Per-surface client state, by surface id. */
  local?: ((id: string) => Local) | null;
  /** The prompt is selected: banded, the actions under it. */
  selected?: boolean;
  /**
   * Close a turn that ended well with its outcome line. A prompt's turn
   * does; a command's says how it ended itself.
   */
  outcome?: boolean;
  /** The surfaces attached under a finished tool row or answer (decision 0124 §3), drawn by the client from `/site`. */
  attach?: ((place: "after.tool" | "after.message", site: Record<string, unknown>) => Line[]) | null;
}

function money(micro: number): string {
  return usd(micro);
}

/** Micro-USD as a person reads it (decision 0019): two decimals, or four under a cent, so a real cost never reads `$0.00`. */
export function usd(micro: number): string {
  const dollars = micro / 1_000_000;
  return micro > 0 && micro < 10_000 ? `$${dollars.toFixed(4)}` : `$${dollars.toFixed(2)}`;
}

/** `1.2k`, `41.2k`, `340`. */
export function kilo(n: number): string {
  return n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n);
}

/** A tool call's duration: `0.4s`, `12s`, `1m 5s`. */
export function dur(ms: number): string {
  return ms < 10_000 ? `${(ms / 1000).toFixed(1)}s` : took(ms);
}

/** `4s`, `1m 52s`, `1h 12m`. */
export function took(ms: number): string {
  const s = Math.floor(ms / 1000);
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}

/** The outcome line's detail: time, tools, tokens, cost. */
export function outcomeDetail(meta: TurnMeta | null | undefined, tools: number): string {
  const parts: string[] = [];
  if (meta?.ms != null) parts.push(took(meta.ms));
  const n = meta?.tools ?? tools;
  parts.push(`${n} tool${n === 1 ? "" : "s"}`);
  if (meta?.tokens != null && meta.tokens > 0) parts.push(`${kilo(meta.tokens)} tok`);
  if (meta?.micro_usd != null) parts.push(money(meta.micro_usd));
  return parts.join(" · ");
}

/** Whether a stack is a tool call: its first child is the arguments, as code. */
export function isToolCall(children: Surface[] | undefined): boolean {
  const k = children?.[0]?.kind;
  return k?.t === "text" && k.style === "code";
}

/**
 * A finished tool row's `/site` (decision 0124 §3, `extend/mods.md`): what an
 * `after.tool` surface under it binds. `null` while the call runs. `took` is
 * the row's duration text, when the client knows it.
 */
export function toolSite(s: SurfaceView, took: string | null): Record<string, unknown> | null {
  const k = s.kind;
  if (k.t !== "stack" || k.title == null || !isToolCall(k.children)) return null;
  if (s.status !== "done" && s.status !== "failed") return null;
  const kids = k.children ?? [];
  const output = kids[1] ? open.textForm(kids[1]) : "";
  // A command's exit code: its failure's `exit-<n>`, else an `exit <n>` last line, else 0 once it succeeded.
  const coded = /^exit-(-?\d+)$/.exec(s.code ?? "");
  const lastExit = output.split("\n").reverse().map((l) => /^exit (-?\d+)$/.exec(l.trim())).find((x) => x !== null);
  return {
    tool: k.title,
    status: s.status === "done" ? "ok" : "failed",
    exit: coded ? Number(coded[1]) : lastExit ? Number(lastExit[1]) : s.status === "done" ? 0 : null,
    took,
    output: Array.from(output).slice(0, 2000).join(""),
  };
}

/** A settled turn's `/site` under its answer: what an `after.message` surface binds. `null` until it settles, or with no answer. */
export function messageSite(tv: TurnView, tools: number): Record<string, unknown> | null {
  if (!tv.settled) return null;
  const last = [...tv.surfaces].reverse().find((s) => s.kind.t === "markdown" || s.kind.t === "text");
  if (!last) return null;
  const text = String((last.kind as { value?: string }).value ?? "");
  return { text: Array.from(text).slice(0, 4000).join(""), words: text.split(/\s+/).filter((x) => x !== "").length, tools, turn: tv.id };
}

/** Whether an `after.tool` `match` names `tool`: the name, its last part (`bash` for `builtin.bash`), or a `*` glob of either, as ratatui. */
export function toolMatches(pat: string, tool: string): boolean {
  const last = tool.split(".").pop() ?? tool;
  const re = new RegExp(`^${pat.split("*").map((x) => x.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*")}$`);
  return re.test(tool) || re.test(last);
}

/** A turn as rows at `w` columns. */
export function turn(tv: TurnView, o: TurnOpts, w: number, m: boolean): Line[] {
  const out: Line[] = [];
  const lastEmpty = () => out.length > 0 && out[out.length - 1]!.length === 0;
  if (o.echo != null) {
    const u = user(o.echo, w);
    out.push(...(o.selected ? u.map(sel) : u));
    out.push([]);
  }
  const r = tv.reasoning;
  if (r) {
    const now = o.nowMs ?? 0;
    const thought = r.started_ms !== null && r.ended_ms !== null ? Math.max(0, r.ended_ms - r.started_ms) : null;
    const secs =
      r.complete && thought !== null ? Math.floor(thought / 1000) : r.started_ms === null ? 0 : Math.floor(Math.max(0, now - r.started_ms) / 1000);
    const f: FoldView = { state: r.complete ? "done" : "streaming", seconds: secs, open: o.foldOpen ?? false, selected: false, text: r.text.trim(), rows: null };
    out.push(...linesOf(soft(() => fold(f, w, m))));
  }
  let tools = 0;
  const visible = tv.surfaces.filter((s) => s.id !== o.hidden);
  visible.forEach((s: SurfaceView, i) => {
    const local = o.local ? o.local(s.id) : {};
    if (i > 0 || (r !== undefined && out.length > 0 && out[out.length - 1]!.length > 0)) {
      if (!lastEmpty()) out.push([]);
    }
    const k = s.kind;
    if (k.t === "stack" && k.title != null && isToolCall(k.children)) {
      tools += 1;
      out.push(...marked(toolCall(k.title, s.status, k.children ?? [], local, w, m, s.note), s.id));
      const site = o.attach ? toolSite(s, local.dur ?? null) : null;
      if (o.attach && site) out.push(...o.attach("after.tool", site));
    } else if (k.t === "custom" && k.kind === AGENT_RESULT_KIND) {
      out.push(...marked(surfaceLines({ id: null, status: s.status, kind: k }, local, w, m), s.id));
    } else {
      out.push(...surfaceLines({ id: null, status: s.status, kind: k }, local, w, m));
    }
  });
  const msite = o.attach ? messageSite(tv, tools) : null;
  if (o.attach && msite) out.push(...o.attach("after.message", msite));
  const quiet = !o.outcome && !tv.cancelled && tv.error === null;
  if (tv.settled && !quiet) {
    if (!lastEmpty()) out.push([]);
    let k: OutcomeKind;
    let detail: string;
    if (tv.cancelled) {
      k = "interrupted";
      detail = outcomeDetail(o.meta, tools);
    } else if (tv.error !== null) {
      k = "error";
      detail = tv.error.message;
    } else {
      k = "done";
      detail = outcomeDetail(o.meta, tools);
    }
    const b: Block = { b: "outcome", k, detail };
    out.push(...blocks([b], w, m));
  }
  if (o.selected) out.push(keys("c copy|r retry|e edit|f fork|esc", w, 2));
  return out;
}

/** Whether a node's props are a finished compaction marker: `ctrl+o` opens it. */
export function isMarker(el: string, props: unknown): boolean {
  if (el !== "compact") return false;
  const state = (props as { state?: unknown } | null | undefined)?.state;
  return state == null || state === "done";
}

/**
 * The newest marker in the thread, when no turn has started since it: what
 * `ctrl+o` opens before a tool call. The ids sort by time: a marker's is
 * `compact-<uuid v7>`, and a turn's is a uuid v7.
 */
export function newestMarker(doc: UiDoc, turns: TurnView[]): string | null {
  const thread = Object.values(doc.nodes).find((n) => n.type === "thread");
  const id = [...(thread?.children ?? [])].reverse().find((c) => {
    const n = doc.nodes[c];
    return n?.type === "element" && isMarker(n.el, n.props);
  });
  if (id === undefined) return null;
  const at = id.startsWith("compact-") ? id.slice("compact-".length) : id;
  return turns.every((x) => x.id < at) ? id : null;
}

/** A node in the thread, with its fold: a finished marker shows its summary while open, and its first row carries the fold mark a click finds. */
export function notice(doc: UiDoc, id: string, cursor: string | null | undefined, open: boolean, w: number, m: boolean): Line[] {
  const n = doc.nodes[id];
  if (n?.type === "element" && isMarker(n.el, n.props)) {
    try {
      return marked(linesOf(render(n.el, { ...(n.props as object), open }, w, m)), id);
    } catch {
      // Props it cannot read: drawn as any other node, which says so.
    }
  }
  return node(doc, id, cursor, w, m);
}

function arrLen(props: Record<string, unknown>, k: string): number | null {
  const v = props[k];
  return Array.isArray(v) ? v.length : null;
}

/**
 * How many options an element offers to choose from, when it is one a person
 * chooses in (decision 0007): the trust answers, the models, the sessions to
 * resume, the servers, the skills, the turns to rewind to, the themes, the
 * forks, the suggestions.
 */
export function options(el: string, props: unknown): number | null {
  const p = (props !== null && typeof props === "object" ? props : {}) as Record<string, unknown>;
  switch (el) {
    case "trust": {
      const n = arrLen(p, "options");
      return n != null && n > 0 ? n : 3;
    }
    case "models": {
      const gs = p["groups"];
      if (!Array.isArray(gs)) return 0;
      let n = 0;
      for (const g0 of gs) {
        const ms = (g0 as { models?: unknown } | null)?.models;
        if (Array.isArray(ms)) n += ms.length;
      }
      return n;
    }
    case "resume":
    case "skills":
      return arrLen(p, "items");
    case "mcp":
      return arrLen(p, "servers");
    // `/extensions`: the rows of the table on screen, or none in the details.
    case "extensions":
      if (p["detail"] != null) return 0;
      return p["view"] === "processes" ? arrLen(p, "procs") : arrLen(p, "rows");
    case "rewind":
    case "tree2":
      return arrLen(p, "turns");
    case "theme":
      return arrLen(p, "themes");
    case "firstrun":
      return arrLen(p, "suggestions");
    case "list":
    case "question":
      return arrLen(p, "items") ?? arrLen(p, "choices");
    default:
      return null;
  }
}

/** An element's props with this client's cursor put in them. */
export function withCursor(el: string, props: unknown, cursor: string | null | undefined): unknown {
  if (cursor == null || !/^\d+$/.test(cursor)) return props;
  // The tasks list (decision 0027) and `/extensions` name their cursor `cursor`.
  if ((el === "tasks" || el === "extensions") && props !== null && typeof props === "object" && !Array.isArray(props)) {
    return { ...(props as Record<string, unknown>), cursor: Number(cursor) };
  }
  if (options(el, props) == null) return props;
  if (props === null || typeof props !== "object" || Array.isArray(props)) return props;
  return { ...(props as Record<string, unknown>), selected: Number(cursor) };
}

/** An overlay's child as rows: as {@link node}, and an element that windows its rows (`/extensions`) is told the `rows` the overlay has and gets the client's own state merged in (`view`: its focus and marks). */
export function overlayNode(doc: UiDoc, id: string, cursor: string | null | undefined, view: Record<string, unknown>, rows: number, w: number, m: boolean): Line[] {
  const n = doc.nodes[id];
  if (n?.type !== "element" || n.el !== "extensions") return node(doc, id, cursor, w, m);
  const p = withCursor(n.el, n.props ?? {}, cursor);
  try {
    return linesOf(render(n.el, p !== null && typeof p === "object" ? { ...(p as Record<string, unknown>), ...view, height: rows } : p, w, m));
  } catch (e) {
    const msg = e instanceof BadProps ? e.message : e instanceof Error ? e.message : String(e);
    return para([g(m, "✗", "error", "er"), sp(1)], msg, w, "er", null);
  }
}

/** A UI node (Tier 2, or an element) as rows. `cursor` is where this client moved a list's cursor. */
export function node(doc: UiDoc, id: string, cursor: string | null | undefined, w: number, m: boolean): Line[] {
  const n = doc.nodes[id];
  if (!n) return [];
  let out: Line[];
  switch (n.type) {
    case "surface":
      out = surfaceLines(n.surface, {}, w, m);
      break;
    case "element":
      try {
        out = linesOf(render(n.el, withCursor(n.el, n.props ?? {}, cursor), w, m));
      } catch (e) {
        const msg = e instanceof BadProps ? e.message : e instanceof Error ? e.message : String(e);
        out = para([g(m, "✗", "error", "er"), sp(1)], msg, w, "er", null);
      }
      break;
    case "list": {
      const it = n.items ?? [];
      const at = cursor ?? n.selected ?? it.find((i) => !i.disabled)?.value ?? null;
      const sl = it.findIndex((i) => i.value === at);
      out = linesOf(
        soft(() =>
          content.list(
            {
              items: it.map((i) => ({ label: i.label, detail: i.detail ?? "", disabled: i.disabled ?? false })),
              selected: sl,
              state: it.length === 0 ? "empty" : "ready",
              note: it.length === 0 ? "nothing to choose" : null,
              error: null,
            },
            w,
            m,
          ),
        ),
      );
      break;
    }
    case "button":
      out = linesOf(
        content.button({ buttons: [{ label: n.label, primary: true, busy: null, disabled: false }], focused: 0, pressed: null, error: null, note: null }, w, m),
      );
      break;
    case "command": {
      const st = n.status;
      out = linesOf(
        soft(() =>
          content.command(
            {
              cmd: n.line,
              state: st === "running" || st === "pending" ? "running" : st === "failed" ? "error" : "ok",
              status: n.exit != null ? `exit ${n.exit}` : "",
              output: (n.output ?? "").split(/\r?\n/).filter((_, i, a) => !(i === a.length - 1 && a[i] === "")).slice(-6),
              note: null,
              selected: false,
            },
            w,
            m,
          ),
        ),
      );
      break;
    }
    case "collapsible":
      out = linesOf(
        content.collapsible({ title: n.title, count: "", open: n.open, state: "ready", body: [], note: null, selected: false }, w, m),
      );
      break;
    default:
      out = [];
  }
  const coll = n.type === "collapsible";
  if ((coll && n.open) || n.type === "surface") {
    const inner = coll ? Math.max(w - 2, 0) : w;
    for (const c of n.children ?? []) {
      let sub = node(doc, c, null, inner, m);
      if (coll) sub = sub.map((l) => [t("│ ", "dd"), ...l]);
      out.push(...sub);
    }
  }
  return out;
}

/** Whether a node's children are drawn by the node itself. */
export function childrenDrawnInline(type: string): boolean {
  return type === "collapsible" || type === "surface";
}
