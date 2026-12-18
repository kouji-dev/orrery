// Making groups by drag (decision 0167 §3, board `drag-to-group`): a tab from the top bar's strip or a session from
// the rail, dragged over a pane, lights the half of it under the pointer; let go, it joins the pane's tab there. A
// pane's header dragged onto the strip leaves for a tab of its own. The drags start in the strip and the rail; this
// knows where the panes are and what a drop does. Pointer-based: a drop over a view's own window is not seen, so the
// views leave the screen while a drag lasts (`overlay`).
import { computed, signal, untracked, Text, View } from "nsh";
import { ds, keymap, palette, radius } from "@getorrery/app/ui";
import { deskTabs, dropOnPane, paneToNewTab, type DeskTab } from "./tabs.js";
import { PANE_HEAD, TOP, overlay, paneRect, shownPanes } from "./shell.js";

export type Dragged = { tab: string } | { session: string } | { pane: string };
export type Edge = "left" | "right" | "top" | "bottom";
type Box = { x: number; y: number; w: number; h: number };

/** What is dragged now: a tab (its id), a session (its name), or a pane by its header; null between drags. */
export const dragging = signal<Dragged | null>(null);
/** The pointer while a drag lasts, in the window's points. */
const pointer = signal<{ x: number; y: number } | null>(null);
/** A pane's card in the window, as the layout places it. */
export const boxOf = (pane: string): Box | undefined => (shownPanes().some((p) => p.id === pane) ? paneRect(pane) : undefined);

/** The half of `b` nearest `(x, y)`: the edge whose side of the pane the pointer is on, by its distance from it. */
export function edgeAt(b: Box, x: number, y: number): Edge {
  const fx = (x - b.x) / Math.max(1, b.w);
  const fy = (y - b.y) / Math.max(1, b.h);
  const d = { left: fx, right: 1 - fx, top: fy, bottom: 1 - fy };
  return (Object.keys(d) as Edge[]).reduce((a, k) => (d[k] < d[a] ? k : a), "left");
}

const tabOfPane = (pane: string): DeskTab | undefined => deskTabs().find((t) => t.panes.some((p) => p.id === pane));
/** The tab a drag brings, when it is one: its panes join the group. */
const draggedTab = (d: Dragged | null) => (d && "tab" in d ? deskTabs().find((t) => t.id === d.tab) : undefined);

/** The pane under `(x, y)` and its edge there; null outside every pane (or over the pane being dragged). */
function hit(x: number, y: number): { pane: string; edge: Edge } | null {
  const d = untracked(dragging);
  for (const { id: pane } of shownPanes()) {
    const b = paneRect(pane);
    if (x < b.x || y < b.y || x >= b.x + b.w || y >= b.y + b.h) continue;
    // A tab never drops on itself, a pane never on its own card.
    if (d && "pane" in d && d.pane === pane) return null;
    if (d && "tab" in d && tabOfPane(pane)?.id === d.tab) return null;
    return { pane, edge: edgeAt(b, x, y) };
  }
  return null;
}

/** Three at most: the group the drop would make, counted (a session already in the tab moves, it adds none). */
function fits(pane: string, d: Dragged | null): boolean {
  const t = tabOfPane(pane);
  if (!t || !d) return false;
  if ("session" in d) return t.panes.some((p) => p.session === d.session) || t.panes.length < 3;
  return t.panes.length + (draggedTab(d)?.panes.length ?? 1) <= 3;
}

/** Where a drop would land now, and whether it may. */
export const target = computed(() => {
  const at = pointer();
  if (!dragging() || !at) return null;
  const h = hit(at.x, at.y);
  return h ? { ...h, ok: fits(h.pane, dragging()) } : null;
});

let close: (() => void) | null = null;
let unbind: (() => void) | null = null;
function end() {
  dragging.set(null);
  pointer.set(null);
  close?.();
  unbind?.();
  close = unbind = null;
}

