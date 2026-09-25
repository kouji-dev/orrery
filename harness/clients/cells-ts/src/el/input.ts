/**
 * List 2 · Input & navigation: @-mentions, attachments, the palette, search,
 * help, message actions, rewind — port of `el/input.rs`.
 */

import { type Item, type Line, type Seg, boxed, dim, fit, g, keys, len, lr, para, ps, sel, sp, spin, t, tr, trL } from "../cells";
import { inputBox } from "./chrome";
import { type Runs, runs } from "./content";
import { arrow, errLines, hl, out, ov } from "./helpers";

function chip(text: string, m: boolean): Seg {
  return m ? t(`[${text}]`, "i") : t(` ${text} `, "chip");
}

// ── L2·1 · @-mention picker ─────────────────────────────────────────────────

/** A match. */
export interface MentionItem {
  path: string;
  meta: string;
}

/** The `@` picker above the input. */
export interface MentionView {
  query: string;
  typed?: string;
  items?: MentionItem[];
  selected?: number;
  /** `ready`, `indexing`, `error`, `outside`, `chip`; `ready` when absent. */
  state?: string;
  note?: string | null;
  error?: string | null;
  chip?: string | null;
}

/** Fuzzy file and symbol search over the workspace; a pick becomes a chip. */
export function mention(p: MentionView, w: number, m: boolean): Item[] {
  const typed = p.typed ?? "";
  if (p.chip != null) {
    const o = inputBox([chip(p.chip, m), sp(1), t(typed, "i"), t(" ", "cur")], w, m);
    o.push(keys("backspace remove chip|← select chip", w, 2));
    return out(o);
  }
  const state = p.state ?? "ready";
  const items = p.items ?? [];
  const rows: Line[] = [];
  if (state === "error") {
    rows.push(...errLines(p.error ?? "", w - 4, m));
  } else if (state === "outside") {
    rows.push([t(p.error ?? "", "dd")]);
    rows.push([t("outside the workspace · /trust add a folder", "d")]);
  } else if (items.length === 0) {
    rows.push([t(`no file matches @${p.query}`, "d")]);
    rows.push([t("esc closes · @@ types a literal @", "d")]);
  } else {
    const selected = p.selected ?? 0;
    items.forEach((it, i) => {
      const on = i === selected;
      const l = lr([arrow(on), ...hl(it.path, p.query, m)], [t(it.meta, "d")], w - 4, true);
      rows.push(on ? sel(l) : l);
    });
    if (state === "indexing") rows.push([spin("d"), t(` ${p.note ?? ""}`, "d")]);
  }
  const o = boxed(rows, w, { t: [t("@ files", "d")] });
  o.push(...inputBox([t("› ", "ac"), t(typed, "i"), t(" ", "cur")], w, m));
  return out(o);
}

// ── L2·2 · Attachment chips ─────────────────────────────────────────────────

/** An attachment. */
export interface AttachChip {
  text: string;
  /** `ready`, `uploading`, `rejected`, `unsupported`; `ready` when absent. */
  state?: string;
}

/** The input with its attachments on the first row. */
export interface AttachView {
  chips: AttachChip[];
  selected?: number | null;
  typed?: string;
  /** `[kind, text]`: `error` or `warn`. */
  message?: [string, string] | null;
  hint?: string;
}

/** Chips on their own row inside the input. */
export function attach(p: AttachView, w: number, m: boolean): Item[] {
  const r1: Line = [];
  p.chips.forEach((c, i) => {
    if (i > 0) r1.push(sp(1));
    if (p.selected === i) {
      r1.push(m ? t(`[${c.text}]`, "inv") : t(` ${c.text} `, "chip sel2"));
    } else {
      switch (c.state ?? "ready") {
        case "rejected":
          r1.push(m ? t(`[${c.text}]`, "b") : t(` ${c.text} `, "chip er"));
          break;
        case "unsupported":
          r1.push(m ? t(`[${c.text}]`, "d") : t(` ${c.text} `, "chip dd"));
          break;
        default:
          r1.push(chip(c.text, m));
      }
    }
  });
  const o = boxed([r1, [t("› ", "ac"), t(p.typed ?? "", "i"), t(" ", "cur")]], w, { c: m ? "i" : "ac", k: m ? "heavy" : "round" });
  if (p.message != null) {
    const [kind, text] = p.message;
    const [glyph, word, c] = kind === "error" ? ["✗", "error", "er"] : ["▲", "warn", "at"];
    o.push(...para([sp(2), g(m, glyph, word, c), sp(1)], text, w, c, null));
  } else {
    o.push(keys(p.hint ?? "", w, 2));
  }
  return out(o);
}

// ── L2·3 · Command palette ──────────────────────────────────────────────────

/** A palette entry. */
export interface PaletteItem {
  label: string;
  detail?: string;
  disabled?: boolean;
}

/** A group of entries. */
export interface PaletteGroup {
  label: string;
  items?: PaletteItem[];
  loading?: string | null;
  error?: string | null;
}

