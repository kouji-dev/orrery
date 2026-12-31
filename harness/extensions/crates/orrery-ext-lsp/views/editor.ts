// What the Editor view knows, apart from drawing: where a typed path points, read a file, and save it without
// overwriting a change made on disk since it was read (an agent writes the same files), and what this extension's
// process says about it (decision 0149: the editor and its language servers are one extension): diagnostics,
// hover, definition, references, the file's symbols, a search of the project's, and which server serves it.

import { call, readTextFile, writeTextFile, type Result } from "@getorrery/app";

export type Problem = { why: string; fix: string };
export type Opened = { ok: true; text: string } | ({ ok: false } & Problem);
/** `conflict`: the file changed on disk since it was read; saving again overwrites it. */
export type Saved = { ok: true } | { ok: false; conflict: true } | ({ ok: false; conflict?: false } & Problem);
/** A place in the Editor's text: line and column from 0, the column in UTF-16 units as LSP counts. */
export type Caret = { line: number; column: number };
/** One diagnostic, 1-based line as people read it; `range` as the Editor marks it. */
export type Diagnostic = {
  line: number;
  severity: "error" | "warning" | "info" | "hint";
  message: string;
  range: { start: Caret; end: Caret };
};
export type Diagnosed = { ok: true; items: Diagnostic[] } | ({ ok: false } & Problem);

/** A typed path: absolute as it is, else inside the agent's folder. */
export function resolvePath(root: string, typed: string): string {
  const p = typed.trim();
  if (/^([a-zA-Z]:)?[\\/]/.test(p)) return p;
  const sep = root.includes("\\") && !root.includes("/") ? "\\" : "/";
  return root.replace(/[\\/]+$/, "") + sep + p.replace(/^\.[\\/]/, "");
}

export function baseName(path: string): string {
  return path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
}

/** Why a call did not answer: a refusal's own why and fix, else the error and `fix`. */
export function problem(r: Result<unknown>, fix: string): Problem {
  if (r.ok) return { why: "", fix: "" };
  if ("refused" in r) return r.refused;
  return { why: r.error, fix };
}

export async function openFile(path: string): Promise<Opened> {
  const r = await readTextFile(path);
  if (!r.ok) return { ok: false, ...problem(r, "Check the path and that the machine is connected; ctrl+o opens another.") };
  if (r.value.slice(0, 8000).includes("\0")) {
    return { ok: false, why: "This looks like a binary file.", fix: "The editor edits text only; ctrl+o opens another." };
  }
  return { ok: true, text: r.value };
}

/**
 * The Editor's text as the file is written: with the line ends of `base` (what was read: CRLF when it had any) and its
 * final newline when it had one. Files' own (`toDisk` there): an extension ships alone, so it cannot import another's.
 */
export function toDisk(text: string, base: string): string {
  let t = text.replace(/\r\n?/g, "\n");
  if (base.endsWith("\n") && !t.endsWith("\n")) t += "\n";
  return base.includes("\r\n") ? t.replace(/\n/g, "\r\n") : t;
}

/** Whether saving `text` would change the file that held `base`. */
export function isModified(text: string, base: string): boolean {
  return text !== base && toDisk(text, base) !== base;
}

/**
 * Write `text` to `path` if the file on disk is still `base` (what was read), or when `overwrite` is set. The
 * check and the write are two calls: a change landing between them is overwritten (no lock on the node).
 */
export async function saveFile(path: string, text: string, base: string, overwrite: boolean): Promise<Saved> {
  if (!overwrite) {
    const now = await readTextFile(path);
    if (!now.ok) return { ok: false, ...problem(now, "Check that the machine is connected, then ctrl+s again.") };
    if (now.value === text) return { ok: true };
    if (now.value !== base) return { ok: false, conflict: true };
  }
  const w = await writeTextFile(path, text);
  if (!w.ok) return { ok: false, ...problem(w, "Check that the machine is connected, then ctrl+s again.") };
  return { ok: true };
}

const SEVERITY: Record<number, Diagnostic["severity"]> = { 1: "error", 2: "warning", 3: "info", 4: "hint" };

