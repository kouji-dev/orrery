/**
 * List 2 · Sessions & setup: resume, the session tree, OAuth, MCP, skills,
 * workspace trust, the first run, the theme picker — port of `el/sessions.rs`.
 */

import { type Item, type Line, boxed, center, chars, dim, fit, g, keys, lineItem, lr, pad, para, ps, sel, sp, spin, t } from "../cells";
import { blocks } from "./block";
import { type Runs, bar, runs } from "./content";
import { arrow, errLines, out, ov, warnLines } from "./helpers";

// ── L2·22 · Session resume picker ───────────────────────────────────────────

/** A past session. */
export interface SessionRow {
  title: string;
  branch: string;
  at: string;
  cost: string;
  turns: string;
  locked?: string | null;
}

/** `orrery --resume`, `/resume`. */
export interface ResumeView {
  items?: SessionRow[];
  selected?: number;
  preview?: Runs[];
  last?: string;
  loading?: string | null;
  error?: string | null;
}

/** Title, branch, cost; a preview pane on the right at ≥64 columns. */
export function resume(p: ResumeView, w: number, m: boolean): Item[] {
  if (p.error != null) return out(ov(errLines(p.error, w - 4, m), w, m, "Resume", null));
  const items = p.items ?? [];
  if (items.length === 0) {
    return out(ov([[t("no sessions in this folder", "i")], [t("start one by typing a prompt", "d")]], w, m, "Resume", null));
  }
  const wide = w >= 64;
  const lw = wide ? 38 : w - 4;
  const selected = p.selected ?? 0;
  const l: Line[] = [];
  items.forEach((s, i) => {
    const on = i === selected;
    const dis = s.locked != null;
    const top = lr([arrow(on), t(s.title, dis ? "dd" : on ? "b" : "i")], [t(s.at, "d")], lw, true);
    const sub0: Line = [sp(4), t(`⎇ ${s.branch} · ${s.cost} · ${s.turns} turns`, "d")];
    if (s.locked != null) sub0.push(t(` · ${s.locked}`, "d"));
    const sub = fit(sub0, lw);
    l.push(on ? sel(top) : dis ? dim(top) : top);
    l.push(dis ? dim(sub) : sub);
    if (!wide && on) l.push(fit([sp(4), t("│ ", "dd"), t(p.last ?? "", "it d")], lw));
  });
  if (p.loading != null) l.push([spin("d"), t(` ${p.loading}`, "d")]);
  const preview = p.preview ?? [];
  const rows: Line[] = wide
    ? l.map((r, i) => {
        const o = [...pad(r, lw), t("│ ", "dd")];
        if (preview[i] !== undefined) o.push(...runs(preview[i]));
        return o;
      })
    : l;
  return out(ov(rows, w, m, "Resume", wide ? "/ filter" : null));
}

// ── L2·23 · Session tree / branches ─────────────────────────────────────────

/** A turn in the tree. */
export interface TreeTurn {
  lane?: string;
  n: string;
  prompt: string;
  branch?: string | null;
  current?: boolean;
}

/** Forks, with box-drawing lanes. */
export interface SessionTreeView {
  turns?: TreeTurn[];
  selected?: number;
  busy?: string | null;
  error?: string | null;
}

/** `●` a turn, `◉` where you are. */
export function sessionTree(p: SessionTreeView, w: number, m: boolean): Item[] {
  const turns = p.turns ?? [];
  if (turns.length === 0) return out([[t("one branch · f on any turn forks from it", "d")]]);
  const selected = p.selected ?? 0;
  const o: Line[] = turns.map((x, i) => {
    const on = i === selected;
    const cur = x.current ?? false;
    const mk = cur ? (m ? "(*)" : "◉") : m ? "( )" : "●";
    const l = lr(
      [arrow(on), t(x.lane ?? "", "dd"), t(`${mk} `, cur ? "ac" : "d"), t(`${x.n}  `, "d"), t(x.prompt, on ? "b" : "i")],
      x.branch != null ? [t(x.branch, cur ? "d2" : "d")] : [],
      w,
      true,
    );
    return on ? sel(l) : l;
  });
  if (p.error != null) o.push(...errLines(p.error, w, m));
  else if (p.busy != null) o.push([spin("lv"), t(` ${p.busy}`, "d")]);
  return out(o);
}

