/**
 * List 2 · Agent work & control: permission mode, the plan card, pinned todos,
 * edit approval, tool call cards, background tasks (`/tasks`), background processes, steering —
 * port of `el/agent.rs`.
 */

import { type Item, type Line, type Seg, boxed, dim, fit, keys, lr, pad, para, pr, ps, res, rule, segWidth, sel, sp, spin, t, user, wrap } from "../cells";
import { proseMd, toolName } from "../from";
import { type Block, type ToolSt, blocks } from "./block";
import { type FooterView, type InputView, footerLines, inputLines, modeBadge, viewState } from "./chrome";
import { type OutLine, type TaskItemV, taskRow } from "./content";
import { arrow, errLines, out, panelHead, warnLines } from "./helpers";

// ── L2·9 · Permission-mode switcher ─────────────────────────────────────────

const MODES = ["default", "accept", "plan", "bypass"];

function modeDesc(m: string): string {
  switch (m) {
    case "accept":
      return "edits apply, commands ask";
    case "plan":
      return "read-only; proposes a plan";
    case "bypass":
      return "nothing asks";
    default:
      return "ask before edits";
  }
}

/** The mode notice over the footer, or every mode. */
export interface ModeView {
  /** `default` when absent. */
  mode?: string;
  next?: string | null;
  /** `changed`, `all`, `error`, `locked`; `changed` when absent. */
  state?: string;
  note?: string | null;
  footer: FooterView;
}

/** shift+tab: a one-row notice naming the mode and the next one. */
export function mode(p: ModeView, w: number, m: boolean): Item[] {
  const state = p.state ?? "changed";
  const cur = p.mode ?? "default";
  if (state === "all") {
    return out(
      MODES.map((x) => {
        const [glyph, c, word] = modeBadge(x);
        return fit([m ? t(`[${word}]`, "b") : t(ps(glyph, 17), `b ${c}`), t(`  ${modeDesc(x)}`, "d")], w);
      }),
    );
  }
  let o: Line[];
  if (state === "error") {
    o = errLines(p.note ?? "", w, m);
  } else if (state === "locked") {
    o = [fit([t(p.note ?? "", "d")], w)];
  } else {
    const [glyph, c, word] = modeBadge(cur);
    let next = p.next;
    if (next == null) {
      const i = Math.max(MODES.indexOf(cur), 0);
      next = MODES[(i + 1) % 4];
    }
    const [ng, , nw] = modeBadge(next);
    o = [
      fit(
        [
          t("mode → ", "d"),
          m ? t(`[${word}]`, "b") : t(glyph, `b ${c}`),
          t(`  ${modeDesc(cur)} · next: `, "d"),
          t(m ? nw : ng, "d2"),
        ],
        w,
      ),
    ];
  }
  o.push(...footerLines(p.footer, w, m));
  return out(o);
}

// ── L2·10 · Plan-mode proposal card ─────────────────────────────────────────

/** The plan the agent proposes in plan mode. */
export interface PlanView {
  steps?: string[];
  selected?: number;
  /** `proposed`, `approving`, `stale`, `rejected`; `proposed` when absent. */
  state?: string;
  note?: string | null;
}

/** Numbered steps and a/e/r in a box titled with the step count. */
export function plan(p: PlanView, w: number, m: boolean): Item[] {
  const steps = p.steps ?? [];
  const state = p.state ?? "proposed";
  const selected = p.selected ?? 0;
  const rows: Line[] = [];
  if (steps.length === 0) {
    rows.push([t("The agent found nothing to change.", "i")]);
    rows.push([t("r ask again · shift+tab leave plan mode", "d")]);
  }
  const rejected = state === "rejected";
  steps.forEach((s, i) => rows.push(...para([t(`${i + 1}. `, "d")], s, w - 4, rejected ? "dd" : "i", null)));
  rows.push([]);
  if (state === "approving") {
    rows.push([spin("lv"), t(" approved · switching to accept edits", "d")]);
  } else if (state === "stale") {
    rows.push(...warnLines(p.note ?? "", w - 4, m, "stale"));
  } else if (state === "rejected") {
    rows.push([t("rejected · your feedback went to the agent", "d")]);
  } else if (steps.length > 0) {
    const l: Line = [];
    (
      [
        ["a", "approve"],
        ["e", "edit"],
        ["r", "reject"],
      ] as const
    ).forEach(([k, lab], i) => {
      if (i > 0) l.push(sp(3));
      if (i === selected) l.push(t("❯ ", "ac"), t(`${k} ${lab}`, "btn"));
      else l.push(sp(2), t(k, "b"), t(` ${lab}`, "i"));
    });
    rows.push(l);
  }
  return out(
    boxed(rows, w, {
      t: [t("Plan", "b ch"), t(` · ${steps.length} steps`, "d")],
      r: [t("⏸ plan mode", "d")],
      c: m ? "i" : "ch",
    }),
  );
}

