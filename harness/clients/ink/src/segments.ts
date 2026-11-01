/**
 * An extension's model call or agent drawn as its own nested block (decision
 * 0076 §3, §5): header `<ext> · model`, the prompt, the answer, its usage —
 * folded once finished, failed on `SUBAGENT_ERROR`. The store says which
 * surfaces belong to which segment; the grouping is the drawing client's.
 */

import type { SegmentView, SurfaceStore, SurfaceView, TurnView } from "@getorrery/client";
import type { Surface } from "@getorrery/protocol";

function usageLine(usage: unknown): string | null {
  const u = usage as { input_tokens?: number; output_tokens?: number } | null;
  if (!u || typeof u !== "object") return null;
  const n = (u.input_tokens ?? 0) + (u.output_tokens ?? 0);
  return n > 0 ? `${n} tokens` : null;
}

/** One segment as a stack surface, holding its members. */
export function segmentSurface(seg: SegmentView, members: SurfaceView[]): SurfaceView {
  const children: Surface[] = [];
  if (seg.description !== "") children.push({ kind: { t: "text", value: seg.description, style: "muted" } });
  for (const m of members) children.push({ id: m.id, kind: m.kind, status: m.status });
  const used = usageLine(seg.usage);
  if (used !== null) children.push({ kind: { t: "text", value: used, style: "muted" } });
  if (seg.error) children.push({ kind: { t: "text", value: seg.error.message, style: "error" } });
  return {
    id: seg.id,
    status: seg.status,
    kind: { t: "stack", dir: "column", title: `${seg.ext} · ${seg.what}`, collapsed: seg.status !== "running", children },
  };
}

/**
 * The turn with each segment's surfaces folded into one block: under the call
 * that caused it when that call is in the turn, else where its first message was.
 * The same turn object when it holds no segment, so caches keyed on it hold.
 */
export function withSegments(turn: TurnView, store: SurfaceStore): TurnView {
  const segs = store.segments().filter((s) => s.turn === turn.id);
  if (segs.length === 0) return turn;
  let surfaces: SurfaceView[] = turn.surfaces.map((s) => ({ ...s }));
  for (const seg of segs) {
    const members = surfaces.filter((s) => seg.surfaces.includes(s.id));
    const block = segmentSurface(seg, members);
    const parent = seg.parentToolCallId === null ? undefined : surfaces.find((s) => s.id === seg.parentToolCallId);
    const at = surfaces.findIndex((s) => seg.surfaces.includes(s.id));
    surfaces = surfaces.filter((s) => !seg.surfaces.includes(s.id));
    if (parent && parent.kind.t === "stack") {
      parent.kind = { ...parent.kind, children: [...(parent.kind.children ?? []), block as Surface] };
    } else if (at >= 0) surfaces.splice(Math.min(at, surfaces.length), 0, block);
    else surfaces.push(block);
  }
  return { ...turn, surfaces };
}