// ── L2·24 · Provider / OAuth screen ─────────────────────────────────────────

/** Device-code sign-in. */
export interface OAuthView {
  title: string;
  step?: string | null;
  url: string;
  code: string;
  /** `waiting`, `approved`, `error`, `expired`; `waiting` when absent. */
  state?: string;
  note?: string;
}

/** The URL, the code large in a heavy box, a spinner with the expiry. */
export function oauth(p: OAuthView, w: number, m: boolean): Item[] {
  const state = p.state ?? "waiting";
  const note = p.note ?? "";
  const code = w >= 64 ? Array.from(p.code).join(" ") : p.code;
  const expired = state === "expired";
  const cw = chars(code) + 4;
  const cb = boxed([[t(code, "b")]], cw, { k: "heavy", c: expired ? "dd" : m ? "i" : "ac" });
  const rows: Line[] = [[t("Open this URL on any device:", "i")], [t(p.url, "u ac")], []];
  rows.push(...cb.map((l) => center(l, w - 4)));
  rows.push([]);
  if (state === "approved") rows.push([g(m, "✓", "done", "ok"), t(` ${note}`, "i")]);
  else if (state === "error") rows.push(...errLines(note, w - 4, m));
  else if (state === "expired") rows.push([g(m, "▲", "expired", "at"), t(` ${note}`, "at")]);
  else rows.push([spin("lv"), t(` ${note}`, "d")]);
  rows.push(keys("c copy code|o open browser|esc cancel", w - 4, 0));
  return out(ov(rows, w, m, p.title, w >= 64 ? (p.step ?? null) : null));
}

// ── L2·25 · MCP servers view ────────────────────────────────────────────────

/** A server. */
export interface Server {
  name: string;
  transport: string;
  /** `ok`, `auth`, `failed`, `off`, `connecting`. */
  state: string;
  detail: string;
}

/** `/mcp`. */
export interface McpView {
  servers?: Server[];
  selected?: number;
  tools?: string[] | null;
  note?: string | null;
}

/** One row per server; its error and fix on the row. */
export function mcp(p: McpView, w: number, m: boolean): Item[] {
  const servers = p.servers ?? [];
  if (servers.length === 0) {
    return out(ov([[t("no MCP servers configured", "i")], [t("add one in .orrery/mcp.toml, or /mcp add", "d")]], w, m, "MCP", null));
  }
  const selected = p.selected ?? 0;
  const rows: Line[] = [];
  servers.forEach((s, i) => {
    const on = i === selected;
    const [glyph, c, word] =
      s.state === "ok"
        ? ["✓", "ok", "ok"]
        : s.state === "auth"
          ? ["▲", "at", "auth"]
          : s.state === "failed"
            ? ["✗", "er", "failed"]
            : s.state === "off"
              ? ["○", "dd", "off"]
              : ["◌", "lv", "…"];
    const l0: Line = [arrow(on), m ? t(`[${word}]`, "b") : t(glyph, c), t(` ${ps(s.name, 10)}`, on ? "b" : s.state === "off" ? "dd" : "i")];
    if (w >= 64) l0.push(t(ps(s.transport, 6), "d"));
    l0.push(t(s.detail, s.state === "failed" ? "er" : s.state === "auth" ? "at" : "d"));
    const l = fit(l0, w - 4);
    rows.push(on ? sel(l) : l);
    if (on && p.tools != null) for (const x of p.tools) rows.push([sp(5), t(`· ${x}`, "d")]);
  });
  if (p.note != null) {
    rows.push([]);
    rows.push(...para([sp(2)], p.note, w - 4, "d", null));
  }
  return out(ov(rows, w, m, "MCP", w >= 64 ? `${servers.length} servers` : null));
}

// ── L2·26 · Skills / extensions manager ─────────────────────────────────────

