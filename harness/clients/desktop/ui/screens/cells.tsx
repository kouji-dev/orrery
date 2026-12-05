// One cell is 8 by 16 points: what the app's cell-drawn panels are laid out in. A screen the desktop has no
// drawing of yet shows the app's own panel through this, so it works from the first day.
import { View } from "nsh";

export const CELLS = { fontFamily: '"Cascadia Mono", Consolas, monospace', fontSize: 13.65, lineHeight: 16 };

export function OnCells(p: { children?: any }) {
  return <View style={{ flexGrow: 1, ...CELLS }}>{p.children}</View>;
}
