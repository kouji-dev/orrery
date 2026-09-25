/** Transcript blocks: the pieces a turn is made of — port of `el/block.rs`. */

import { type Line, type Outcome, type ToolState, fit, g, keys, outcome, para, prose, res, sp, t, tool, user } from "../cells";
import { type FoldView, fold } from "./chrome";

/** How a turn ended, as the fixtures spell it (`int` and `err` are aliases). */
export type OutcomeKind = "done" | "interrupted" | "int" | "error" | "err";

/** A tool call's state, as the fixtures spell it. */
export type ToolSt = ToolState;

function outcomeOf(k: OutcomeKind): Outcome {
  if (k === "int" || k === "interrupted") return "interrupted";
  if (k === "err" || k === "error") return "error";
  return "done";
}

/** One piece of a turn, tagged by `b`. */
export type Block =
  | { b: "user"; text: string }
  | { b: "prose"; text: string; caret?: boolean; dim?: boolean }
  | { b: "tool"; name: string; args?: string; st?: ToolSt; dur?: string | null; sel?: boolean }
  | { b: "res"; text: string; c?: string; first?: boolean }
  | { b: "outcome"; k: OutcomeKind; detail: string }
  | { b: "note"; text: string; c?: string }
  | { b: "empty" }
  | { b: "blank" }
  | { b: "keys"; spec: string; lead?: number }
  | ({ b: "fold" } & FoldView)
  | { b: "steer"; text: string; pending?: boolean }
  | { b: "done"; text: string }
  | { b: "queued"; text: string }
  | { b: "alert"; kind: string; text: string }
  | { b: "raw"; runs: [string, string][] };

/** Draw blocks at `w` columns. */
export function blocks(bs: Block[], w: number, m: boolean): Line[] {
  const o: Line[] = [];
  for (const b of bs) {
    switch (b.b) {
      case "user":
        o.push(...user(b.text, w));
        break;
      case "prose":
        o.push(...prose(b.text, w, b.dim ?? false, b.caret ?? false));
        break;
      case "tool":
        o.push(...tool(b.name, b.args ?? "", w, m, b.st ?? "ok", b.dur ?? null, b.sel ?? false));
        break;
      case "res":
        o.push(...res(b.text, w, b.c ?? "d", b.first ?? true));
        break;
      case "outcome":
        o.push(outcome(outcomeOf(b.k), b.detail, w, m));
        break;
      case "note":
        o.push(...para([sp(2)], b.text, w, b.c ?? "d", null));
        break;
      case "empty":
        o.push([t("● ", "d"), t("(empty response)", "d")]);
        break;
      case "blank":
        o.push([]);
        break;
      case "keys":
        o.push(keys(b.spec, w, b.lead ?? 0));
        break;
      case "fold":
        for (const i of fold(b, w, m)) if (i.k === "line") o.push(i.line);
        break;
      case "steer":
        o.push(fit([t("↳ ", "ac"), t(b.pending ? "steer pending: " : "steer: ", "d"), t(b.text, "i")], w));
        break;
      case "done":
        o.push(fit([g(m, "✓", "done", "ok"), t(` ${b.text}`, "d")], w));
        break;
      case "queued":
        o.push(fit([t("⎿ ", "dd"), t("queued: ", "d"), t(b.text, "i")], w));
        break;
      case "alert": {
        const [glyph, word, c] = b.kind === "error" ? ["✗", "error", "er"] : ["▲", "warn", "at"];
        o.push(...para([sp(2), g(m, glyph, word, c), sp(1)], b.text, w, c, null));
        break;
      }
      case "raw":
        o.push(b.runs.map(([x, c]) => t(x, c)));
        break;
      default:
        throw new Error(`unknown variant \`${(b as { b: string }).b}\``);
    }
  }
  return o;
}
