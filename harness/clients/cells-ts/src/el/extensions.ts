/**
 * `/extensions` (plan 39 T3.5, decision 0100 §1): one list of every
 * extension, installed or not, its filters, its search and the required roles;
 * the processes behind `p`; one row's details behind Enter — port of
 * `el/extensions.rs`. The host formats every row (`orrery_registry::browse`);
 * this draws them. The marks are glyphs (● ○ ↑) and every state is also in
 * words, so mono reads the same. Decision 0107: two-line rows, the search box
 * on top, the focus (search, filters, list) and the marks are the client's,
 * merged into the props before drawing; a batch in flight is drawn under the list.
 */

import { type Item, type Line, type Seg, boxed, fit, g, keys, lr, para, ps, sel, sp, spin, t, tr } from "../cells";
import { inputBox } from "./chrome";
import { arrow, out, panelHead } from "./helpers";

/** Under this many columns the narrow layout draws (decision 0066 §9). */
const WIDE = 60;

/** One row of the list, as the host formats it (`orrery_registry::browse::Row`). The chat draws the same fields. */
export interface ExtRowV {
  id: string;
  /** Its name; the id when absent. */
  name?: string;
  /** The installed version, else the listed one. */
  version?: string;
  /** What it is, kebab-case: `tools`, `session-store`. */
  kinds?: string[];
  author?: string;
  description?: string;
  installed?: boolean;
  /** Installed and not turned off; an installed row that is not is dimmed. */
  loaded?: boolean;
  /** Comes with Orrery: never offered an update here. */
  builtin?: boolean;
  /** The newer version the list has. */
  update?: string | null;
  /** `installed`, `available` or `update`: the ● ○ ↑ mark in words. */
  mark?: string;
  /** The line under the name. */
  subtitle?: string;
  keywords?: string[];
  source?: string;
  repository?: string;
  /** It crashed or broke: the subtitle names `orrery ext show`. */
  failed?: boolean;
}

export interface ProcRowV {
  pid: string;
  runtime: string;
  mem: string;
  cpu: string;
  up: string;
  hosts: string;
}

/** One extension of a batch in flight (decision 0107 §4). */
export interface BatchItemV {
  id: string;
  /** `download`, `verify`, `consent`, `install`. */
  step?: string;
  /** `running`, `done` or `failed`. */
  state?: string;
  /** What to do when it failed. */
  fix?: string | null;
}

/** A batch in flight: a line per extension and a summary (empty while it runs). */
export interface BatchV {
  items?: BatchItemV[];
  summary?: string;
}

/** One row's details. A third item is the value's style class (`d` is dim). */
export interface DetailV {
  title: string;
  lines: [string, string, string?][];
  failed?: boolean;
}

/** How the list was read: `age` is absent when there is no list. */
export interface ListV {
  age?: string | null;
  refreshing?: boolean;
  offline?: boolean;
  failed?: string | null;
}

export interface CountsV {
  all?: number;
  installed?: number;
  updates?: number;
  unloaded?: number;
}

/** The required roles (decision 0099 §2) and what fills each; null is missing. */
export interface RolesV {
  "session-store"?: string | null;
  provider?: string | null;
  client?: string | null;
}

/** The overlay's props. `detail` set means the details view; otherwise `view` names the list or the processes. */
export interface ExtensionsView {
  view?: string;
  /** `all`, `installed` or `updates`. */
  filter?: string;
  /** The search, while `/` is on. */
  query?: string | null;
  rows?: ExtRowV[];
  counts?: CountsV | null;
  list?: ListV | null;
  roles?: RolesV | null;
  procs?: ProcRowV[];
  totals?: string;
  detail?: DetailV | null;
  /** The row under the cursor (the client's). */
  cursor?: number | null;
  selected?: number | null;
  /** The screen rows the client has for the overlay: past it the rows are windowed around the cursor, the head, totals and keys always drawn. */
  height?: number | null;
  /** Where the keys are (the client's): `search`, `filters` or `list` (the default). */
  focus?: string | null;
  /** The ids marked with Space (the client's). */
  marked?: string[];
  /** A batch in flight (the host's). */
  batch?: BatchV | null;
}

/** The totals in `room` cells: whole ` · ` parts from the left, as many as fit. */
function fitTotals(totals: string, room: number): string {
  let kept = "";
  for (const part of totals.split(" · ")) {
    const next = kept === "" ? part : `${kept} · ${part}`;
    if ([...next].length > room) break;
    kept = next;
  }
  return kept;
}

/** Draw the overlay at `w` cells: the list, the processes, or one row's details. */
export function extensions(p: ExtensionsView, w: number, m: boolean): Item[] {
  if (p.detail) return out(detail(p.detail, w, m));
  if (p.view === "processes") return out(processes(p, w, m));
  return out(list(p, w, m));
}

