// The one state mark of the window (UX review C6, C7): the Orrery tab's tool rows and status line, the session strip,
// the rail's plates, the pane's chip and Needs you all draw this, in one size. Its shape is `mark.ts`'s.
import { View } from "nsh";
import { ds, palette, tone } from "../sdk/ui.js";
import { markShape, markTone, markWord } from "./mark.js";

/** The mark's side in points; a ring is 2 more, so its stroke sits where a dot's edge would. */
export const MARK = 7;

/**
 * A state's mark. `at`: placed at an icon's corner (`right` and `top` that far out), on a 2-point halo of `halo`
 * (the panel's by default). `angle`: a ring's turn in degrees while it works; none (reduced motion) is a still ring.
 */
export function StateMark(p: { state: string | null | undefined | (() => string | null | undefined); at?: number; halo?: string; angle?: () => number | null }) {
  const st = () => (typeof p.state === "function" ? p.state() : p.state);
  const shape = () => markShape(st());
  const c = () => tone(markTone(st())) ?? palette.d2;
  const ring = () => shape() === "ring";
  const check = () => shape() === "check";
  const bar = () => shape() === "bar";
  const solid = () => bar() || shape() === "dot" || shape() === "diamond" || shape() === "square";
  // A diamond is a square turned: a side of 6 spans 8.5 corner to corner, about a dot's 7.
  const z = () => (ring() ? MARK + 2 : shape() === "none" ? 1 : shape() === "dot" || bar() || check() ? MARK : MARK - 1);
  const turned = () => (shape() === "diamond" ? 45 : ring() ? (p.angle?.() ?? null) : null);
  return (
    <View
      accessibilityLabel={markWord(st())}
      style={{
        ...(p.at != null ? { position: "absolute" as const, right: p.at - (ring() ? 1 : 0), top: p.at - (ring() ? 1 : 0) } : {}),
        width: z(),
        height: bar() ? 2 : z(),
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        borderRadius: shape() === "diamond" || shape() === "square" || bar() ? 1 : z() / 2,
        borderWidth: ring() ? 1.5 : 0,
        borderColor: c(),
        ...(ring() && p.angle?.() != null ? { borderRightColor: "transparent" } : {}),
        ...(turned() != null ? { transform: [{ rotate: `${turned()}deg` }] } : {}),
        // A check sits on the halo's colour at a corner, so the icon under it does not show through its gaps.
        backgroundColor: solid() ? c() : check() && p.at != null ? (p.halo ?? ds.panel) : "transparent",
        boxShadow: p.at != null && (solid() || check()) ? `0 0 0 2px ${p.halo ?? ds.panel}` : undefined,
      }}
    >
      {/* Done: a check, an L turned 45 degrees (the terminal's ✓), in a dot's box. */}
      {check() ? <View style={{ width: 3.5, height: 6, marginTop: -1.5, borderRightWidth: 1.5, borderBottomWidth: 1.5, borderColor: c(), transform: [{ rotate: "45deg" }] }} /> : null}
    </View>
  );
}