/** A drag starts (past its few points of slop): the views leave the screen, Esc cancels it. */
export function startDrag(what: Dragged) {
  end();
  dragging.set(what);
  close = overlay();
  unbind = keymap.bind({ escape: end }, { when: "always" });
}
/** The pointer moved, in the window's points (`pageX`, `pageY`). */
export const dragOver = (x: number, y: number) => untracked(dragging) && pointer.set({ x, y });
/** A drag ended by Esc or lost: nothing happens. */
export const cancelDrag = end;

/**
 * Let go at `(x, y)`: onto a pane's edge, the tab or the session joins its group (refused past three); a pane's
 * header onto the top bar, the pane leaves for a tab of its own. Answers whether something moved; the drag ends.
 */
export function dropAt(x: number, y: number): boolean {
  const d = untracked(dragging);
  if (!d) return false;
  const h = hit(x, y);
  end();
  if ("pane" in d) {
    if (y >= TOP || (tabOfPane(d.pane)?.panes.length ?? 0) < 2) return false;
    paneToNewTab(d.pane);
    return true;
  }
  if (!h || !fits(h.pane, d)) return false;
  dropOnPane(d, h.pane, h.edge);
  return true;
}

// ── What a pane shows while a drag is over it (`.ss-dz`) ─────────────────────────────────────────────────────

/** The drop zone of the pane under the pointer, over everything (the terminals included): mount it once, after them. */
export function DropZones() {
  const b = () => (target() ? boxOf(target()!.pane) : undefined);
  return (
    <>
      {b() ? (
        <View style={{ position: "fixed", left: b()!.x, top: b()!.y, width: b()!.w, height: b()!.h }}>
          <DropZone pane={() => target()?.pane ?? ""} />
        </View>
      ) : null}
    </>
  );
}

/** The half of the pane a drop would fill (4 in from its card, under its header), and what it says. */
function DropZone(p: { pane: () => string }) {
  const on = () => target()?.pane === p.pane();
  const edge = () => target()?.edge ?? "right";
  const ok = () => target()?.ok ?? true;
  // `.ss-dz`: 4 in from the card, under the header; a side half less 6, a top or bottom half less 20.
  const zone = () => {
    const b = boxOf(p.pane()) ?? { w: 0, h: 0 };
    const e = edge();
    const w = e === "left" || e === "right" ? Math.floor(b.w / 2) - 6 : b.w - 8;
    const h = e === "top" || e === "bottom" ? Math.floor(b.h / 2) - 20 : b.h - PANE_HEAD - 8;
    return { left: e === "right" ? b.w - 4 - w : 4, top: e === "bottom" ? b.h - 4 - h : PANE_HEAD + 4, width: w, height: h };
  };
  return (
    <>
    {on() ? (
    <View
      style={{ position: "absolute", ...zone(), alignItems: "center", justifyContent: "center", borderWidth: 2, borderRadius: radius.sm, borderColor: ok() ? ds.ind : palette.er, backgroundColor: (ok() ? ds.ind : palette.er) + "26" }}
    >
      <View style={{ paddingHorizontal: 10, paddingVertical: 3, borderRadius: radius.pill, backgroundColor: ds.elev }}>
        <Text style={{ fontSize: 12, color: palette.ink }}>{ok() ? `Group · ${edge()}` : "A tab holds three at most"}</Text>
      </View>
    </View>
    ) : null}
    </>
  );
}

/** A pane's header dragged (past 6 points): onto the top bar it leaves for a tab of its own. Spread on the header. */
export function headerDrag(pane: () => string) {
  return {
    onMoveShouldSetResponder: (_e: any, g: any) => Math.hypot(g?.dx ?? 0, g?.dy ?? 0) > 6,
    onResponderGrant: () => startDrag({ pane: pane() }),
    onResponderMove: (e: any) => dragOver(Number(e?.pageX ?? e?.nativeEvent?.pageX ?? 0), Number(e?.pageY ?? e?.nativeEvent?.pageY ?? 0)),
    onResponderRelease: (e: any) => void dropAt(Number(e?.pageX ?? e?.nativeEvent?.pageX ?? 0), Number(e?.pageY ?? e?.nativeEvent?.pageY ?? 0)),
    onResponderTerminate: cancelDrag,
  };
}