function processes(p: ExtensionsView, w: number, m: boolean): Line[] {
  const wide = w >= WIDE;
  const procs = p.procs ?? [];
  const cursor = p.cursor ?? p.selected ?? null;
  const lines: Line[] = [panelHead(w, "Processes", [t(String(procs.length), "d")], "esc close", true, m)];
  const cells = procs.map((r) => [r.pid, r.runtime, r.mem, r.cpu, r.up, r.hosts]);
  const keep = wide ? [0, 1, 2, 3, 4, 5] : [0, 2];
  lines.push(...grid(["PID", "RUNTIME", "MEM", "CPU", "UP", "EXTENSIONS"], cells, keep, cursor, w));
  if (procs.length === 0) lines.push([sp(2), t("no processes", "d")]);
  if (p.totals) lines.push([sp(2), t(fitTotals(p.totals, w - 2), "d")]);
  lines.push([sp(2), t(wide ? "p extensions · enter details · esc close" : "p extensions · enter · esc", "d")]);
  return lines;
}

/** The list: head, filters, search, roles, what the list's state says, the rows, the totals, the keys (board H2·40). */
function list(p: ExtensionsView, w: number, m: boolean): Line[] {
  const narrow = w < WIDE;
  const l = p.list ?? {};
  const rows = p.rows ?? [];
  const cursor = p.cursor ?? p.selected ?? null;
  const noList = l.age == null;
  const loading = noList && l.refreshing === true;
  const lost = noList && l.refreshing !== true && (l.offline === true || l.failed != null);
  const c = p.counts ?? {};
  const age = l.age ?? "";
  const fail = l.failed ?? "";
  const head = lost
    ? l.offline
      ? "offline"
      : "no list"
    : !noList && l.offline
      ? `offline · list from ${age} ago`
      : !noList && l.failed != null
        ? `list from ${age} ago`
        : "esc close";
  const lines: Line[] = [panelHead(w, "Extensions", [], head, true, m)];
  const on = p.filter ? p.filter : "all";
  const query = p.query != null && p.query !== "" ? p.query : null;
  const focus = p.focus ?? "list";
  // The focused place leads with `❯`, as the cursor's row does: the same in mono.
  const lead = (at: string): Seg => (focus === at ? t("❯ ", "ac") : sp(2));
  // The filters: what the list does not know yet reads `—`.
  const unknown = (n: number | undefined) => (noList ? "—" : String(n ?? 0));
  const tabs: [string, string, string][] = [
    ["All", unknown(c.all), "all"],
    ["Installed", String(c.installed ?? 0), "installed"],
    ["Updates", unknown(c.updates), "updates"],
  ];
  const f: Line = [lead("filters")];
  tabs.forEach(([name, n, key], i) => {
    if (i > 0) f.push(sp(narrow ? 1 : 2));
    f.push(key === on ? (m ? t(`[${name} ${n}]`, "b") : t(` ${name} ${n} `, "btn b")) : t(` ${name} ${n} `, "d"));
  });
  lines.push(lr(f, narrow ? [] : [t("←→ filter", "dd")], w, true));
  // The search box: the input's box, under the filters (decision 0107 §2). Focused it is drawn as the input is, else dim.
  const typing = focus === "search";
  let sbox: Line = query != null ? [t(query, "i")] : [];
  if (typing) sbox.push(t(" ", "cur"));
  if (query == null) sbox.push(t("Search extensions…", "dd"));
  if (query != null) {
    const total = on === "installed" ? (c.installed ?? 0) : on === "updates" ? (c.updates ?? 0) : (c.all ?? 0);
    sbox = lr(sbox, [t(`${rows.length} of ${total}`, "d")], Math.max(w - 4, 0), true);
  }
  lines.push(...(typing ? inputBox(sbox, w, m) : boxed([sbox], w)));
  const missing: string[] = [];
  if (p.roles) {
    const r = p.roles;
    const line: Line = [sp(2)];
    const each: [string, string | null | undefined][] = [
      ["session store", r["session-store"]],
      ["provider", r.provider],
      ["client", r.client],
    ];
    each.forEach(([name, by], i) => {
      if (i > 0) line.push(sp(2));
      if (by != null) {
        line.push(g(m, "✓", "ok", "ok"), t(` ${name}`, "d"));
        if (!narrow) line.push(t(` ${by}`, "i"));
      } else {
        missing.push(name);
        line.push(g(m, "✗", "missing", "er"), t(` ${name}`, "er"));
        if (!narrow) line.push(t(" none", "er"));
      }
    });
    lines.push(fit(line, w));
  }
  lines.push([]);
  // What the list's state says, then a missing role, each with its fix.
  const warn = () => g(m, "!", "warn", "at");
  let note: [Seg, string, string] | null = null;
  if (loading) {
    note = [spin("lv"), "fetching the list from orrery-releases · the installed rows work meanwhile", "d"];
  } else if (lost) {
    const text = narrow
      ? l.offline
        ? "No list: offline, nothing cached. r retries."
        : `No list: ${fail}, nothing cached. r retries.`
      : l.offline
        ? "No list: offline, and no copy cached yet. r tries again. orrery install <source> needs no list: a git URL, a folder or npm:<package>."
        : `No list: ${fail}, and no copy cached yet. r tries again. orrery install <source> needs no list: a git URL, a folder or npm:<package>.`;
    note = [warn(), text, "at"];
  } else if (l.offline) {
    const text = narrow
      ? `offline · the list from ${age} ago · installing needs the network`
      : `offline · showing the list from ${age} ago · installing and updating need the network`;
    note = [g(m, "○", "offline", "d"), text, "d"];
  } else if (l.failed != null) {
    const text = narrow
      ? `list failed (${fail}) · the copy from ${age} ago · r retries`
      : `the list failed: ${fail} · showing the copy from ${age} ago · r retries`;
    note = [warn(), text, "at"];
  }
  if (note) {
    lines.push(...para([sp(2), note[0], sp(1)], note[1], w, note[2]));
    lines.push([]);
  }
  for (const role of missing) {
    const [fix, why] =
      role === "provider"
        ? ["Orrery cannot answer", "Orrery cannot answer until one is"]
        : role === "client"
          ? ["nothing draws Orrery", "nothing draws Orrery until one is"]
          : ["sessions are not kept", "sessions are not kept until one is"];
    const text = narrow ? `No ${role}: ${fix}.` : `No ${role} is installed: ${why}. Search "${role}" to find one; orrery install <id> adds it.`;
    lines.push(...para([sp(2), g(m, "✗", "missing", "er"), sp(1)], text, w, "er"));
    lines.push([]);
  }
  // The rows, or what an empty list means.
  if (rows.length === 0) {
    let first: string;
    let then: string;
    if (query != null) {
      first = `Nothing matches "${query}" in names, descriptions, authors, tags or kinds.`;
      then = "Esc clears the search. Not in the list? orrery install takes a git URL, a folder or npm:<package>.";
    } else if (on === "updates") {
      first = "No updates: every installed extension is on its listed version.";
      then = "Built-ins update with Orrery (/update).";
    } else {
      // cells-ts also runs in browsers, where `process` is absent.
      const platform = (globalThis as { process?: { platform?: string } }).process?.platform;
      const sep = platform === "win32" ? "\\" : "/";
      first = `No extensions in ~${sep}.orrery${sep}extensions or .orrery${sep}extensions`;
      then = "orrery install <source>";
    }
    lines.push(...para([sp(2)], first, w, "i"));
    lines.push(...para([sp(2)], then, w, "d"));
  }
  const tail: Line[] = [[]];
  // A batch in flight: a line per extension, then the summary (0107 §4).
  if (p.batch) {
    for (const it of p.batch.items ?? []) {
      const mark =
        it.state === "done" ? g(m, "✓", "done", "ok") : it.state === "failed" ? g(m, "✗", "failed", "er") : m ? t("[running]", "i") : spin("lv");
      tail.push(fit([sp(2), mark, sp(1), t(it.id, "b"), t(` · ${it.step ?? ""}`, "d")], w));
      if (it.state === "failed" && it.fix) tail.push(...para([sp(4)], it.fix, w, "er"));
    }
    if (p.batch.summary) tail.push(fit([sp(2), t(p.batch.summary, "d")], w));
  }
  if (p.totals) tail.push([sp(2), t(fitTotals(p.totals, w - 2), "d")]);
  // The keys of the focused place (decision 0107 §3).
  const retry = lost || (l.failed != null && l.offline !== true);
  const esc = (p.marked ?? []).length === 0 ? "esc close" : "esc unselect";
  let first: string;
  let then: string | null = null;
  if (focus === "search") {
    first = narrow ? "enter the list|esc clear" : "type to search|↑ filters|↓ the list|enter the list|esc clear";
  } else if (focus === "filters") {
    first = narrow ? "←→ filter|enter the list" : "←→ filter|↓ search|enter the list|esc the list";
  } else if (narrow) {
    first = `${retry ? "r retry|" : ""}space select|enter details|${esc}`;
    then = "i install|x remove|p processes";
  } else {
    first = `${retry ? "r retry the list|" : ""}↑↓ move|space select|enter details|←→ filter|${esc}`;
    then = "i install|u update|x remove|l load or unload|p processes";
  }
  tail.push(keys(first, w, 2));
  if (then) tail.push(keys(then, w, 2));
  // Taller than the client's rows: a window of rows around the cursor,
  // `N more above` / `N more below` for the rest (never ↑, the update mark) (two lines a row, one per marker).
  const n = rows.length;
  const room = p.height == null ? Infinity : Math.max(p.height - lines.length - tail.length, 0);
  let from = 0;
  let to = n;
  if (2 * n > room) {
    const k = Math.min(Math.max(Math.floor(Math.max(room - 2, 0) / 2), 1), n);
    const cur = Math.min(cursor ?? 0, n - 1);
    from = Math.min(Math.max(cur - Math.floor(k / 2), 0), n - k);
    to = from + k;
  }
  if (from > 0) lines.push([sp(4), t(`${from} more above`, "d")]);
  for (let i = from; i < to; i++) {
    const r = rows[i]!;
    lines.push(...row(r, focus === "list" && cursor === i, (p.marked ?? []).includes(r.id), w));
  }
  if (to < n) lines.push([sp(4), t(`${n - to} more below`, "d")]);
  lines.push(...tail);
  return lines;
}

