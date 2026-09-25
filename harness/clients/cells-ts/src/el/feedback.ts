/**
 * List 2 · System feedback: toasts, the retry banner, the update notice, the
 * git slot, the status line, the exit summary, notifications — port of
 * `el/feedback.rs`.
 */

import { type Item, type Line, type Seg, boxed, fit, g, keys, lr, para, pr, ps, sel, sp, spin, t } from "../cells";
import { type FooterView, footerLines, inputBox } from "./chrome";
import { bar } from "./content";
import { errLines, out } from "./helpers";

// ── L2·30 · Toasts ──────────────────────────────────────────────────────────

/** A toast. */
export interface Toast {
  /** `success`, `info`, `warning`. */
  kind: string;
  text: string;
}

/** Toasts over the input (at most two). */
export interface ToastView {
  toasts: Toast[];
}

/** One toast row, right-aligned. */
export function toastLine(x: Toast, w: number, m: boolean): Line {
  const [glyph, c, word] = x.kind === "info" ? ["i", "ch", "info"] : x.kind === "warning" ? ["▲", "at", "warn"] : ["✓", "ok", "ok"];
  return lr([], [g(m, glyph, word, c), t(` ${x.text}`, "i")], w, true);
}

/** Right-aligned on the row above the input; never focused. */
export function toast(p: ToastView, w: number, m: boolean): Item[] {
  const o = p.toasts.map((x) => toastLine(x, w, m));
  o.push(...inputBox([t("› ", "ac"), t(" ", "cur")], w, m));
  return out(o);
}

// ── L2·31 · Retry banner ────────────────────────────────────────────────────

/** A request backing off. */
export interface RetryView {
  /** `waiting`, `retrying`, `gave-up`; `waiting` when absent. */
  state?: string;
  /** The mono word; `retry` when absent. */
  word?: string;
  text?: string;
  countdown?: string;
  /** How much of the wait is left, 0–10. */
  left?: number;
}

/** One row and a draining bar above the input. */
export function retry(p: RetryView, w: number, m: boolean): Item[] {
  const state = p.state ?? "waiting";
  const text = p.text ?? "";
  if (state === "retrying") return out([fit([spin("lv"), t(` ${text}`, "d")], w), []]);
  if (state === "gave-up") return out(errLines(text, w, m));
  const bw = Math.min(20, Math.max(w - 10, 0));
  const b = bar(p.left ?? 0, 10, bw, m, "at");
  b.push(t("  r now · esc cancel", "d"));
  return out([fit([g(m, "▲", p.word ?? "retry", "at"), t(` ${text} `, "at"), t(pr(p.countdown ?? "", 3), "b")], w), fit(b, w)]);
}

// ── L2·32 · Update-available notice ─────────────────────────────────────────

/** A newer runtime. */
export interface UpdateView {
  /** `available`, `installing`, `done`, `failed`, `managed`; `available` when absent. */
  state?: string;
  latest: string;
  current?: string;
  progress?: number;
  error?: string | null;
  selected?: boolean;
}

/** One dim line under the banner at launch. */
export function update(p: UpdateView, w: number, m: boolean): Item[] {
  const v = p.latest;
  const progress = p.progress ?? 0;
  let l: Line;
  switch (p.state ?? "available") {
    case "installing":
      l = [t("↑ ", "ac"), t(`installing ${v} `, "d"), ...bar(progress, 100, 12, m, "ac"), t(` ${progress}%`, "d")];
      break;
    case "failed":
      return out(errLines(p.error ?? "", w, m));
    case "managed":
      l = [t("↑ ", "dd"), t(`${v} available · updates are managed by your org`, "d")];
      break;
    case "done":
      l = [g(m, "✓", "done", "ok"), t(` updated to ${v} · restart to apply (ctrl+c, orrery --resume)`, "d")];
      break;
    default:
      l = [t("↑ ", "ac"), t(`orrery ${v} available `, "i"), t(`(you have ${p.current ?? ""}) · /update · x dismiss`, "d")];
  }
  l = fit(l, w);
  return out([p.selected ? sel(l) : l]);
}

// ── L2·33 · Git status slot ─────────────────────────────────────────────────

/** The workspace's git state. */
export interface GitView {
  /** `ok`, `loading`, `none`, `error`, `detached`; `ok` when absent. */
  state?: string;
  branch?: string;
  dirty?: number;
  ahead?: number;
  behind?: number;
  error?: string | null;
}

/** The git slot's runs. */
export function gitLine(p: GitView, m: boolean): Line {
  const branch = p.branch ?? "";
  switch (p.state ?? "ok") {
    case "loading":
      return [t(`⎇ ${branch} `, "d"), spin("d")];
    case "none":
      return [t("no git", "d")];
    case "error":
      return [g(m, "✗", "git", "er"), t(` ${p.error ?? ""}`, "er")];
    case "detached":
      return [t("⎇ ", "d"), t(`@${branch}`, "at"), t(" detached", "d")];
    default:
      return [t("⎇ ", "d"), t(branch, "d2"), t(` *${p.dirty ?? 0}`, "at"), t(` ↑${p.ahead ?? 0}`, "d"), t(` ↓${p.behind ?? 0}`, "d")];
  }
}

