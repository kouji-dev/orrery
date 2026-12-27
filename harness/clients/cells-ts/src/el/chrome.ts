/**
 * List 1 · Chrome, Tier 1: banner, thread, turn, status pin, reasoning fold,
 * dock, consent bar, input, slash completion, queued messages, footer — port
 * of `el/chrome.rs`.
 */

import {
  type BoxOpts,
  type Item,
  type Line,
  type Seg,
  boxed,
  center,
  chars,
  dim,
  fit,
  g,
  keys,
  len,
  lr,
  pad,
  para,
  ps,
  px,
  requestRows,
  ruleD,
  segWidth,
  sel,
  sp,
  spin,
  t,
  tr,
  trL,
  wrap,
} from "../cells";
import { type Block, blocks } from "./block";
import { type FormView, formLines } from "./content";
import { flag, out } from "./helpers";

function accentBox(m: boolean): BoxOpts {
  return { c: m ? "i" : "ac", k: m ? "heavy" : "round" };
}

/** The input's own box: `› typed▏`, accent (heavy in mono). */
export function inputBox(row: Line, w: number, m: boolean): Line[] {
  return boxed([row], w, accentBox(m));
}

// ── 1 · Banner ──────────────────────────────────────────────────────────────

/** What the banner shows. */
export interface BannerView {
  harness: string;
  version: string;
  path: string;
  branch?: string | null;
  trusted?: unknown;
  model?: string | null;
  provider?: string | null;
  /** `idle`, `loading` or `error`; `idle` when absent. */
  state?: string;
  error?: string | null;
  /** The client drawing it (`ratatui`, `ink`), shown beside the version. */
  client?: string | null;
}

/** The version, with the client drawing it when it says: `v0.1.0 · ink`. */
function versionLabel(p: BannerView): string {
  return p.client != null ? `v${p.version} · ${p.client}` : `v${p.version}`;
}

/** The banner: the pixel logo beside the facts at ≥64 columns in colour, a box below that. */
export function banner(p: BannerView, w: number, m: boolean): Item[] {
  const state = p.state ?? "idle";
  const tl: Line = flag(p.trusted)
    ? [g(m, "✓", "trusted", "ok"), t(" trusted workspace", "d")]
    : [g(m, "▲", "untrusted", "at"), t(" untrusted · tools off · /trust", "at")];
  const ml: Line =
    state === "loading"
      ? [spin("lv"), t(" resolving model…", "d")]
      : p.model != null
        ? [t("model ", "d"), t(p.model, "i"), t(` · ${p.provider ?? ""}`, "d")]
        : [g(m, "▲", "no model", "at"), t(" none · /model to pick one", "at")];
  // At rest the banner is the logo, in brand colours; grey `idle` is the status line's.
  const mark = state === "idle" ? "static" : state;
  const br = p.branch ?? null;
  if (w >= 64 && !m) {
    const rw = w - 17;
    // A long path gives way from the left before the branch does.
    const room = br != null ? Math.max(rw - (chars(br) + 4), 0) : rw;
    const where: Line = [t(trL(p.path, room), "d2")];
    if (br != null) where.push(t(`  ⎇ ${br}`, "d"));
    const last: Line = p.error != null ? [t(`✗ ${p.error}`, "er")] : [t("/help · /model · /providers · ? keys", "d")];
    const ls: Line[] = [[], [t("orrery", "b"), t(`  ${p.harness}`, "i")], [t(`harness ${versionLabel(p)}`, "d")], [], where, tl, ml, last];
    return [{ k: "blk", blk: { w: 17, h: 8, fill: { k: "pixel", anim: "orrery", state: mark }, lines: ls.map((l) => fit(l, rw)) } }];
  }
  const iw = w - 4;
  const body: Line[] = [[t(p.harness, "i")], [t(trL(p.path, iw), "d2")]];
  if (br != null) body.push([t(`⎇ ${br}`, "d")]);
  body.push(tl);
  body.push(ml);
  if (p.error != null) for (const x of wrap(`✗ ${p.error}`, iw)) body.push([t(x, "er")]);
  const title: Line = m ? [t("orrery", "b")] : [px(mark), t(" orrery", "b")];
  return out(boxed(body, w, { t: title, r: [t(versionLabel(p), "d")], c: p.error != null ? "er" : "dd" }));
}

// ── 2 · Thread ──────────────────────────────────────────────────────────────

/** How the thread's viewport stands. */
export type ThreadMode = "follow" | "scrolled" | "loading" | "empty" | "error" | "dim";