/**
 * One row, two lines (decision 0107 §1): the cursor, ✓ when marked, the mark, the name and its version, the
 * new version on the right; under it the kinds, the author and the description (dropped under 60 columns).
 * An unloaded row is dimmed and says so in its parentheses; a failed one's line is the host's subtitle, in red.
 */
function row(r: ExtRowV, cur: boolean, marked: boolean, w: number): Line[] {
  const installed = r.installed === true;
  const dim = installed && r.loaded !== true;
  const mark = r.update != null ? t("↑", "ac") : !installed ? t("○", "d") : t("●", dim ? "dd" : "ok");
  const name = r.name ? r.name : r.id;
  const left: Line = [t(cur ? "❯ " : "  ", cur ? "ac" : ""), marked ? t("✓ ", "ok") : sp(2), mark, sp(1), t(name, dim ? "dd" : "b")];
  if (r.version) left.push(t(dim ? ` (${r.version} · unloaded)` : ` (${r.version})`, dim ? "dd" : "d"));
  const right: Line = r.update != null ? [t(`↑ ${r.update}`, "ac")] : [];
  let first = lr(left, right, w, true);
  if (cur) first = sel(first);
  const cls = r.failed === true ? "er" : dim ? "dd" : "d";
  const author = r.author ?? "";
  const description = r.description ?? "";
  const old = r.failed === true || (author === "" && description === "");
  let text: string;
  if (old && r.subtitle) {
    text = r.subtitle;
  } else {
    const parts: string[] = [];
    if ((r.kinds ?? []).length > 0) parts.push(r.kinds!.join(", "));
    if (author) parts.push(`by ${author}`);
    else if (r.builtin === true) parts.push("comes with Orrery");
    if (w >= WIDE && description) parts.push(description);
    text = parts.join(" · ");
  }
  const second = fit([sp(6), t(tr(text, Math.max(w - 6, 0)), cls)], w);
  return [first, second];
}