// ── L2·11 · Pinned todo panel ───────────────────────────────────────────────

/** The agent's task list, pinned in the dock slot. */
export interface TodosView {
  items?: TaskItemV[];
  open?: boolean;
  focused?: boolean;
  working?: string | null;
}

/** A rule with the count; expanded, the items (two per row at ≥64 columns). */
export function todos(p: TodosView, w: number, m: boolean): Item[] {
  const items = p.items ?? [];
  if (items.length === 0) return out([panelHead(w, "Todos", [t("0", "d")], "ctrl+t", false, m), [sp(1), t("no tasks yet", "d")]]);
  const done = items.filter((i) => (i.state ?? "pending") === "done").length;
  const cur = items.find((i) => (i.state ?? "pending") === "active")?.text ?? "";
  const count: Line = [t(`${done}/${items.length}`, "d")];
  if (!p.open) {
    count.push(t(`  ◼ ${cur}`, "i"));
    return out([panelHead(w, "Todos", count, "ctrl+t", p.focused ?? false, m)]);
  }
  const rows: Line[] = [panelHead(w, "Todos", count, "ctrl+t", p.focused ?? false, m)];
  const cw = w >= 64 ? Math.floor((w - 4) / 2) : w - 2;
  const cells = items.map((i) => taskRow(i, cw, m));
  if (w >= 64) {
    for (let k = 0; k < cells.length; k += 2) {
      const l: Line = [sp(1), ...pad([...cells[k]], cw), sp(2)];
      if (cells[k + 1] !== undefined) l.push(...cells[k + 1]);
      rows.push(l);
    }
  } else {
    for (const c of cells) rows.push([sp(1), ...c]);
  }
  if (p.working != null) rows.push([sp(1), spin("ac"), t(` ${cur} · ${p.working}`, "d")]);
  return out(rows);
}

// ── L2·12 · Edit approval ───────────────────────────────────────────────────

/** A proposed hunk. */
export interface ReviewHunk {
  header: string;
  /** `[sign, text]` pairs. */
  lines: [string, string][];
  /** `pending`, `accept`, `reject`; `pending` when absent. */
  decision?: string;
}

/** Proposed edits to one file, per hunk. */
export interface EditApprovalView {
  path: string;
  stat?: string;
  hunks?: ReviewHunk[];
  /** `0` the file header, `n` the n-th hunk. */
  focus?: number;
  /** `review`, `applying`, `error`, `readonly`, `empty`; `review` when absent. */
  state?: string;
  note?: string | null;
}

function decisionMark(d: string, m: boolean): Seg {
  if (m) return d === "accept" ? t("[y]", "b") : d === "reject" ? t("[n]", "b") : t("[ ]", "d");
  return d === "accept" ? t("✓", "ok") : d === "reject" ? t("✗", "er") : t("○", "dd");
}