/** The thread's viewport. */
export interface ThreadView {
  mode?: ThreadMode;
  blocks?: Block[];
  /** Rows in view; 10 when absent. */
  height?: number;
  top?: number;
  track?: [number, number] | null;
  new_count?: number;
  error?: string | null;
}

/** The `── ↓ N new · end ──` row. */
export function newPill(n: number, w: number): Line {
  if (n === 0) return center([t("── ", "ac"), t("↓ end", "b ac"), t(" ──", "ac")], w);
  return center([t("── ", "ac"), t(`↓ ${n} new`, "b ac"), t(" · end ──", "ac")], w);
}

/** The thread: a window on its rows, the last column kept for the scroll track. */
export function thread(p: ThreadView, w: number, m: boolean): Item[] {
  const mode = p.mode ?? "follow";
  const cw = w - 1;
  const h = p.height ?? 10;
  const src = blocks(p.blocks ?? [], cw, m);
  const tail = (n: number) => src.slice(Math.max(src.length - n, 0));
  let rows: Line[];
  switch (mode) {
    case "empty":
      rows = [[], [], [], center([t("No messages yet", "d")], cw), center([t("type below · / commands · ? keys", "d")], cw), []];
      break;
    case "error":
      rows = para([g(m, "✗", "error", "er"), sp(1)], p.error ?? "", cw, "er", null);
      rows.push([]);
      rows.push(...tail(Math.max(h - 4, 0)));
      break;
    case "scrolled":
      rows = src.slice(p.top ?? 0, (p.top ?? 0) + (h - 1));
      rows.push(newPill(p.new_count ?? 0, cw));
      break;
    case "loading":
      rows = [[spin("d"), t(" loading earlier turns…", "d")], ...tail(h - 1)];
      break;
    default:
      rows = tail(h);
  }
  if (mode === "dim") rows = rows.map(dim);
  const trk = mode === "scrolled" ? (p.track ?? null) : null;
  return out(
    rows.map((l, i) => {
      const tk =
        trk != null ? (i >= trk[0] && i < trk[0] + trk[1] ? t("┃", m ? "i" : "ac") : t("│", "dd")) : t(" ", "");
      return [...pad(l, cw), tk];
    }),
  );
}

// ── 3 · Message / turn ──────────────────────────────────────────────────────

/** One turn. */
export interface MessageView {
  blocks: Block[];
  selected?: boolean;
  rewound?: boolean;
}

/** A turn: the prompt, what came back, the outcome. */
export function message(p: MessageView, w: number, m: boolean): Item[] {
  let rows: Line[] = [];
  for (const b of p.blocks) {
    const r = blocks([b], w, m);
    if (p.selected && b.b === "user") rows.push(...r.map(sel));
    else rows.push(...r);
  }
  if (p.selected) rows.push(keys("c copy|r retry|e edit|f fork|esc", w, 2));
  if (p.rewound) {
    rows = rows.map(dim);
    rows.push([t("  (rewound · esc esc to restore)", "d")]);
  }
  return out(rows);
}

// ── 4 · Agent status pin ────────────────────────────────────────────────────

/** The agent's state, pinned to the newest turn. */
export interface StatusView {
  state: string;
  title: string;
  elapsed: string;
  detail?: string;
  tokens?: string | null;
  spinner?: boolean;
}

/** The class of an agent state. */
export function stateClass(st: string): string {
  switch (st) {
    case "loading":
    case "executing":
      return "lv";
    case "thinking":
      return "ac";
    case "waiting":
      return "at";
    case "done":
      return "ok";
    case "error":
      return "er";
    default:
      return "d";
  }
}

/** Two rows: mark, title and time (tokens on the right); the detail under. */
export function status(p: StatusView, w: number, m: boolean): Item[] {
  const c = stateClass(p.state);
  const mk: Seg = m ? t(`[${p.state}]`, "b") : p.spinner ? spin(c) : px(p.state);
  const l1: Line = [mk, t(` ${p.title}`, m ? "b" : c), t(` · ${p.elapsed}`, "d")];
  const right: Line = p.tokens != null && p.tokens !== "" ? [t(p.tokens, "d")] : [];
  return out([lr(l1, right, w, false), fit([sp(m ? 1 : 3), t(p.detail ?? "", "d")], w)]);
}

// ── 5 · Reasoning fold ──────────────────────────────────────────────────────

/** A turn's reasoning. */
export interface FoldView {
  /** `streaming`, `done`, `hidden`, `redacted`, `cut`; `done` when absent. */
  state?: string;
  seconds?: number;
  open?: unknown;
  selected?: boolean;
  text?: string;
  rows?: number | null;
}