/** Header and rows as plain columns, two spaces apart, the cursor's row marked. */
function grid(head: string[], rows: string[][], keep: number[], cursor: number | null, w: number): Line[] {
  const widths = keep.map((c) => Math.max(head[c]!.length, ...rows.map((r) => [...r[c]!].length)));
  const line = (cells: string[], cls: string, on: boolean | null): Line => {
    const l: Line = [on === null ? sp(2) : arrow(on)];
    cells.forEach((cell, k) => {
      if (k > 0) l.push(sp(2));
      l.push(t(ps(cell, widths[k]!), cls));
    });
    return fit(l, w);
  };
  const lines: Line[] = [line(keep.map((c) => head[c]!), "d", null)];
  rows.forEach((r, i) => lines.push(line(keep.map((c) => r[c]!), "", cursor === i)));
  return lines;
}

/** One row's details: each fact on its own line, and the fix when the row failed. Esc goes back to the list. */
function detail(d: DetailV, w: number, m: boolean): Line[] {
  const lines: Line[] = [panelHead(w, d.title, [], "esc back", true, m)];
  for (const [k, v, cls] of d.lines) lines.push(...para([sp(2), t(ps(k, 11), "d")], v, w, cls ?? ""));
  if (d.failed) lines.push([sp(2), t(`orrery ext show ${d.title}`, "er")]);
  lines.push([]);
  lines.push(keys("esc back", w, 2));
  return lines.map((l) => fit(l, w));
}
