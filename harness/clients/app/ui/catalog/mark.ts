// A state's mark, with no drawing and no imports (node runs it as it is, `mark.test.ts`): the one shape, colour and
// word every state dot of the window takes (UX review C6, C7). The shape alone tells the states apart, so the mark
// reads without colour: needs you is a diamond, failed and exited a square, working a ring, done a check (the
// terminal's ✓, UX A7), away a bar, the rest a dot, stopped nothing.

export type MarkShape = "dot" | "ring" | "diamond" | "square" | "check" | "bar" | "none";
/** The kit's token the mark is drawn in (`palette` in `sdk/ui.tsx`). */
export type MarkTone = "lv" | "at" | "ok" | "er" | "d";

/** A session's state (`running`, `working`, `needs-you`, `done`, `exited`, `idle`, `stopped`, `away`: it ran when its machine was last reached) or a tool's (`pending`, `failed`, `cancelled`). */
export function markShape(state: string | null | undefined): MarkShape {
  switch (state) {
    case "working":
    case "pending":
      return "ring";
    case "needs-you":
      return "diamond";
    case "failed":
    case "exited": // the terminal's ■: told from failed by tone and word (a tool fails, a session's terminal exits)
      return "square";
    case "done":
      return "check";
    case "away":
      return "bar";
    case "stopped":
      return "none";
    default:
      return "dot";
  }
}

export function markTone(state: string | null | undefined): MarkTone {
  switch (state) {
    case "running":
    case "working":
    case "pending":
      return "lv";
    case "needs-you":
      return "at";
    case "done":
      return "ok";
    case "failed":
      return "er";
    default:
      return "d";
  }
}

/** What a screen reader says for the mark. */
export const markWord = (state: string | null | undefined): string => (state === "needs-you" ? "needs you" : state === "away" ? "not connected" : String(state ?? ""));