/** A diff with accept/reject per file and per hunk. */
export function editApproval(p: EditApprovalView, w: number, m: boolean): Item[] {
  const state = p.state ?? "review";
  const focus = p.focus ?? 0;
  if (state === "empty") return out([fit([t(p.path, "b"), t("  no changes proposed", "d")], w)]);
  const fh = lr([t(p.path, "b"), t(`  ${p.stat ?? ""}`, "d")], w >= 60 ? [t("a all · r none", "d")] : [], w, true);
  const note = p.note ?? "";
  if (state === "applying") return out([fh, fit([spin("lv"), t(` ${note}`, "d")], w)]);
  if (state === "error") return out([fh, ...errLines(note, w, m)]);
  let o: Line[] = [focus === 0 ? sel(fh) : fh];
  (p.hunks ?? []).forEach((h, i) => {
    const l = fit([decisionMark(h.decision ?? "pending", m), t(` ${h.header}`, "ch")], w);
    o.push(focus === i + 1 ? sel(l) : l);
    for (const [s, text] of h.lines) {
      const c = s === "+" ? "addb" : "delb";
      wrap(text, w - 4).forEach((x, j) => {
        o.push([sp(2), t(`${j > 0 ? "↪" : s} `, c), t(ps(x, w - 4), c)]);
      });
    }
  });
  if (state === "readonly") {
    o = o.map(dim);
    o.push([t("read-only file · edits are proposals only", "d")]);
    return out(o);
  }
  o.push(keys(focus > 0 ? "y accept hunk|n reject hunk|j next" : "a accept file|r reject file|j next hunk", w, 0));
  return out(o);
}

// ── L2·13 · Tool call card ──────────────────────────────────────────────────

/** A tool call as the thread shows it. */
export interface ToolCardView {
  name: string;
  args?: string;
  state?: ToolSt;
  dur?: string | null;
  output?: OutLine[];
  more?: string | null;
  selected?: boolean;
}

/** The tool card: the head row, `⎿` preview, `+N lines`. */
export function toolcard(p: ToolCardView, w: number, m: boolean): Item[] {
  const st = p.state ?? "ok";
  const o = blocks([{ b: "tool", name: p.name, args: p.args ?? "", st, dur: p.dur ?? null, sel: p.selected ?? false }], w, m);
  const run = st === "run";
  const output = p.output ?? [];
  output.forEach((x, i) => {
    const [text, c] = typeof x === "string" ? [x, "d"] : [x[0], x[1]];
    if (run && i > 0 && i + 1 === output.length) o.push([sp(4), t(text, c), t(" ", "cur")]);
    else o.push(...res(text, w, c, i === 0));
  });
  if (p.more != null) o.push([sp(4), t(p.more, "d")]);
  if (p.selected) o.push(keys("ctrl+o expand|c copy output|r rerun", w, 4));
  return out(o);
}

// ── Tasks (decision 0027) ───────────────────────────────────────────────────
//
// The subagents panel (L2·14) is gone: an attached task is one block in the
// thread, and the background tasks — sub-agents, dev servers, watchers — are a
// count in the footer and this list, which `/tasks` puts in the dock.

/** A task's state: the glyph and its class in colour, the word in mono. */
function runMark(state: string, m: boolean): Seg {
  const marks: Record<string, [string, string]> = {
    done: ["✓", "ok"],
    error: ["✗", "er"],
    failed: ["✗", "er"],
    stopped: ["■", "dd"],
    exited: ["✗", "er"],
    killed: ["■", "dd"],
    lost: ["▲", "at"],
  };
  const [glyph, c] = marks[state] ?? ["●", "lv blink"];
  const word = state in marks ? state : "running";
  return m ? t(`[${word}]`, "b") : t(glyph, c);
}

/** The class a row's `✕` carries, naming the task it stops: a zero-width run just before the `✕`. */
export const STOP_MARK = "stop:";

/** Where a row's `✕` is and the task it stops: its column and the id. */
export function stopMark(l: Line): [number, string] | null {
  let col = 0;
  for (const s of l) {
    if (s.k === "t" && s.text === "") {
      const k = s.cls.split(/\s+/).find((c) => c.startsWith(STOP_MARK) && c.length > STOP_MARK.length);
      if (k !== undefined) return [col, k.slice(STOP_MARK.length)];
    }
    col += segWidth(s);
  }
  return null;
}

