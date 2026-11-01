/**
 * A cloud session's live changes and its setup, as cells (platform plan 07,
 * decision 0046) — port of `harness/clients/cells/src/session.rs`.
 *
 * Neither is a UI node the host declares: both come off the session's own
 * events. `orrery.session.changes` is kept by the store (`changes`);
 * `orrery.session.setup` is not, so a client folds each body into a
 * {@link SetupView} as it arrives. Whether the work was pushed, and the PR it
 * opened, is read off the git tool calls in the transcript ({@link gitOutcome}).
 */

import type { TurnView } from "@getorrery/client";
import type { ChangeKind, FileChange, SessionChanges } from "@getorrery/protocol";

import { type Line, type ToolState, g, lr, res, sp, t, tool } from "./cells";
import { toolName } from "./from";

/** The `Custom` name setup progress rides under (decision 0046 §3). */
export const SETUP_EVENT = "orrery.session.setup";
/** How many install lines the setup block keeps under its head. */
export const SETUP_TAIL = 3;
/** How many files the changes block lists before `… n more`. */
export const CHANGES_ROWS = 8;

/** One setup step the runner ran. */
export interface SetupStep {
  cmd: string;
  exitCode: number;
}

/** A container session's setup, folded from its `orrery.session.setup` events. */
export interface SetupView {
  /** `resolving`, `starting`, `started`, `install`, `setup`, `self-heal`, `ready`, `hibernated`, `resumed`, `failed`; empty before the first event. */
  phase: string;
  image: string | null;
  /** Started from the cache layer. */
  fromCache: boolean;
  /** The last install lines, oldest first, at most {@link SETUP_TAIL}. */
  lines: string[];
  /** The steps the setup ran, once it reported. */
  steps: SetupStep[];
  /** The setup's verdict, once it reported. */
  ok: boolean | null;
  /** The self-heal brief, when setup failed and the agent repairs it. */
  brief: string | null;
  /** Why it failed, in words; for `diagnosis`, the node's line (what it noticed, the limit, the key). */
  error: string | null;
  /** For `diagnosis`: the cause (`oom`, `disk`, `stall`, …) and whether it is an error (platform decision 0009 §5). */
  diagnosis: { cause: string; error: boolean } | null;
  /** Drawn: from the first event until the first turn starts after it (a failure stays). */
  visible: boolean;
}

export function emptySetup(): SetupView {
  return { phase: "", image: null, fromCache: false, lines: [], steps: [], ok: null, brief: null, error: null, diagnosis: null, visible: false };
}

/** Fold one event body in; a new view, or the same one when nothing changed. */
export function applySetup(v: SetupView, body: unknown): SetupView {
  const b = (body ?? {}) as Record<string, unknown>;
  if (typeof b["phase"] !== "string") return v;
  const s = (k: string): string | null => (typeof b[k] === "string" ? (b[k] as string) : null);
  const phase = b["phase"];
  const o: SetupView = { ...v, phase, visible: true, lines: [...v.lines], steps: [...v.steps] };
  switch (phase) {
    case "starting":
      o.image = s("image") ?? o.image;
      break;
    case "started":
      o.image = s("image") ?? o.image;
      o.fromCache = b["from_cache"] === true;
      break;
    case "install": {
      const line = s("line");
      if (line !== null) {
        o.lines.push(line);
        if (o.lines.length > SETUP_TAIL) o.lines.shift();
      }
      break;
    }
    case "setup": {
      const r = (b["report"] ?? {}) as Record<string, unknown>;
      o.ok = typeof r["ok"] === "boolean" ? r["ok"] : null;
      if (r["from_cache"] === true) o.fromCache = true;
      o.steps = Array.isArray(r["steps"])
        ? (r["steps"] as Array<Record<string, unknown>>).map((st) => ({
            cmd: typeof st["cmd"] === "string" ? st["cmd"] : "",
            exitCode: typeof st["exit_code"] === "number" ? st["exit_code"] : 0,
          }))
        : [];
      break;
    }
    case "self-heal":
      o.brief = s("brief");
      break;
    case "failed":
      o.error = s("error");
      break;
    case "diagnosis":
      // One line of its own: not under the setup's old steps.
      o.steps = [];
      o.lines = [];
      o.error = s("text");
      o.diagnosis = { cause: s("cause") ?? "", error: b["level"] === "error" };
      break;
  }
  return o;
}

/** The first turn started: the block hides, unless setup failed. */
export function setupTurnStarted(v: SetupView): SetupView {
  return v.visible && v.phase !== "failed" ? { ...v, visible: false } : v;
}

/** Still coming up: no turn can run yet. */
export function setupBusy(v: SetupView): boolean {
  return ["resolving", "starting", "started", "install", "setup", "resumed"].includes(v.phase);
}

/** The head row's words and state. */
export function setupHead(v: SetupView): [string, ToolState] {
  const cache = v.fromCache ? " · from cache" : "";
  switch (v.phase) {
    case "resolving":
      return ["resolving the environment", "run"];
    case "starting":
      return [`starting ${v.image ?? "the container"}`, "run"];
    case "started":
      return [`container up${cache}`, "run"];
    case "install":
      return ["installing", "run"];
    case "setup": {
      if (v.ok === false) return ["failed", "err"];
      const n = v.steps.length;
      return [`done · ${n} step${n === 1 ? "" : "s"}${cache}`, "ok"];
    }
    case "self-heal":
      return ["the agent repairs the setup", "wait"];
    case "ready":
      return [`ready${cache}`, "ok"];
    case "hibernated":
      return ["hibernated · the next message resumes it", "dim"];
    case "resumed":
      return ["resuming", "run"];
    case "failed":
      return ["failed", "err"];
    case "diagnosis":
      return [v.diagnosis ? `node · ${v.diagnosis.cause}` : "node", v.diagnosis?.error ? "err" : "wait"];
    default:
      return [v.phase, "run"];
  }
}

