// What the Editor view knows, apart from drawing: where a typed path points, read a file, and save it without
// overwriting a change made on disk since it was read (an agent writes the same files), and this extension's
// diagnostics for it (decision 0149: the editor and its language servers are one extension).

import { call, readTextFile, writeTextFile, type Result } from "@getorrery/app";

export type Problem = { why: string; fix: string };
export type Opened = { ok: true; text: string } | ({ ok: false } & Problem);
/** `conflict`: the file changed on disk since it was read; saving again overwrites it. */
export type Saved = { ok: true } | { ok: false; conflict: true } | ({ ok: false; conflict?: false } & Problem);
/** One diagnostic, 1-based line as people read it. */
export type Diagnostic = { line: number; severity: "error" | "warning" | "info" | "hint"; message: string };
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

function problem(r: Result<unknown>, fix: string): Problem {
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
 * Write `text` to `path` if the file on disk is still `base` (what was read), or when `overwrite` is set. The
 * check and the write are two calls: a change landing between them is overwritten (no lock on the node).
 */
export async function saveFile(path: string, text: string, base: string, overwrite: boolean): Promise<Saved> {
  if (!overwrite) {
    const now = await readTextFile(path);
    if (!now.ok) return { ok: false, ...problem(now, "Check that the machine is connected, then ctrl+s again.") };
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
    .map((d: any) => ({
      line: (Number(d.range?.start?.line) || 0) + 1,
      severity: SEVERITY[Number(d.severity)] ?? "error",
      message: String(d.message).split("\n")[0],
    }))
    .sort((a: Diagnostic, b: Diagnostic) => a.line - b.line);
}

/** Asks this extension's own process (`view.call diagnostics`, decision 0151). */
export async function diagnose(path: string): Promise<Diagnosed> {
  const r = await call("diagnostics", { path });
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