/** `✻ Thought for Ns ▸`, and the text under a `│` when open. */
export function fold(p: FoldView, w: number, m: boolean): Item[] {
  const state = p.state ?? "done";
  const open = flag(p.open);
  const run = state === "streaming";
  const ic = m ? (run ? t("[thinking]", "b") : t("[thought]", "i")) : run ? spin("ac") : t("✻", "ac");
  const s = p.seconds ?? 0;
  const lab =
    state === "streaming"
      ? ` Thinking… ${s}s`
      : state === "hidden"
        ? ` Thought for ${s}s · provider hides reasoning`
        : state === "redacted"
          ? " Reasoning redacted by provider"
          : state === "cut"
            ? ` Thinking stopped at ${s}s · stream cut`
            : ` Thought for ${s}s`;
  const ar = state === "hidden" || state === "redacted" ? "" : open ? " ▾" : " ▸";
  let l: Line = [ic, t(lab, "it d"), t(ar, "d")];
  if (p.selected) l = sel(lr(l, [t("ctrl+o", "d2")], w, false));
  const o: Line[] = [l];
  if (open) {
    const ws = wrap(p.text ?? "", w - 4);
    const n = Math.min(p.rows ?? ws.length, ws.length);
    ws.slice(0, n).forEach((x, i) => {
      const row: Line = [t("  │ ", "dd"), t(x, "it d")];
      if (run && i === n - 1) row.push(t(" ", "cur"));
      o.push(row);
    });
  }
  if (state === "cut") o.push([sp(2), t("network dropped; the turn will retry · r retry now", "d")]);
  return out(o);
}

// ── 6 · Dock ────────────────────────────────────────────────────────────────

/** An option in the dock's list. */
export interface DockItem {
  label: string;
  detail?: string;
}

/** What a flow is asking, above the input. */
export interface DockView {
  title: string;
  step?: string | null;
  /** `asking`, `busy`, `empty`, `error`, `locked`, `answered`; `asking` when absent. */
  state?: string;
  prompt?: string;
  items?: DockItem[];
  selected?: number;
  busy?: string | null;
  note?: string | null;
  error?: string | null;
  summary?: string | null;
  form?: FormView | null;
}

/** The dock: a rule with title and step, the question, its body. */
export function dock(p: DockView, w: number, m: boolean): Item[] {
  const state = p.state ?? "asking";
  const prompt = p.prompt ?? "";
  const step = p.step != null ? [t(p.step, "d")] : null;
  const hd = ruleD(w, [t(p.title, "b")], step, state === "error" ? "er" : "ac");
  const q: Line = [sp(2), t(prompt, "i")];
  let rows: Line[];
  if (state === "answered") {
    rows = [[g(m, "✓", "done", "ok"), t(` ${p.title}`, "i"), t(` · ${p.summary ?? ""}`, "d")]];
  } else if (state === "busy") {
    rows = [hd, q, [sp(2), spin("lv"), t(` ${p.busy ?? ""}`, "d")]];
  } else if (state === "empty") {
    rows = [hd, q, ...para([sp(2)], p.note ?? "", w, "d", null)];
  } else if (state === "error") {
    rows = [hd, q, ...para([sp(2), g(m, "✗", "error", "er"), sp(1)], p.error ?? "", w, "er", null)];
  } else if (state === "locked") {
    rows = [ruleD(w, [t(p.title, "d")], step, "dd"), [sp(2), t(prompt, "dd")], [sp(2), t(p.note ?? "", "d")]];
  } else if (p.form != null) {
    rows = [hd];
    if (prompt !== "") rows.push(q);
    rows.push(...formLines(p.form, w, m, false));
  } else {
    rows = [hd];
    if (prompt !== "" || (p.items ?? []).length > 0) rows.push(q);
    // The label column fits the longest label (a model id is never cut) up to
    // the width; at least the column the short lists use.
    const items = p.items ?? [];
    const base = w < 60 ? 17 : 20;
    const longest = Math.max(0, ...items.map((it) => chars(it.label)));
    const lw = Math.min(Math.max(longest + 1, base), Math.max(w - 4, base));
    const sl = p.selected ?? 0;
    // A long list (a provider's models) is a window around the cursor, the rest counted.
    const n = items.length;
    let from = 0;
    let to = n;
    if (n > DOCK_ROWS) {
      const cur = Math.min(sl, n - 1);
      from = Math.min(Math.max(cur - Math.floor(DOCK_ROWS / 2), 0), n - DOCK_ROWS);
      to = from + DOCK_ROWS;
    }
    if (from > 0) rows.push([sp(4), t(`${from} more above`, "d")]);
    items.forEach((it, i) => {
      if (i < from || i >= to) return;
      const on = i === sl;
      const d0 = it.detail ?? "";
      const detail = w < 60 ? (d0.split(" · ")[1] ?? d0) : d0;
      const l: Line = [sp(2), t(on ? "❯ " : "  ", on ? "ac" : ""), t(ps(it.label, lw), on ? "b" : "i"), t(detail, "d")];
      rows.push(on ? sel(l) : l);
    });
    if (to < n) rows.push([sp(4), t(`${n - to} more below`, "d")]);
  }
  return out(rows);
}