/**
 * The language server's diagnostics as this view shows them. The process answers LSP `Diagnostic` objects, as a
 * list or under `diagnostics`; anything else is read as none.
 */
export function readDiagnostics(value: unknown): Diagnostic[] {
  const list = Array.isArray(value) ? value : Array.isArray((value as any)?.diagnostics) ? (value as any).diagnostics : [];
  return list
    .filter((d: any) => d && typeof d.message === "string")
    .map((d: any) => {
      const start = { line: Number(d.range?.start?.line) || 0, column: Number(d.range?.start?.character) || 0 };
      const end = d.range?.end ? { line: Number(d.range.end.line) || 0, column: Number(d.range.end.character) || 0 } : start;
      return {
        line: start.line + 1,
        severity: SEVERITY[Number(d.severity)] ?? "error",
        message: String(d.message).split("\n")[0],
        range: { start, end },
      };
    })
    .sort((a: Diagnostic, b: Diagnostic) => a.line - b.line);
}

/** Asks this extension's own process (`view.call diagnostics`, decision 0151). */
export async function diagnose(path: string, root?: string): Promise<Diagnosed> {
  const r = await call("diagnostics", root ? { path, root } : { path });
  if (!r.ok) return { ok: false, ...problem(r, "Install a language server for this file's language and save again.") };
  return { ok: true, items: readDiagnostics(r.value) };
}

/** One line for the status strip: `2 errors · 1 warning · line 12: expected …`, or `No problems`. */
export function diagnosticsLine(items: Diagnostic[]): string {
  if (!items.length) return "No problems";
  const count = (s: Diagnostic["severity"]) => items.filter((d) => d.severity === s).length;
  const parts = (["error", "warning"] as const)
    .map((s) => [count(s), s] as const)
    .filter(([n]) => n > 0)
    .map(([n, s]) => `${n} ${s}${n === 1 ? "" : "s"}`);
  const first = items[0]!;
  return `${parts.join(" · ") || `${items.length} note${items.length === 1 ? "" : "s"}`} · line ${first.line}: ${first.message}`;
}

/** The Editor's `diagnostics` prop: its marks, in the shape it takes. */
export function marks(items: Diagnostic[]): { range: Diagnostic["range"]; severity: Diagnostic["severity"]; message: string }[] {
  return items.map((d) => ({ range: d.range, severity: d.severity, message: d.message }));
}

// ── The language server's answers ───────────────────────────────────────────

/** Over this, the process sends nothing to the server, and the view does not ask. */
export const LARGE = 2 * 1024 * 1024;

/** A place in a file: `line` and `character` from 0. */
export type Place = { path: string; line: number; character: number };
/** A symbol: `kind` a word (`function`, `struct`); `path` when it is in another file. */
export type Sym = { name: string; kind: string; line: number; character: number; container?: string; path?: string };
export type Status = { server: string; language: string; state: "not started" | "starting" | "indexing" | "ready"; progress?: string };
export type Answer<T> = { ok: true; value: T } | ({ ok: false } & Problem);

/** One call to the process. Its refusals say the fix themselves (the key to set, what to install). */
async function ask<T>(method: string, params: Record<string, unknown>, read: (v: unknown) => T): Promise<Answer<T>> {
  const r = await call(method, params);
  if (!r.ok) return { ok: false, ...problem(r, "") };
  return { ok: true, value: read(r.value) };
}

const at = (path: string, root: string, c: Caret) => ({ path, root, line: c.line, character: c.column });

export const hoverAt = (path: string, root: string, c: Caret) => ask("hover", at(path, root, c), readHover);
export const definitionAt = (path: string, root: string, c: Caret) => ask("definition", at(path, root, c), readPlaces);
export const referencesAt = (path: string, root: string, c: Caret) => ask("references", at(path, root, c), readPlaces);
export const symbolsOf = (path: string, root: string) => ask("symbols", { path, root }, readSymbols);
export const searchSymbols = (path: string, root: string, query: string) => ask("workspaceSymbols", { path, root, query }, readSymbols);
export const statusOf = (path: string, root: string) => ask("status", { path, root }, readStatus);