/** Branch, dirty count, ahead/behind, in plain marks. */
export function git(p: GitView, w: number, m: boolean): Item[] {
  return out([fit(gitLine(p, m), w)]);
}

// ── L2·34 · Customizable status line ────────────────────────────────────────

/** A slot on the status line. */
export interface Slot {
  /** `mode`, `git`, `ctx`, `cmd`, `model`. */
  kind: string;
  text?: string;
  mono?: string | null;
  label?: string;
  /** `ok`, `loading`, `error`; `ok` when absent. */
  state?: string;
}

/** `statusline = [...]` and what it draws. */
export interface StatusLineView {
  config: string;
  slots?: Slot[];
  editing?: number | null;
  footer?: FooterView | null;
}

function slotRuns(s: Slot, m: boolean): Seg[] {
  const text = s.text ?? "";
  const label = s.label ?? "";
  switch (s.kind) {
    case "mode":
      return [t(m ? (s.mono ?? text) : text, "ac")];
    case "model":
      return [t(text, "d2")];
    case "cmd":
      switch (s.state ?? "ok") {
        case "error":
          return [g(m, "✗", "cmd", "er"), t(` ${text}`, "er")];
        case "loading":
          return [t(`${label} `, "d"), spin("d")];
        default:
          return [t(`${label}: `, "d"), t(text, "i")];
      }
    default:
      return [t(text, "d")];
  }
}

/** The slots, left to right. */
export function statusline(p: StatusLineView, w: number, m: boolean): Item[] {
  const slots = p.slots ?? [];
  if (p.footer != null) {
    const first = footerLines(p.footer, w, m)[0] ?? [];
    return out([fit([t(p.config, "d"), t("  → default layout", "d")], w), [], fit(first, w)]);
  }
  const cfg = fit([t("statusline = ", "d"), t(p.config, "i")], w);
  if (p.editing != null) {
    const e = p.editing;
    const l: Line = [];
    slots.forEach((s, i) => {
      l.push(i === e ? t(` ${s.kind} `, "btn") : m ? t(`[${s.kind}]`, "chip") : t(` ${s.kind} `, "chip"));
      l.push(sp(1));
    });
    return out([cfg, [], fit(l, w), keys("←→ move slot|d remove|a add|enter save", w, 0)]);
  }
  const l: Line = [];
  slots.forEach((s, i) => {
    if (i > 0) l.push(sp(2));
    l.push(...slotRuns(s, m));
  });
  return out([cfg, [], fit(l, w)]);
}

// ── L2·35 · Exit summary ────────────────────────────────────────────────────

/** Printed to the normal screen on the way out. */
export interface ExitView {
  harness?: string | null;
  /** `[label, value]` rows. */
  rows?: [string, string][];
  resume?: string | null;
  error?: string | null;
}

/** Duration, cost, files changed, the exact resume command. */
export function exit(p: ExitView, w: number, m: boolean): Item[] {
  if (p.harness == null) return out([fit([t("orrery ", "b"), t("· session ended · no turns · nothing to resume", "d")], w)]);
  const row = (k: string, v: string, c: string) => fit([sp(2), t(ps(k, 10), "d"), t(v, c)], w);
  const o: Line[] = [fit([t("orrery ", "b"), t(`· ${p.harness} · session ended`, "d")], w)];
  for (const [k, v] of p.rows ?? []) o.push(row(k, v, "i"));
  if (p.error != null) o.push(...para([sp(2), g(m, "✗", "error", "er"), sp(1)], p.error, w, "er", null));
  else if (p.resume != null) o.push(row("resume", p.resume, "b"));
  return out(o);
}

// ── L2·36 · Turn-complete notification ──────────────────────────────────────

/** What the terminal is told when a turn ends or needs you. */
export interface NotifyView {
  title: string;
  body?: string;
  focused?: boolean;
  off?: boolean;
}

/** Title, bell, OS notification. */
export function notify(p: NotifyView, w: number, _m: boolean): Item[] {
  const o: Line[] = [fit([t("title  ", "d"), t(p.title, "i")], w)];
  if (p.off) {
    o.push(fit([t("notify ", "d"), t("off · /config notify on", "d")], w));
  } else if (p.focused) {
    o.push(fit([t("bell   ", "d"), t("— (window focused)", "d")], w));
  } else {
    o.push(fit([t("bell   ", "d"), t("␇ BEL", "i")], w));
    o.push(...boxed([[t("Orrery", "b")], [t(p.body ?? "", "i")]], Math.min(w, 44), { t: [t("OS", "d")] }));
  }
  return out(o);
}