/** The setup block: a tool row named `setup`, then what it ran under `⎿`. */
export function setupLines(v: SetupView, w: number, m: boolean): Line[] {
  if (!v.visible || v.phase === "") return [];
  const [args, st] = setupHead(v);
  const o = tool("setup", args, w, m, st, null, false);
  let first = true;
  const body = (text: string, c: string): void => {
    o.push(...res(text, w, c, first));
    first = false;
  };
  for (const s of v.steps) {
    if (s.exitCode === 0) body(`✓ ${s.cmd}`, "d");
    else body(`✗ ${s.cmd} · exit ${s.exitCode}`, "er");
  }
  if (v.steps.length === 0 && (v.phase === "install" || v.phase === "setup")) {
    for (const l of v.lines) body(l, "dd");
  }
  if (v.phase === "self-heal" && v.brief !== null) body(v.brief.split("\n")[0] ?? "", "at");
  if (v.phase === "failed") body(v.error ?? "setup failed", "er");
  if (v.phase === "diagnosis") body(v.error ?? "", v.diagnosis?.error ? "er" : "at");
  return o;
}

/** What the git tools reported: pushed, and the PR it opened. */
export interface GitOutcome {
  pushed: boolean;
  pr: number | null;
  url: string | null;
}

/** The PR number and URL in `gh pr create`'s output. */
export function prNumber(text: string): [number, string] | null {
  const m = /(\S*\/pull\/)(\d+)/.exec(text);
  if (!m) return null;
  return [Number(m[2]), `${m[1]}${m[2]}`];
}

/** Read the git tool calls of a transcript: the last finished `git.push` and `git.pr`. `null` when neither ran. */
export function gitOutcome(turns: readonly TurnView[]): GitOutcome | null {
  const o: GitOutcome = { pushed: false, pr: null, url: null };
  let any = false;
  for (const tv of turns) {
    for (const s of tv.surfaces) {
      const k = s.kind;
      if (k.t !== "stack" || !k.title || s.status !== "done") continue;
      const name = toolName(k.title);
      if (name === "git.push") {
        o.pushed = true;
        any = true;
      } else if (name === "git.pr") {
        o.pushed = true;
        any = true;
        for (const c of (k.children ?? []).slice(1)) {
          if (c.kind.t !== "text") continue;
          const found = prNumber(c.kind.value);
          if (found) {
            o.pr = found[0];
            o.url = found[1];
            break;
          }
        }
      }
    }
  }
  return any ? o : null;
}

/** What the changes block draws. */
export interface ChangesView {
  /** The store's `changes` (absent before the first event). */
  changes?: SessionChanges | null;
  /** The machine the session runs on, for `streaming from …`. */
  machine?: string | null;
  /** What the git tools reported. */
  git?: GitOutcome | null;
}

/** The files still differing from the index. */
export function changedFiles(c: SessionChanges | null | undefined): FileChange[] {
  return (c?.files ?? []).filter((f) => f.kind !== "clean");
}

/** The right side of the head: `pushed · PR #n`, `pushed`, or `streaming from <machine>`. */
export function changesNote(v: ChangesView): [string, string] | null {
  if (v.git?.pr != null) return [`pushed · PR #${v.git.pr}`, "ok"];
  if (v.git?.pushed) return ["pushed", "ok"];
  return v.machine ? [`streaming from ${v.machine}`, "d"] : null;
}

function kindMark(k: ChangeKind): [string, string] {
  if (k === "added") return ["A", "ok"];
  if (k === "deleted") return ["D", "er"];
  return ["M", "at"];
}

/** The changes block: a head with the totals, then a row a file (at most {@link CHANGES_ROWS}). */
export function changesLines(v: ChangesView, w: number, m: boolean): Line[] {
  const files = changedFiles(v.changes);
  const note = changesNote(v);
  const right: Line = note ? [t(note[0], note[1])] : [];
  if (files.length === 0) {
    return [lr([g(m, "±", "changes", "d"), t(" changes", "b"), t("  no changes yet", "d")], right, w, true)];
  }
  const add = v.changes?.totals.add ?? 0;
  const del = v.changes?.totals.del ?? 0;
  const n = files.length;
  const left: Line = [g(m, "±", "changes", "at"), t(" changes", "b"), t(` · ${n} file${n === 1 ? "" : "s"}`, "d"), sp(2), t(`+${add}`, "ok")];
  if (del > 0) left.push(sp(1), t(`−${del}`, "er"));
  const o: Line[] = [lr(left, right, w, true)];
  for (const f of files.slice(0, CHANGES_ROWS)) {
    const [mark, c] = kindMark(f.kind);
    const r: Line = f.binary ? [t("binary", "d")] : [t(`+${f.add}`, "ok")];
    if (!f.binary && f.del > 0) r.push(sp(1), t(`−${f.del}`, "er"));
    o.push(lr([sp(2), t(mark, c), sp(1), t(f.path, "i")], r, w, true));
  }
  if (n > CHANGES_ROWS) o.push([sp(2), t(`… ${n - CHANGES_ROWS} more`, "d")]);
  return o;
}
