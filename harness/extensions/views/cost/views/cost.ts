// What the Cost view knows, apart from drawing: read Claude Code's session files (one JSONL per session, one folder
// per project, under the folder `claudeProjects` names), count each answer's tokens once, price them by model
// (`./prices`), and add them up by day, session and project.

import { listDir, readTextFile, settings, type Result } from "@getorrery/app";
import { priceOf } from "./prices";

/** At most this many session files are read; the rest are counted and said. */
export const MAX_FILES = 200;
/** What a view may read in one file (the host refuses more). */
export const MAX_BYTES = 4 * 1024 * 1024;

export interface Usage {
  in: number;
  out: number;
  cacheWrite: number;
  cacheRead: number;
}

/** One answer of the model: its tokens and, when its model has a price, what they cost. */
export interface Entry extends Usage {
  time: number;
  /** Local date, `YYYY-MM-DD`. */
  day: string;
  model: string;
  session: string;
  project: string;
  cost?: number;
}

export interface Sum extends Usage {
  /** What the priced entries cost. */
  cost: number;
  entries: number;
  /** Entries whose model has no price: their tokens are in, their cost is not. */
  unpriced: number;
}

export type Problem = { why: string; fix: string };

const zero = (): Sum => ({ in: 0, out: 0, cacheWrite: 0, cacheRead: 0, cost: 0, entries: 0, unpriced: 0 });
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);
const pad = (n: number) => String(n).padStart(2, "0");