/** The hover's markdown, as text; empty when the server knows nothing there. */
export function readHover(v: unknown): string {
  const c = (v as any)?.contents;
  return typeof c === "string" ? c.trim() : "";
}

/** The hover's markdown as lines to read: code fences dropped, blank runs folded, at most `max` lines (… after). */
export function hoverLines(md: string, max: number): string {
  const lines = md
    .split("\n")
    .filter((l) => !/^\s*```/.test(l))
    .filter((l, i, all) => l.trim() || (i > 0 && all[i - 1]!.trim()));
  while (lines.length && !lines[lines.length - 1]!.trim()) lines.pop();
  return lines.length > max ? [...lines.slice(0, max), "…"].join("\n") : lines.join("\n");
}

/** `definition` and `references` answers: a place has a `path` (the process decodes the server's uri). */
export function readPlaces(v: unknown): Place[] {
  if (!Array.isArray(v)) return [];
  return v
    .filter((p: any) => p && typeof p.path === "string")
    .map((p: any) => ({ path: p.path, line: Number(p.line) || 0, character: Number(p.character) || 0 }));
}

export function readSymbols(v: unknown): Sym[] {
  if (!Array.isArray(v)) return [];
  return v
    .filter((s: any) => s && typeof s.name === "string")
    .map((s: any) => ({
      name: s.name,
      kind: typeof s.kind === "string" ? s.kind : "symbol",
      line: Number(s.line) || 0,
      character: Number(s.character) || 0,
      ...(typeof s.container === "string" ? { container: s.container } : {}),
      ...(typeof s.path === "string" ? { path: s.path } : {}),
    }));
}

export function readStatus(v: unknown): Status {
  const s = (v ?? {}) as any;
  const state = ["not started", "starting", "indexing", "ready"].includes(s.state) ? s.state : "not started";
  return { server: String(s.server ?? "language server"), language: String(s.language ?? ""), state, ...(s.progress ? { progress: String(s.progress) } : {}) };
}

/** The outline: symbols whose name holds `filter` (any case), grouped by kind in the order kinds first appear, by line within. */
export function outline(symbols: Sym[], filter: string): { kind: string; items: Sym[] }[] {
  const f = filter.trim().toLowerCase();
  const groups = new Map<string, Sym[]>();
  for (const s of symbols) {
    if (f && !s.name.toLowerCase().includes(f)) continue;
    groups.set(s.kind, [...(groups.get(s.kind) ?? []), s]);
  }
  return [...groups].map(([kind, items]) => ({ kind, items: items.sort((a, b) => a.line - b.line) }));
}

/** The status line: which server, and whether it is starting or indexing; empty when none serves the file. */
export function statusText(s: Answer<Status> | undefined, large: boolean): string {
  if (large) return "Over 2 MB: the language server is not asked about this file.";
  if (!s) return "Asking the language server…";
  // No server: the diagnostics line says why and what to set, once.
  if (!s.ok) return "";
  const v = s.value;
  if (v.state === "starting") return `${v.server} · starting…`;
  if (v.state === "indexing") return `${v.server} · indexing${v.progress ? `: ${v.progress}` : ""}…`;
  if (v.state === "not started") return `${v.server} · not started`;
  return v.server;
}

/** The same file, however its path is written (separators; the case of a Windows path). */
export function samePath(a: string, b: string): boolean {
  const norm = (p: string) => {
    const s = p.replace(/\\/g, "/");
    return /^[a-zA-Z]:/.test(s) ? s.toLowerCase() : s;
  };
  return norm(a) === norm(b);
}

/** `src/shop.rs:12`, from the folder: where a reference or a symbol of another file is. */
export function placeText(root: string, p: { path: string; line: number }): string {
  const r = root.replace(/[\\/]+$/, "");
  const rel = r && samePath(p.path.slice(0, r.length), r) ? p.path.slice(r.length).replace(/^[\\/]/, "") : p.path;
  return `${rel}:${p.line + 1}`;
}