/** The most choices the dock shows at once; a longer list scrolls. */
export const DOCK_ROWS = 10;

// ── 7 · Consent bar ─────────────────────────────────────────────────────────

/** A choice on the consent bar. */
export interface ConsentChoice {
  key: string;
  label: string;
}

/** A permission request, minted by the host. */
export interface ConsentView {
  tool: string;
  command: string;
  detail: string;
  choices: ConsentChoice[];
  /** `asking`, `busy`, `blocked`, `no-allow`; `asking` when absent. */
  state?: string;
  selected?: number;
  queued?: number;
  /** Seconds left to answer, when the request has a deadline (plan 37). */
  seconds?: number | null;
  /** The part of a long command on screen (run9 §11); absent: the command is shown whole. */
  more?: { first: number; last: number; total: number; wait: boolean };
}

/** The consent bar: a box, the command, why, and the choices. */
export function consent(p: ConsentView, w: number, m: boolean): Item[] {
  const state = p.state ?? "asking";
  const selected = p.selected ?? 0;
  const queued = p.queued ?? 0;
  const block = state === "blocked";
  const c = block ? "er" : "at";
  const wide = w >= 64;
  const title: Line = m ? [t("[permission]", "b"), t(` Allow ${p.tool}?`, "b")] : [t(`Allow ${p.tool}?`, `b ${c}`)];
  const hint = queued > 0 ? `+${queued} queued` : wide ? "esc deny & stop" : null;
  const left = wide ? (p.seconds ?? null) : null;
  const right: Line | null =
    left !== null ? [t(hint ? `${left} s left · ${hint}` : `${left} s left`, "d")] : hint ? [t(hint, "d")] : null;
  // The box's inner width is `w - 4`: a row is never wider, so the box never re-wraps it.
  const body: Line[] = requestRows(p.command, w - 4).map((r) => [t(r, "i")]);
  if (p.more) {
    const { first, last, total } = p.more;
    const rest = last === total ? "↑ for the start" : "↓ for the rest";
    body.push([t(`rows ${first}-${last} of ${total} · ${rest}`, "d")]);
  }
  const why: Line = [t(p.detail, "d")];
  const off = state === "no-allow";
  const wait = p.more?.wait ?? false;
  const item = (i: number, ch: ConsentChoice): Line => {
    const on = i === selected;
    const dis = (off || wait) && i < 2;
    const s: Line = [t(ch.key, dis ? "dd" : "b"), t(` ${ch.label}`, dis ? "dd" : "i")];
    if (on && !dis) return sel([t("❯ ", "ac"), ...s]);
    return [sp(2), ...s];
  };
  if (state === "busy") {
    body.push([spin("lv"), t(" allowed once · starting", "d")]);
  } else {
    body.push(why, []);
    if (block) {
      body.push([t("Edit the policy, or tell Orrery another way. esc dismisses.", "d")]);
    } else if (state === "held") {
      const answer: Line = [sp(2), t("tab", "b"), t(" answer", "i")];
      const typing = t("or carry on", "d");
      if (wide) body.push([...answer, t(" · ", "d"), typing]);
      else {
        body.push(answer, [sp(2), typing]);
        if (p.seconds != null) body.push([t(`${p.seconds} s left`, "d")]);
      }
    } else if (wide) {
      const l: Line = [];
      p.choices.forEach((ch, i) => {
        if (i > 0) l.push(sp(2));
        l.push(...item(i, ch));
      });
      body.push(l);
    } else {
      // Under 64 columns two choices a row (`y a` / `n d` / `e`) when both fit the box, else one.
      const inner = w - 4;
      let i = 0;
      while (i < p.choices.length) {
        const l = item(i, p.choices[i]);
        if (i + 1 < p.choices.length) {
          const b = item(i + 1, p.choices[i + 1]);
          if (len(l) + 2 + len(b) <= inner) {
            body.push([...l, sp(2), ...b]);
            i += 2;
            continue;
          }
        }
        body.push(l);
        i += 1;
      }
      // Too narrow for the title to carry the countdown: it goes last.
      if (p.seconds != null) body.push([t(`${p.seconds} s left`, "d")]);
    }
  }
  if (off) body.push([t("allow is disabled by org policy · n or esc", "d")]);
  return out(boxed(body, w, { t: title, r: right, c: m && !block ? "i" : c, k: m ? "heavy" : "round" }));
}