export function dayKey(t: number): string {
  const d = new Date(t);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** A path's last part, whatever its slashes. */
export const base = (p: string) => p.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? p;

/** What `usage` costs on `model`, or undefined when the model has no price. */
export function costOf(model: string, u: Usage & { cacheWrite1h?: number }): number | undefined {
  const p = priceOf(model);
  if (!p) return undefined;
  const r = p.above100k && u.in + u.cacheWrite + u.cacheRead > 100_000 ? p.above100k : p;
  const w1h = Math.min(u.cacheWrite1h ?? 0, u.cacheWrite);
  return (u.in * r.in + u.out * r.out + (u.cacheWrite - w1h) * r.cacheWrite + w1h * r.cacheWrite1h + u.cacheRead * r.cacheRead) / 1e6;
}

/**
 * One session file: each line a JSON record; an assistant record carries `message.usage`. The same answer is
 * written several times while it streams: `seen` (message id and request id) keeps the first only, across files.
 */
export function parseSession(text: string, project: string, session: string, seen = new Set<string>()): Entry[] {
  const out: Entry[] = [];
  for (const line of text.split("\n")) {
    if (!line.includes('"usage"')) continue;
    let rec: any;
    try {
      rec = JSON.parse(line);
    } catch {
      continue; // a line cut while Claude Code was writing it
    }
    const m = rec?.message;
    const u = m?.usage;
    if (!u || typeof m.model !== "string") continue;
    const key = `${m.id ?? ""}:${rec.requestId ?? ""}`;
    if (key !== ":" && seen.has(key)) continue;
    seen.add(key);
    const usage = {
      in: num(u.input_tokens),
      out: num(u.output_tokens),
      cacheWrite: num(u.cache_creation_input_tokens),
      cacheRead: num(u.cache_read_input_tokens),
      cacheWrite1h: num(u.cache_creation?.ephemeral_1h_input_tokens),
    };
    if (!usage.in && !usage.out && !usage.cacheWrite && !usage.cacheRead) continue;
    const time = Date.parse(rec.timestamp);
    if (!Number.isFinite(time)) continue;
    out.push({
      time,
      day: dayKey(time),
      model: m.model,
      session: typeof rec.sessionId === "string" ? rec.sessionId : session,
      project: typeof rec.cwd === "string" && rec.cwd ? base(rec.cwd) : project,
      in: usage.in,
      out: usage.out,
      cacheWrite: usage.cacheWrite,
      cacheRead: usage.cacheRead,
      cost: costOf(m.model, usage),
    });
  }
  return out;
}

function add(s: Sum, e: Entry) {
  s.in += e.in;
  s.out += e.out;
  s.cacheWrite += e.cacheWrite;
  s.cacheRead += e.cacheRead;
  s.entries++;
  if (e.cost === undefined) s.unpriced++;
  else s.cost += e.cost;
}

export type Range = 1 | 7 | 30;
export const RANGES: { label: string; days: Range }[] = [
  { label: "Today", days: 1 },
  { label: "7 days", days: 7 },
  { label: "30 days", days: 30 },
];

export interface SessionRow extends Sum {
  session: string;
  project: string;
  /** The model it used most (by entries). */
  model: string;
  last: number;
}
export interface ProjectRow extends Sum {
  project: string;
}
export interface DayRow extends Sum {
  day: string;
}

export interface Report {
  today: Sum;
  week: Sum;
  month: Sum;
  /** In the range, the latest first. */
  sessions: SessionRow[];
  /** In the range, the dearest first. */
  projects: ProjectRow[];
  /** One per day, the oldest first: the range's days, 7 for Today. */
  days: DayRow[];
}

/** The first day of the `days` ending today. */
const since = (now: number, days: number) => {
  const d = new Date(now);
  d.setDate(d.getDate() - (days - 1));
  return dayKey(d.getTime());
};

export function summarize(entries: Entry[], now: number, range: Range): Report {
  const [today, week, month] = [since(now, 1), since(now, 7), since(now, 30)];
  const from = since(now, range);
  const r: Report = { today: zero(), week: zero(), month: zero(), sessions: [], projects: [], days: [] };
  const sessions = new Map<string, SessionRow & { models: Map<string, number> }>();
  const projects = new Map<string, ProjectRow>();
  const chartFrom = since(now, range === 1 ? 7 : range);
  const days = new Map<string, DayRow>();
  for (let i = (range === 1 ? 7 : range) - 1; i >= 0; i--) {
    const d = since(now, i + 1);
    days.set(d, { day: d, ...zero() });
  }
  for (const e of entries) {
    if (e.day >= today) add(r.today, e);
    if (e.day >= week) add(r.week, e);
    if (e.day >= month) add(r.month, e);
    if (e.day >= chartFrom) {
      const d = days.get(e.day);
      if (d) add(d, e);
    }
    if (e.day < from) continue;
    let s = sessions.get(e.session);
    if (!s) sessions.set(e.session, (s = { session: e.session, project: e.project, model: e.model, last: 0, models: new Map(), ...zero() }));
    add(s, e);
    s.last = Math.max(s.last, e.time);
    s.models.set(e.model, (s.models.get(e.model) ?? 0) + 1);
    let p = projects.get(e.project);
    if (!p) projects.set(e.project, (p = { project: e.project, ...zero() }));
    add(p, e);
  }
  r.sessions = [...sessions.values()]
    .map(({ models, ...s }) => ({ ...s, model: [...models].sort((a, b) => b[1] - a[1])[0][0] }))
    .sort((a, b) => b.last - a.last);
  r.projects = [...projects.values()].sort((a, b) => b.cost - a.cost || tokens(b) - tokens(a));
  r.days = [...days.values()];
  return r;
}

export const tokens = (u: Usage) => u.in + u.out + u.cacheWrite + u.cacheRead;

export function money(n: number): string {
  if (n > 0 && n < 0.01) return "<$0.01";
  return `$${n.toFixed(2)}`;
}

/** A sum's cost in words: `$1.20`, `$1.20 + unknown` when some of it has no price, `unknown` when none has. */
export function costText(s: Sum): string {
  if (s.entries && s.unpriced === s.entries) return "unknown";
  return s.unpriced ? `${money(s.cost)} + unknown` : money(s.cost);
}

/** `950`, `12.3k`, `4.5M`. */
export function count(n: number): string {
  if (n < 1000) return String(n);
  if (n < 1e6) return `${(n / 1e3).toFixed(n < 1e4 ? 1 : 0)}k`;
  return `${(n / 1e6).toFixed(n < 1e7 ? 1 : 0)}M`;
}

/** A model id without its vendor and date: `claude-opus-4-8-20260101` -> `opus-4-8`. */
export const shortModel = (m: string) => m.replace(/^claude-/, "").replace(/-\d{8}$/, "");

export interface Scanned {
  ok: true;
  entries: Entry[];
  /** Session files found, read, skipped for size, and failed to read. */
  files: number;
  read: number;
  tooBig: number;
  failed: number;
}
export type Scan = Scanned | ({ ok: false } & Problem);

const SETTING = "claudeProjects";
export const SETTING_LINE = `${SETTING} = "<your home>/.claude/projects" under [extensions.cost] in config.toml`;

/** Where Claude Code keeps its sessions, from `[extensions.cost] claudeProjects`; undefined when not set. */
export function projectsDir(s: Readonly<Record<string, unknown>> = settings()): string | undefined {
  const v = s[SETTING];
  return typeof v === "string" && v.trim() ? v.trim().replace(/[\\/]+$/, "") : undefined;
}

/** What the view shows for its settings: loading until they arrive, the notice with its fix, or the folder to read. */
export type Shown = { kind: "loading" } | ({ kind: "unset" } & Problem) | { kind: "read"; dir: string };

export function shown(s: Readonly<Record<string, unknown>> | undefined): Shown {
  if (!s) return { kind: "loading" };
  const dir = projectsDir(s);
  return dir ? { kind: "read", dir } : { kind: "unset", why: "Say where Claude Code keeps its sessions", fix: `Add ${SETTING_LINE}, then reload this view.` };
}

/** The folder to read now: a new one only, so a settings change that keeps the folder reads nothing. */
export const toRead = (last: string | undefined, s: Shown): string | undefined => (s.kind === "read" && s.dir !== last ? s.dir : undefined);

/**
 * The settings once the app has sent them, else undefined. A view starts on the app's empty placeholder and the
 * first state answer replaces it, so a new record (or one with keys) has arrived. Call once, when the view starts.
 */
export function sentSettings(): () => Readonly<Record<string, unknown>> | undefined {
  const first = settings();
  return () => {
    const s = settings();
    return s !== first || Object.keys(s).length ? s : undefined;
  };
}

function problem(r: Result<unknown>, dir: string): Problem {
  if (r.ok) return { why: "", fix: "" };
  if ("refused" in r) return r.refused;
  if (/os error (2|3)\b|cannot find|no such file|not found/i.test(r.error)) {
    return { why: `No Claude Code sessions at ${dir}.`, fix: `Start Claude Code once, or point ${SETTING_LINE}. Then press r.` };
  }
  return { why: r.error, fix: "Check that the machine is connected, then press r." };
}

/**
 * Every session file under `dir` (`<project>/<session>.jsonl`), at most MAX_FILES of them, MAX_BYTES each; the
 * answers counted once. Files are read eight at a time.
 */
export async function scan(dir: string): Promise<Scan> {
  const top = await listDir(dir);
  if (!top.ok) return { ok: false, ...problem(top, dir) };
  const files: { path: string; project: string; size: number }[] = [];
  for (const d of top.value.filter((e) => e.kind === "dir")) {
    const l = await listDir(`${dir}/${d.name}`);
    if (!l.ok) continue;
    for (const f of l.value) if (f.kind === "file" && f.name.endsWith(".jsonl")) files.push({ path: `${dir}/${d.name}/${f.name}`, project: d.name, size: f.size ?? 0 });
  }
  const small = files.filter((f) => f.size <= MAX_BYTES);
  // shortcut: the listing has no dates, so the first MAX_FILES in listing order are read, not the newest; upgrade when listDir answers `modified`.
  const chosen = small.slice(0, MAX_FILES);
  const seen = new Set<string>();
  const entries: Entry[] = [];
  let failed = 0;
  for (let i = 0; i < chosen.length; i += 8) {
    const batch = chosen.slice(i, i + 8);
    const texts = await Promise.all(batch.map((f) => readTextFile(f.path)));
    texts.forEach((t, j) => {
      if (!t.ok) return void failed++;
      entries.push(...parseSession(t.value, batch[j].project, base(batch[j].path).replace(/\.jsonl$/, ""), seen));
    });
  }
  return { ok: true, entries, files: files.length, read: chosen.length - failed, tooBig: files.length - small.length, failed };
}

/** What was left out of a scan, in words; empty when nothing was. */
export function scanNote(s: Scanned): string {
  const parts: string[] = [];
  const unread = s.files - s.tooBig - s.read - s.failed;
  if (unread > 0) parts.push(`Read ${s.read} of ${s.files} session files (at most ${MAX_FILES}); the rest are not counted.`);
  if (s.tooBig) parts.push(`${s.tooBig} over 4 MiB not read.`);
  if (s.failed) parts.push(`${s.failed} could not be read.`);
  return parts.join(" ");
}