/** A background task: a sub-agent or a process. */
export interface TaskRow {
  id: string;
  /** `agent` or `process`. */
  kind?: string;
  label?: string;
  /** `running`, `done`, `stopped`, `killed`, `failed`, `exited`, `lost`. */
  state?: string;
  age?: string;
  port?: number | null;
}

/** `/tasks`: the session's background tasks, in the dock. */
export interface TasksView {
  items?: TaskRow[];
  /** The row under the cursor (the client's). */
  cursor?: number | null;
  selected?: number | null;
}

/** State, kind, label, `:port`, age and `✕` on a running row; the cursor's row selected. Empty, it says so. */
export function tasks(p: TasksView, w: number, m: boolean): Item[] {
  const items = p.items ?? [];
  const cursor = p.cursor ?? p.selected ?? null;
  const head = (n: number): Line => panelHead(w, "Tasks", [t(String(n), "d")], "esc close", true, m);
  if (items.length === 0) return out([head(0), [sp(2), t("no tasks running", "d")]]);
  const rows: Line[] = [head(items.length)];
  const wide = w >= 64;
  items.forEach((r, i) => {
    const on = cursor === i;
    const state = r.state ?? "";
    const live = state === "running";
    const kind = r.kind === "process" && !wide ? "proc" : (r.kind ?? "");
    const right: Line = [];
    if (r.port != null) right.push(t(`:${r.port}`, "d"), sp(2));
    right.push(t(pr(r.age ?? "", 4), "d"), sp(2));
    if (live) right.push(t("", `${STOP_MARK}${r.id}`), t("✕", on ? "er" : "d"));
    else right.push(sp(1));
    const label = live ? (on ? "b" : "i") : "d";
    const l = lr([arrow(on), runMark(state, m), t(` ${ps(kind, wide ? 7 : 5)} `, "d"), t(r.label ?? "", label)], right, w, true);
    rows.push(on ? sel(l) : l);
  });
  return out(rows);
}

// ── 0031 §4 · A view per agent ──────────────────────────────────────────────

/**
 * One item of an agent's thread in its view: its brief, a message that reached
 * it, what it said, a tool call (one folded line, decision 0024), a message
 * typed into the view and not yet in its thread, a note — or a line of a
 * process's log.
 */
export interface ViewItem {
  /** `brief`, `user`, `text`, `tool`, `sent`, `note`, `log`. */
  t: string;
  text?: string;
  name?: string;
  arg?: string;
  /** A tool's state: `running`, `ok`, `failed`, `denied`, `cancelled`. */
  state?: string;
}

/** An agent's view (decision 0031 §4), as the host declares it: whose thread, how it stands, and the thread itself. A process's is its log. */
export interface AgentViewV {
  /** `agent` or `process`. */
  kind?: string;
  name?: string;
  state?: string;
  age?: string;
  turns?: number | null;
  port?: number | null;
  items?: ViewItem[];
}

/** The view's header, pinned over its thread: `dir-finder-1 · running · 3m · 8 turns`, the state in the switcher's colour (`done ✓`, `failed ✗`, `stopped ■` in mono; decision 0033 §2), then a rule. */
export function agentViewHead(p: AgentViewV, w: number, m: boolean): Line[] {
  const state = p.state ?? "";
  // The switcher's state and colour (decision 0033 §2); the glyph in mono.
  const [c, glyph] = viewState(state);
  const l: Line = [t(p.name ?? "", "b"), t(" · ", "dd"), m ? t(glyph ? `${state} ${glyph}` : state, "b") : t(state, c)];
  if (p.age) l.push(t(` · ${p.age}`, "d"));
  if (p.turns != null) l.push(t(` · ${p.turns} turn${p.turns === 1 ? "" : "s"}`, "d"));
  if (p.port != null) l.push(t(` · :${p.port}`, "d"));
  if (p.kind === "process") l.push(t(" · log", "d"));
  return [fit(l, w), rule(w, null, null, m ? "d" : "dd", "─")];
}