// ── 8 · Input ───────────────────────────────────────────────────────────────

/** The input box. */
export interface InputView {
  focus?: unknown;
  disabled?: boolean;
  label?: string | null;
  text?: string | null;
  secret?: boolean;
  lines?: string[] | null;
  placeholder?: string;
  hint?: string;
  error?: string | null;
  chip?: string | null;
  vim?: string | null;
}

/** The input: a box with its prefix, the text or placeholder, the caret, and the hint row (or the error). */
export function input(p: InputView, w: number, m: boolean): Item[] {
  return out(inputLines(p, w, m));
}

/** {@link input} as lines. */
export function inputLines(p: InputView, w: number, m: boolean): Line[] {
  const disabled = p.disabled ?? false;
  const placeholder = p.placeholder ?? "";
  const f = flag(p.focus) && !disabled;
  const c = p.error != null ? "er" : f ? (m ? "i" : "ac") : "dd";
  const prefix = p.label != null ? `${p.label} ›` : "›";
  const pc = disabled ? "dd" : f ? (p.label != null ? "b ac" : "ac") : "d";
  const pre: Line = [t(prefix, pc), sp(1)];
  const iw = w - 4 - len(pre);
  const cur: Line = f ? [t(" ", "cur")] : [];
  let body: Line[];
  if (disabled) {
    body = [[...pre, t(placeholder, "dd")]];
  } else if (p.lines != null) {
    const lines = p.lines;
    body = lines.map((x, i) => {
      const l: Line = i === 0 ? [...pre] : [sp(len(pre))];
      l.push(t(x, "i"));
      if (i === lines.length - 1) l.push(...cur);
      return l;
    });
  } else if (p.text != null) {
    let shown = p.text;
    if (p.secret) {
      const cs = Array.from(p.text);
      const n = cs.length;
      const k = Math.max(n - 4, 0);
      shown = "•".repeat(k) + cs.slice(k).join("");
    }
    body = [[...pre, t(trL(shown, Math.max(iw - 1, 0)), "i"), ...cur]];
  } else {
    body = [[...pre, ...cur, t(placeholder, "d")]];
  }
  if (p.chip != null) body.unshift([t(` ${p.chip} `, "chip"), sp(1), t("ctrl+o view", "d")]);
  const bl = p.vim != null ? [t(p.vim, p.vim === "NORMAL" ? "b ac" : "d")] : null;
  const r = p.lines != null ? [t(`${p.lines.length} lines`, "d")] : null;
  const o = boxed(body, w, { k: f && m ? "heavy" : "round", c, t: bl, r });
  if (p.error != null) o.push(...para([sp(2), g(m, "✗", "error", "er"), sp(1)], p.error, w, "er", null));
  else o.push(keys(p.hint ?? "", w, 2));
  return o;
}

// ── 9 · Slash-command completion ────────────────────────────────────────────

/** A command in the completion list. */
export interface CmdItem {
  name: string;
  usage?: string;
  desc?: string;
  disabled?: boolean;
  when?: string;
  when_short?: string;
}

/** The completion popup above the input. */
export interface SlashView {
  query: string;
  items?: CmdItem[];
  selected?: number;
  /** `ready`, `loading`, `error`, `shell`; `ready` when absent. */
  state?: string;
  error?: string | null;
  loading?: string | null;
  shell?: string | null;
}

/** The completion popup and the input under it. */
/** How many commands the popup shows at once; the rest scroll. */
export const SLASH_ROWS = 6;