/** A skill. */
export interface SkillRow {
  name: string;
  version: string;
  /** `on`, `off`, `update`, `installing`. */
  state: string;
  latest?: string | null;
  progress?: number | null;
}

/** `/skills`. */
export interface SkillsView {
  /** `installed` or `available`; `installed` when absent. */
  tab?: string;
  items?: SkillRow[];
  selected?: number;
  error?: string | null;
}

/** Tabs, then name, version and state per row; install progress inline. */
export function skills(p: SkillsView, w: number, m: boolean): Item[] {
  const items = p.items ?? [];
  if (items.length === 0) {
    return out(ov([[t("Installed", "btn")], [], [t("no skills installed · tab to Available", "d")]], w, m, "Skills", null));
  }
  const tabs: Line = [m ? t("[Installed]", "b") : t(" Installed ", "btn"), t("  Available", "d")];
  const rows: Line[] = [tabs, []];
  const wide = w >= 64;
  const selected = p.selected ?? 0;
  items.forEach((s, i) => {
    const on = i === selected;
    let st: Line;
    if (s.state === "update") {
      st = [t(`↑ ${s.latest ?? ""}`, "ac")];
    } else if (s.state === "installing") {
      const pct = s.progress ?? 0;
      st = [...bar(pct, 100, 8, m, "ac"), t(` ${pct}%`, "d")];
    } else if (s.state === "off") {
      st = [t("off", "dd")];
    } else {
      st = [m ? t("[on]", "i") : t("●", "ok")];
    }
    const l = lr(
      [arrow(on), t(ps(s.name, wide ? 22 : 16), s.state === "off" ? "dd" : on ? "b" : "i"), t(wide ? s.version : "", "d")],
      st,
      w - 4,
      true,
    );
    rows.push(on ? sel(l) : l);
  });
  if (p.error != null) {
    rows.push([]);
    rows.push(...errLines(p.error, w - 4, m));
  }
  return out(ov(rows, w, m, "Skills", wide ? "space toggle · u update" : null));
}

// ── L2·27 · Workspace trust prompt ──────────────────────────────────────────

/** The first run in a folder. */
export interface TrustView {
  path: string;
  hooks?: string[];
  mcp?: string[];
  /** Other files found that trust would load (configuration, extensions). */
  files?: string[];
  /** The answers, in order; the design's three when empty. */
  options?: string[];
  selected?: number;
  error?: string | null;
}