function viewToolSt(state: string): ToolSt {
  if (state === "running" || state === "") return "run";
  if (state === "failed") return "err";
  if (state === "denied" || state === "cancelled") return "deny";
  return "ok";
}

/** The view's thread: each item as the main thread draws its kind, a blank row between kinds. A log is its lines as written. Empty, it says what it waits for. */
export function agentViewBody(p: AgentViewV, w: number, m: boolean): Line[] {
  const o: Line[] = [];
  const items = p.items ?? [];
  if (items.length === 0) {
    o.push([sp(2), t(p.kind === "process" ? "nothing written to its log yet" : "nothing in its thread yet", "d")]);
    return o;
  }
  let last: string | null = null;
  for (const it of items) {
    const group = it.t;
    if (last !== null && (last !== group || (group !== "tool" && group !== "log"))) o.push([]);
    last = group;
    const text = it.text ?? "";
    switch (it.t) {
      case "brief":
      case "user":
        o.push(...user(text, w));
        break;
      case "text":
        o.push(...proseMd(text, false, w, m));
        break;
      case "tool":
        o.push(...blocks([{ b: "tool", name: toolName(it.name ?? ""), args: it.arg ?? "", st: viewToolSt(it.state ?? ""), dur: null, sel: false }], w, m));
        break;
      case "sent":
        o.push(...blocks([{ b: "steer", text, pending: true }], w, m));
        break;
      case "log":
        for (const x of wrap(text, w)) o.push([t(x, "i")]);
        break;
      default:
        o.push(...para([sp(2)], text, w, "d", null));
    }
  }
  return o;
}

/** The whole view: its header over its thread. Clients that pin the header draw `agentViewHead` and `agentViewBody` apart. */
export function agentView(p: AgentViewV, w: number, m: boolean): Item[] {
  return out([...agentViewHead(p, w, m), ...agentViewBody(p, w, m)]);
}

// ── L2·15 · Background processes ────────────────────────────────────────────

/** A background process. */
export interface ProcRow {
  cmd: string;
  port?: string;
  uptime: string;
  last?: string;
  /** `running`, `exited`, `killed`. */
  state: string;
}

/** Background shells and servers, pinned in the dock slot. */
export interface ProcsView {
  items?: ProcRow[];
  selected?: number | null;
  busy?: string | null;
}

/** Command, port, last line, uptime. */
export function background(p: ProcsView, w: number, m: boolean): Item[] {
  const items = p.items ?? [];
  if (items.length === 0) {
    return out([
      panelHead(w, "Background", [t("0", "d")], null, false, m),
      [sp(1), t("nothing running · ctrl+b moves a running command here", "d")],
    ]);
  }
  const rows: Line[] = [panelHead(w, "Background", [t(String(items.length), "d")], "ctrl+b", p.selected != null, m)];
  items.forEach((x, i) => {
    const on = p.selected === i;
    const mk = x.state === "running" && !m ? t("●", "lv") : runMark(x.state, m);
    const l = lr(
      [
        arrow(on),
        mk,
        t(` ${ps(x.cmd, 14)}`, on ? "b" : "i"),
        t(ps(x.port ?? "", 6), "d"),
        t(w >= 64 ? (x.last ?? "") : "", x.state === "exited" ? "er" : "d"),
      ],
      [t(x.uptime, "d")],
      w,
      true,
    );
    rows.push(on ? sel(l) : l);
  });
  if (p.selected != null) rows.push(keys("enter tail|k kill|K kill all|r restart", w, 2));
  if (p.busy != null) rows.push([sp(2), spin("d"), t(` ${p.busy}`, "d")]);
  return out(rows);
}

// ── L2·16 · Steering / interject ────────────────────────────────────────────

/** A steer, where it landed, and the input when it has focus. */
export interface SteerView {
  blocks?: Block[];
  input?: InputView | null;
}

/** `↳ steer: …` inside the turn it changed. */
export function steer(p: SteerView, w: number, m: boolean): Item[] {
  const o = blocks(p.blocks ?? [], w, m);
  if (p.input != null) o.push(...inputLines(p.input, w, m));
  return out(o);
}