export function slash(p: SlashView, w: number, m: boolean): Item[] {
  const state = p.state ?? "ready";
  const selected = p.selected ?? 0;
  const wide = w >= 60;
  const iw = w - 4;
  const q = p.query;
  const k = Array.from(q).length;
  const it = (p.items ?? []).filter((c) => c.name.startsWith(q));
  const rows: Line[] = [];
  const name = (n: string): Line => {
    const cs = Array.from(n);
    return [t(cs.slice(0, k).join(""), m ? "b u" : "b ac"), t(cs.slice(k).join(""), "i")];
  };
  if (state === "shell") {
    rows.push([t("!", "b ac"), t(` ${p.shell ?? ""}`, "i")]);
    rows.push([t("runs in your shell · output goes to the thread", "d")]);
  } else if (it.length === 0 && state === "ready") {
    rows.push([g(m, "✗", "none", "d"), t(` no command ${q}`, "d")]);
    rows.push([t("tab clears · ! runs a shell command", "d")]);
  } else {
    // A window of `SLASH_ROWS` that follows the cursor, so every command is
    // reachable. The design has no "more" marker yet.
    const top = Math.min(Math.max(selected - (SLASH_ROWS - 1), 0), Math.max(it.length - SLASH_ROWS, 0));
    it.slice(top, top + SLASH_ROWS).forEach((c, j) => {
      const on = top + j === selected;
      const nl = chars(c.name);
      const l: Line = [t(on ? "❯ " : "  ", on ? "ac" : "")];
      if (c.disabled) l.push(t(c.name, "dd"));
      else l.push(...name(c.name));
      if (wide) {
        const u = (c.usage ?? "") === "" ? "" : ` ${c.usage}`;
        l.push(t(ps(u, Math.max(22 - nl, 0)), "d"));
        // One row per command: a long description is cut, not wrapped.
        const room = Math.max(iw - len(l), 0);
        l.push(c.disabled ? t(tr(c.when ?? "", room), "dd") : t(tr(c.desc ?? "", room), "d"));
      } else {
        l.push(sp(12 - nl));
        if (c.disabled) l.push(t(c.when_short ?? "", "dd"));
      }
      rows.push(on ? sel(l) : l);
    });
    const c = it[selected];
    if (!wide && state !== "loading" && c !== undefined) {
      const u = (c.usage ?? "") === "" ? "" : `${c.usage} · `;
      rows.push([t(`  ${u}${c.desc ?? ""}`, "d")]);
    }
    if (state === "loading") rows.push([spin("d"), t(` ${p.loading ?? ""}`, "d")]);
    if (state === "error") rows.push(...para([g(m, "✗", "error", "er"), sp(1)], p.error ?? "", iw, "er", null));
  }
  const o = boxed(rows, w, { t: [t("commands", "d")], b: [t("tab complete", "d")] });
  o.push(...inputBox([t("› ", "ac"), t(q, "i"), t(" ", "cur")], w, m));
  return out(o);
}

// ── 10 · Queued messages ────────────────────────────────────────────────────

/** A message typed while a turn runs. */
export interface QueueItem {
  text: string;
  /** `queued`, `held`, `sending`, `dropped`; `queued` when absent. */
  state?: string;
}

/** The queue under the thread. */
export interface QueueView {
  items: QueueItem[];
  selected?: number | null;
  note?: string | null;
}

/** `⎿ queued: …`, one row each. */
export function queue(p: QueueView, w: number, m: boolean): Item[] {
  const o: Line[] = [];
  p.items.forEach((q, i) => {
    let l: Line;
    switch (q.state ?? "queued") {
      case "sending":
        l = [t("⎿ ", "dd"), spin("lv"), t(" sending: ", "d"), t(q.text, "i")];
        break;
      case "dropped":
        l = [t("⎿ ", "dd"), g(m, "✗", "dropped", "er"), t(" dropped: ", "er"), t(q.text, "i")];
        break;
      case "held":
        l = [t("⎿ ", "dd"), t("held: ", "at"), t(q.text, "i")];
        break;
      case "kept":
        l = [t("⎿ ", "dd"), t("kept: ", "at"), t(q.text, "i")];
        break;
      default:
        l = [t("⎿ ", "dd"), t("queued: ", "d"), t(q.text, "i")];
    }
    l = fit(l, w);
    o.push(p.selected === i ? sel(lr(l, [t("e edit · x drop", "d2")], w, false)) : l);
  });
  if (p.selected != null) o.push([]);
  if (p.note != null) o.push(...para([sp(2)], p.note, w, "d", null));
  return out(o);
}

// ── 11 · Footer ─────────────────────────────────────────────────────────────