function plural(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** What trust enables, the hooks and servers by name, three choices. */
export function trust(p: TrustView, w: number, m: boolean): Item[] {
  const hooks = p.hooks ?? [];
  const mcps = p.mcp ?? [];
  const selected = p.selected ?? 0;
  const o: Line[] = [[], fit([sp(2), g(m, "▲", "trust", "at"), t(" Do you trust the files in this folder?", "b")], w), [], fit([sp(4), t(p.path, "b")], w), []];
  const files = p.files ?? [];
  if (files.length > 0) {
    o.push(
      ...para(
        [sp(4)],
        `Orrery can read, edit and run files here. It found ${plural(files.length, "file", "files")} that will load with your permissions:`,
        w - 2,
        "d",
        null,
      ),
    );
    for (const f of files) o.push(fit([sp(6), t(f, "i")], w));
  } else if (hooks.length === 0 && mcps.length === 0) {
    o.push(...para([sp(4)], "Orrery can read, edit and run files here. It found no hooks or servers in .orrery/.", w - 2, "d", null));
  } else {
    const found = `Orrery can read, edit and run files here. It found ${plural(hooks.length, "hook", "hooks")} and ${plural(mcps.length, "MCP server", "MCP servers")} in .orrery/ that will run with your permissions:`;
    o.push(...para([sp(4)], found, w - 2, "d", null));
    if (hooks.length > 0) o.push(fit([sp(6), t("hooks  ", "d"), t(hooks.join(" · "), "i")], w));
    if (mcps.length > 0) o.push(fit([sp(6), t("mcp    ", "d"), t(mcps.join(" · "), "i")], w));
  }
  o.push([]);
  if (p.error != null) {
    o.push(...para([sp(4), g(m, "✗", "error", "er"), sp(1)], p.error, w, "er", null));
    o.push([]);
  }
  const dflt = ["Yes, trust this folder", "Trust for this session only", "No, exit"];
  const opts = (p.options ?? []).length === 0 ? dflt : (p.options as string[]);
  opts.forEach((opt, i) => {
    const on = i === selected;
    const dis = p.error != null && i === 0;
    const l = fit([sp(2), arrow(on), t(`${i + 1}. `, "d"), t(opt, dis ? "dd" : on ? "b" : "i")], w);
    o.push(on && !dis ? sel(l) : l);
  });
  o.push([]);
  o.push(keys(`1-${opts.length} pick|enter confirm|esc exit`, w, 4));
  return out(o);
}

// ── L2·28 · First-run / empty state ─────────────────────────────────────────

/** Under the banner on an empty thread. */
export interface WelcomeView {
  suggestions?: string[];
  tips?: string[];
  /** `ready`, `scanning`, `empty`; `ready` when absent. */
  state?: string;
  selected?: number | null;
  warn?: string | null;
}

/** Three suggestions, tips, and what is missing. */
export function welcome(p: WelcomeView, w: number, m: boolean): Item[] {
  const state = p.state ?? "ready";
  const o: Line[] = [fit([t("Try", "b")], w)];
  if (state === "scanning") {
    o.push([sp(2), spin("d"), t(" reading the repo for suggestions…", "d")]);
  } else if (state === "empty") {
    o.push([sp(2), t("This folder is empty. Ask for a new project, or /help.", "d")]);
  } else {
    (p.suggestions ?? []).forEach((s, i) => {
      const on = p.selected === i;
      const l = fit([sp(2), t(`${i + 1} `, "b"), t(s, on ? "b" : "i")], w);
      o.push(on ? sel(l) : l);
    });
  }
  o.push([]);
  o.push(fit([t("Tips", "b")], w));
  for (const tip of p.tips ?? []) o.push(...para([t("  · ", "dd")], tip, w, "d", null));
  if (p.warn != null) {
    o.push([]);
    o.push(...warnLines(p.warn, w, m, "warn"));
  }
  return out(o);
}

// ── L2·29 · Theme picker ────────────────────────────────────────────────────

/** A theme. */
export interface ThemeRow {
  id: string;
  label: string;
}

/** `/theme`. */
export interface ThemeView {
  themes: ThemeRow[];
  selected?: number;
  error?: string | null;
}

/** The fixed sample every theme is previewed with. */
export function themeSample(w: number, m: boolean): Line[] {
  const s = blocks([{ b: "tool", name: "Update", args: "src/webhooks/stripe.ts", st: "ok", dur: "0.4s", sel: false }], w - 4, m);
  s.push([t("  ", ""), t("- ", "delb"), t("await dispatchEvent(event);", "delb")]);
  s.push([t("  ", ""), t("+ ", "addb"), t("await withRetry(() => dispatch(e));", "addb")]);
  s.push(fit([g(m, "✓", "done", "ok"), t(" done · 9 tools · $0.46", "d")], w - 4));
  return boxed(s, w, { t: [t("preview", "d")] });
}

/** The list; under it, a fixed sample redrawn in the highlighted theme. */
export function theme(p: ThemeView, w: number, m: boolean): Item[] {
  const selected = p.selected ?? 0;
  const o: Item[] = p.themes.map((x, i) => {
    const on = i === selected;
    const l = fit([arrow(on), t(ps(x.id, 10), on ? "b" : "i"), t(x.label, "d")], w);
    return lineItem(on ? sel(l) : l);
  });
  o.push(lineItem([]));
  if (p.error != null) {
    o.push(...errLines(p.error, w, m).map(lineItem));
    return o;
  }
  const id = p.themes[selected]?.id ?? "";
  const mono = id === "mono" || m;
  o.push({ k: "blk", blk: { w, h: null, fill: { k: "preview", lines: themeSample(w, mono).map(lineItem), theme: id }, lines: [] } });
  return o;
}