/** ctrl+k. */
export interface PaletteView {
  query?: string;
  groups?: PaletteGroup[];
  /** The entry under the cursor, by label. */
  selected?: string | null;
}

/** Every command, setting and recent session in one fuzzy list. */
export function palette(p: PaletteView, w: number, m: boolean): Item[] {
  const q = p.query ?? "";
  const groups = p.groups ?? [];
  const first: Line = [t("› ", "ac"), t(q, "i"), t(" ", "cur")];
  if (q === "") first.push(t("search commands, settings, sessions", "d"));
  const rows: Line[] = [first, []];
  const none = groups.every((g0) => (g0.items ?? []).length === 0 && g0.loading == null && g0.error == null);
  if (none) {
    rows.push([t(`nothing matches "${q}"`, "d")]);
    rows.push([t("try a command name, a setting key or a session title", "d")]);
  } else {
    for (const grp of groups) {
      rows.push([t(grp.label, "d")]);
      for (const it of grp.items ?? []) {
        const on = p.selected != null && p.selected === it.label;
        const l0: Line = [arrow(on)];
        if (it.disabled) l0.push(t(it.label, "dd"));
        else l0.push(...hl(it.label, q, m));
        // A detail longer than the room left is cut, not dropped.
        const room = Math.max(w - 4 - (len(l0) + 2), 0);
        const l = lr(l0, [t(tr(it.detail ?? "", room), it.disabled ? "dd" : "d")], w - 4, true);
        rows.push(on ? sel(l) : l);
      }
      if (grp.loading != null) rows.push([spin("d"), t(` ${grp.loading}`, "d")]);
      if (grp.error != null) rows.push(...errLines(grp.error, w - 4, m));
    }
  }
  return out(boxed(rows, w, { t: [t("ctrl+k", "d")], r: [t("esc", "d")], c: m ? "i" : "ac", k: m ? "heavy" : "round" }));
}

// ── L2·4 · History & transcript search ──────────────────────────────────────

/** ctrl+r in the input, or `/` in the thread. */
export interface SearchView {
  /** `history` or `transcript`. */
  scope: string;
  query: string;
  count?: string;
  /** `ready`, `searching`, `empty`, `error`; `ready` when absent. */
  state?: string;
  entry?: string;
  rows?: Runs[];
  note?: string | null;
  error?: string | null;
}

/** The search row, or the history label in the input. */
export function search(p: SearchView, w: number, m: boolean): Item[] {
  const count = p.count ?? "";
  if (p.scope === "history") {
    const entry = p.entry ?? "";
    const h = m ? "inv" : "hl";
    const row: Line = [t("history › ", "b ac")];
    const lower = entry.toLowerCase();
    const b = p.query === "" ? -1 : lower.indexOf(p.query.toLowerCase());
    if (b >= 0) {
      const i = Array.from(lower.slice(0, b)).length;
      const n = Array.from(p.query).length;
      const c = Array.from(entry);
      row.push(t(c.slice(0, i).join(""), "i"));
      row.push(t(c.slice(i, i + n).join(""), h));
      row.push(t(c.slice(i + n).join(""), "i"));
    } else {
      row.push(t(entry, "i"));
    }
    row.push(t(" ", "cur"));
    const o = boxed([row], w, { c: m ? "i" : "ac", k: m ? "heavy" : "round", r: [t(count, "d")] });
    o.push(keys("ctrl+r older|enter use|esc cancel", w, 2));
    return out(o);
  }
  const bar = (right: Line, c: string) => fit(lr([t("/ ", `b ${c}`), t(p.query, "i"), t(" ", "cur")], right, w, true), w);
  const th = (p.rows ?? []).map((r) => fit(runs(r), w));
  let o: Line[];
  switch (p.state ?? "ready") {
    case "error":
      o = [bar([g(m, "✗", "regex", "er")], "er"), ...para([sp(2)], p.error ?? "", w, "er", null)];
      break;
    case "searching":
      o = [...th.map(dim), bar([spin("d"), t(` ${p.note ?? ""}`, "d")], "ac")];
      break;
    case "empty":
      o = [...th.map(dim), bar([t("no matches", "d")], "ac"), [t("  esc closes · ctrl+e toggles regex", "d")]];
      break;
    default:
      o = [...th, bar([t(count, "d2"), t("  n next · N prev", "d")], "ac")];
  }
  return out(o);
}

// ── L2·5 · Help & key sheet ─────────────────────────────────────────────────

/** A key. */
export interface KeyV {
  key: string;
  action: string;
  disabled?: boolean;
}

/** `?` on an empty input. */
export interface HelpView {
  keys: KeyV[];
  filter?: string | null;
  note?: string | null;
  visible?: number | null;
}