/** The bottom row. */
export interface FooterView {
  /** `default`, `accept`, `plan`, `bypass`; `default` when absent. */
  mode?: string;
  hints?: string;
  tokens?: string | null;
  cost?: string;
  model?: string | null;
  model_error?: unknown;
  ctx?: number | null;
  armed?: unknown;
  /** Background tasks running — processes (decisions 0027, 0031). */
  tasks?: number | null;
  /** Agents running, attached ones included (decision 0031). */
  agents?: number | null;
  /** The indicator has focus (the client's): drawn inverse, or `›` in mono. */
  indicator?: unknown;
  /** The views the switcher offers (decisions 0031 §4, 0033 §1), from the host: `main`, the agents that run, the view on screen; empty (or main's alone) hides it. */
  views?: string[];
  /** The view on screen, from the host; absent is main's. */
  view?: string | null;
  /** How each view is doing, by name (decision 0033 §2), from the host: `running`, `done`, `failed`, `stopped`; missing is running. */
  view_states?: Record<string, string> | null;
  /** The switcher has focus, with its cursor on this view (the client's). */
  switcher?: number | null;
}

/**
 * How a view's state is drawn (decision 0033 §2), for the switcher and the
 * view's header: its class and its no-colour glyph. Running is plain, done
 * green `✓`, failed — a budget stop, a kill, a lost process — red `✗`,
 * stopped by a person dim `■`.
 */
export function viewState(state: string): [string, string] {
  switch (state) {
    case "":
    case "running":
      return ["i", ""];
    case "done":
    case "exited":
      return ["ok", "✓"];
    case "stopped":
      return ["dd", "■"];
    case "failed":
    case "error":
    case "killed":
    case "lost":
      return ["er", "✗"];
    default:
      return ["d", ""];
  }
}

/** How many characters of a view's name the switcher keeps under 64 columns (plan 34 part C). */
export const SWITCHER_NARROW = 8;

/**
 * The view switcher (decisions 0031 §4, 0033 §2): every view in its state's
 * colour — running plain, done green, failed red, stopped dim; in mono
 * `name ✓`, `name ✗`, `name ■` — the one on screen selected: inverse, `›name`
 * in mono. While it has focus the cursor is underlined, `[name]` in mono.
 * Under 64 columns each name keeps its first 8 characters; when even that does
 * not fit, only the cursor's (or the screen's) view is drawn, between `‹ ›`,
 * with where it is in the list. `null` while there is one view.
 */
export function switcher(
  views: string[],
  view: string | null | undefined,
  states: Record<string, string> | null | undefined,
  cursor: number | null | undefined,
  w: number,
  m: boolean,
): Line | null {
  if (views.length < 2) return null;
  const on = view ?? "main";
  const found = views.indexOf(on);
  const at = found < 0 ? 0 : found;
  const narrow = w < 64;
  const seg = (i: number, v: string): Seg => {
    const [c, glyph] = viewState(states?.[v] ?? "running");
    const name = narrow ? [...v].slice(0, SWITCHER_NARROW).join("") : v;
    const open = i === at;
    const focused = cursor === i;
    if (m) {
      let x = glyph ? `${name} ${glyph}` : name;
      if (open) x = `›${x}`;
      if (focused) x = `[${x}]`;
      return t(x, open || focused ? "b" : c);
    }
    let cls = open ? `inv ${c}` : c;
    if (focused) cls += " u b";
    return t(name, cls);
  };
  const head = t("views ", cursor != null ? "ac" : "dd");
  const l: Line = [head];
  views.forEach((v, i) => {
    if (i > 0) l.push(t(" · ", "dd"));
    l.push(seg(i, v));
  });
  // Its keys are the footer's hints while it has focus.
  if (!narrow || len(l) <= w) return fit(l, w);
  const i = Math.min(cursor ?? at, views.length - 1);
  const edge = cursor != null ? "ac" : "dd";
  return fit([head, t("‹ ", edge), seg(i, views[i]!), t(" ›", edge), t(`  ${i + 1}/${views.length}`, "dd")], w);
}

/** The zero-width run in front of the task indicator, so a client finds it for a click (decision 0031 §3). */
export const INDICATOR_MARK = "open:tasks";

/** Where the task indicator is on a row: its column and its width. */
export function indicatorMark(l: Line): [number, number] | null {
  let col = 0;
  let at: number | null = null;
  for (const s of l) {
    if (at !== null) {
      if (s.k === "t" && s.text === "" && s.cls === INDICATOR_MARK) continue;
      return [at, segWidth(s)];
    }
    if (s.k === "t" && s.text === "" && s.cls.split(/\s+/).includes(INDICATOR_MARK)) at = col;
    col += segWidth(s);
  }
  return null;
}

/**
 * The task indicator (decision 0031 §1): what runs, by kind —
 * `2 agents · 1 background task`, `2a · 1bg` under 64 columns — hidden when
 * nothing does. Focused, it is inverse, or `›` in mono.
 */
