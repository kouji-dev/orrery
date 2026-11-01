/**
 * Who has the keyboard.
 *
 * At most one thing does, and the order is not negotiable: policy first (a
 * consent bar is blocking something), then a surface that is asking, then the
 * composer. Two components listening to the same keypress is how a TUI gets a
 * reputation for eating input.
 */

import { choosingLine, type PromptView, type StoreState, type SurfaceView, type TurnView } from "@getorrery/client";

/** What has the keyboard. */
export type Focus = "consent" | "surface" | "composer";

/** The first prompt nobody has answered yet, anywhere in the transcript. */
export function pendingPrompt(state: StoreState): PromptView | null {
  for (const turn of state.turns) {
    for (const prompt of turn.prompts) {
      if (prompt.resolved === null) return prompt;
    }
  }
  return null;
}

/** Whether a surface kind asks something: a question or a form, or a stack
 * (not folded) holding one - the trust prompt is its facts, then the question. */
function asks(kind: SurfaceView["kind"]): boolean {
  if (kind.t === "question" || kind.t === "form") return true;
  if (kind.t === "stack" && !kind.collapsed) return (kind.children ?? []).some((c) => asks(c.kind));
  return false;
}

/** The surface in a turn that is waiting for an answer, if any. The answer is
 * addressed to it, the surface that was put up, even when the question sits
 * inside a stack. */
export function askingSurface(turn: TurnView | null, conn = 0): SurfaceView | null {
  if (!turn) return null;
  for (const surface of turn.surfaces) {
    const open = surface.status !== "done" && surface.status !== "cancelled" && surface.status !== "failed";
    // Another connection's question is theirs to answer (decision 0058).
    if (open && asks(surface.kind) && choosingLine(surface.requester, conn) === null) return surface;
  }
  return null;
}

/** Who gets the next keypress. */
export function focusOf(prompt: PromptView | null, live: TurnView | null, conn = 0): Focus {
  if (prompt) return "consent";
  if (askingSurface(live, conn)) return "surface";
  return "composer";
}