/** Every key in two columns at ≥64 columns, one below; typing filters. */
export function help(p: HelpView, w: number, m: boolean): Item[] {
  const f = p.filter;
  const ks = f != null ? p.keys.filter((k) => k.action.includes(f)) : p.keys;
  const two = w >= 64;
  const cw = two ? Math.floor((w - 6) / 2) : w - 4;
  const cell = (k: KeyV): Line => [
    t(ps(k.key, 12), k.disabled ? "dd" : "b"),
    t(ps(k.action, Math.max(cw - 12, 0)), k.disabled ? "dd" : "d"),
  ];
  const rows: Line[] = [];
  if (f != null) {
    const l: Line = [t("filter › ", "ac"), t(f, "i")];
    if (ks.length > 0) l.push(t(" ", "cur"));
    rows.push(l);
    rows.push([]);
  }
  if (ks.length === 0) {
    rows.push([t("no key matches · backspace to edit", "d")]);
  } else if (two) {
    const h = Math.ceil(ks.length / 2);
    for (let i = 0; i < h; i++) {
      const l = [...cell(ks[i]), sp(2)];
      if (ks[i + h] !== undefined) l.push(...cell(ks[i + h]));
      rows.push(l);
    }
  } else {
    for (const k of ks.slice(0, p.visible ?? ks.length)) rows.push(cell(k));
  }
  if (p.note != null) {
    rows.push([]);
    rows.push([t(p.note, "d")]);
  }
  return out(ov(rows, w, m, "keys", "? or esc"));
}

// ── L2·7 · Message actions ──────────────────────────────────────────────────

/** An action on a message. */
export interface ActionV {
  key: string;
  label: string;
  disabled?: boolean;
}

/** The row under a selected message. */
export interface ActionsView {
  message: string;
  actions: ActionV[];
  /** The action with focus, by key. */
  focused?: string | null;
  busy?: string | null;
  error?: string | null;
  note?: string | null;
}

/** Copy, retry, edit & resend, fork — one row, single-letter keys. */
export function actions(p: ActionsView, w: number, m: boolean): Item[] {
  const o: Line[] = [sel(fit([t("● ", "i"), t(p.message, "i")], w))];
  if (p.busy != null) {
    o.push([sp(2), spin("d"), t(` ${p.busy}`, "d")]);
  } else {
    const row: Line = [sp(2)];
    p.actions.forEach((a, i) => {
      if (i > 0) row.push(sp(2));
      if (p.focused != null && p.focused === a.key) {
        row.push(t(`${a.key} ${a.label}`, "btn"));
      } else {
        row.push(t(a.key, a.disabled ? "dd" : "b"));
        row.push(t(` ${a.label}`, a.disabled ? "dd" : "d"));
      }
    });
    o.push(fit(row, w));
  }
  if (p.error != null) o.push(...para([sp(2), g(m, "✗", "error", "er"), sp(1)], p.error, w, "er", null));
  if (p.note != null) o.push([sp(2), t(p.note, "d")]);
  return out(o);
}

// ── L2·8 · Rewind / checkpoint picker ───────────────────────────────────────

/** A file a turn changed. */
export interface FileStat {
  path: string;
  stat: string;
}

/** A turn to rewind to. */
export interface RewindTurn {
  n: string;
  prompt: string;
  at: string;
  files?: FileStat[];
  /** `true` when absent. */
  checkpoint?: boolean;
}

/** esc esc on an empty input. */
export interface RewindView {
  turns?: RewindTurn[];
  selected?: number;
  busy?: string | null;
  error?: string | null;
  hint?: string | null;
}

/** Turns with the files each changed; enter restores code and chat. */
export function rewind(p: RewindView, w: number, m: boolean): Item[] {
  const turns = p.turns ?? [];
  const selected = p.selected ?? 0;
  const rows: Line[] = [];
  if (turns.length === 0) rows.push([t("no checkpoints yet · they are made before each edit", "d")]);
  turns.forEach((tn, i) => {
    const on = i === selected;
    const dis = !(tn.checkpoint ?? true);
    const files = tn.files ?? [];
    const right = dis ? "no checkpoint" : files.length > 0 ? `${files.length} files` : tn.at;
    const l = lr(
      [arrow(on), t(`${tn.n}  `, "d"), t(tn.prompt, dis ? "dd" : on ? "b" : "i")],
      [t(right, "d")],
      w - 4,
      true,
    );
    rows.push(on ? sel(l) : dis ? dim(l) : l);
    if (on) {
      for (const f of files) {
        const mk = g(m, "~", "mod", "ch");
        const glyph = mk.k === "t" ? mk.text : "";
        rows.push(
          lr(
            [sp(5), t(glyph, m ? "d" : "ch"), t(` ${trL(f.path, Math.max(w - 22, 0))}`, "d")],
            [t(f.stat, "d")],
            w - 4,
            true,
          ),
        );
      }
    }
  });
  if (p.busy != null) {
    rows.push([]);
    rows.push([spin("lv"), t(` ${p.busy}`, "d")]);
  }
  if (p.error != null) {
    rows.push([]);
    rows.push(...errLines(p.error, w - 4, m));
  }
  if (p.hint != null) {
    rows.push([]);
    rows.push(keys(p.hint, w - 4, 0));
  }
  return out(ov(rows, w, m, "rewind", "esc esc"));
}