export function indicator(agents: number | null | undefined, tasks: number | null | undefined, w: number, focused: boolean, m: boolean): Line | null {
  const a = agents ?? 0;
  const b = tasks ?? 0;
  if (a <= 0 && b <= 0) return null;
  const wide = w >= 64;
  const s = (n: number) => (n === 1 ? "" : "s");
  const parts: string[] = [];
  if (a > 0) parts.push(wide ? `${a} agent${s(a)}` : `${a}a`);
  if (b > 0) parts.push(wide ? `${b} background task${s(b)}` : `${b}bg`);
  const text = parts.join(" · ");
  const seg = focused ? (m ? t(`› ${text}`, "b") : t(text, "inv")) : t(text, "i");
  return [t("", INDICATOR_MARK), seg];
}

/** A permission mode's badge: glyph and label, class, and its mono word. */
export function modeBadge(mode: string): [string, string, string] {
  switch (mode) {
    case "accept":
      return ["⏵⏵ accept edits", "ac", "accept-edits"];
    case "plan":
      return ["⏸ plan", "ch", "plan"];
    case "bypass":
      return ["⚠ bypass", "er", "bypass"];
    default:
      return ["default", "d", "default"];
  }
}

/** A 10-cell meter: `━` in colour, `[####......]` in mono. */
export function ctxMeter(pct: number, m: boolean): Line {
  const f = Math.min(roundHalfAway(pct / 10), 10);
  if (m) return [t(`ctx [${"#".repeat(f)}${".".repeat(10 - f)}] ${pct}%`, "d")];
  const c = pct >= 80 ? "at" : "ac";
  return [t("ctx ", "d"), t("━".repeat(f), c), t("━".repeat(10 - f), "dd"), t(` ${pct}%`, pct >= 80 ? "at" : "d")];
}

/** Rust's `f64::round`: half away from zero. */
export function roundHalfAway(x: number): number {
  return x < 0 ? -Math.round(-x) : Math.round(x);
}

/** The footer rows: one at ≥64 columns, two below. */
export function footerLines(p: FooterView, w: number, m: boolean): Line[] {
  const rows = footerRows(p, w, m);
  const sw = switcher(p.views ?? [], p.view, p.view_states, p.switcher, w, m);
  return sw !== null ? [sw, ...rows] : rows;
}

function footerRows(p: FooterView, w: number, m: boolean): Line[] {
  const [glyph, c, word] = modeBadge(p.mode ?? "default");
  const hints = p.hints ?? "";
  const badge = m ? t(`[${word}]`, "b") : t(glyph, c);
  const tok = p.tokens == null ? "— tok · $ —" : `${p.tokens} · ${p.cost ?? ""}`;
  const modelSeg = () => (p.model != null ? t(p.model, "d2") : t("no model", "at"));
  const right: Line = [t(tok, "d"), sp(2)];
  if (flag(p.model_error)) {
    right.push(g(m, "✗", "offline", "er"));
    right.push(t(` ${p.model ?? ""}`, "er"));
  } else {
    right.push(modelSeg());
  }
  const extra: Line = p.ctx != null ? ctxMeter(p.ctx, m) : [];
  const count = indicator(p.agents, p.tasks, w, flag(p.indicator), m);
  if (flag(p.armed)) {
    const q: Line = [t("press ctrl+c again to quit", "at")];
    return w >= 64 ? [lr(q, right, w, true)] : [q, lr([], right, w, true)];
  }
  if (w >= 64) {
    const left: Line = [badge, sp(2)];
    const rr: Line = [];
    if (count != null) rr.push(...count, sp(2));
    if (extra.length > 0) {
      rr.push(...extra);
      rr.push(sp(2));
    }
    rr.push(...right);
    const room = w - len(left) - len(rr) - 2;
    const hk = keys(hints, Math.max(room, 0), 0);
    return [lr([...left, ...hk], rr, w, true)];
  }
  const bw = segWidth(badge);
  const first: Line = [badge, sp(2), ...keys(hints, Math.max(w - bw - 2, 0), 0)];
  const left: Line = extra.length === 0 ? [t(p.tokens == null ? "— tok" : p.tokens, "d")] : [...extra];
  // At 40 columns the count leads the second row: the model is cut first.
  if (count != null) left.unshift(...count, sp(2));
  return [fit(first, w), lr(left, [modelSeg()], w, true)];
}

/** The footer. */
export function footer(p: FooterView, w: number, m: boolean): Item[] {
  return out(footerLines(p, w, m));
}
