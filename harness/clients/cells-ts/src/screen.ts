/**
 * The fullscreen layout: `banner (as the thread's first item) → thread → dock
 * → consent → input → footer` — port of `harness/clients/cells/src/screen.rs`.
 *
 * Everything under the thread keeps its rows; the thread gets the rest. The
 * last column is the scroll track, reserved whether or not it shows. A block
 * that starts above the view (the banner's logo) is cut to blank rows rather
 * than drawn half.
 */

import { type Item, type Line, flowItems, lineItem, pad, soft, t } from "./cells";
import { type FooterView, footerLines, newPill } from "./el/chrome";
import { render } from "./el/mod";

/** One element in a region: its id and its props. */
export interface Part {
  el: string;
  props?: unknown;
}

/** A whole screen. */
export interface ScreenView {
  thread?: Part[];
  dock?: Part[];
  consent?: Part[];
  input?: Part[];
  footer?: FooterView | null;
  /** Scrolled up: the first row in view and how many items arrived below. */
  scroll?: [number, number] | null;
}

function parts(ps: Part[], w: number, m: boolean): Item[] {
  const o: Item[] = [];
  for (const p of ps) o.push(...render(p.el, p.props ?? null, w, m));
  return o;
}

/** Where the scroll thumb sits: first row and length, for a view of `th` rows starting at `top` over `total` rows. */
export function thumb(top: number, th: number, total: number): [number, number] {
  const frac = top / Math.max(total - th, 1);
  const len = Math.max(Math.round((th * th) / Math.max(total, 1)), 2);
  const start = Math.round(frac * Math.max(th - len, 0));
  return [start, len];
}

/** The thread's rows at `cw` columns, blocks expanded into the rows they cover. */
export function threadRows(ps: Part[], cw: number, m: boolean): Item[] {
  const src: Item[] = [];
  for (const i of flowItems(soft(() => parts(ps, cw, m)), cw)) {
    const h = i.k === "blk" ? (i.blk.h ?? 1) : 1;
    src.push(i);
    for (let k = 1; k < h; k++) src.push({ k: "skip" });
  }
  return src;
}

/** Fill `w × h` with the screen's regions. */
export function compose(s: ScreenView, w: number, h: number, m: boolean): Item[] {
  const cw = w - 1;
  const below: Item[] = [...parts(s.dock ?? [], w, m), ...parts(s.consent ?? [], w, m), ...parts(s.input ?? [], w, m)];
  if (s.footer != null) below.push(...footerLines(s.footer, w, m).map(lineItem));
  const th = Math.max(h - below.length, 0);
  const src = threadRows(s.thread ?? [], cw, m);
  let trk: [number, number] | null = null;
  let view: Item[];
  if (s.scroll != null) {
    const [top, n] = s.scroll;
    const k = Math.max(th - 1, 0);
    view = src.slice(top, top + k);
    while (view.length < k) view.push(lineItem([]));
    view.push(lineItem(newPill(n, cw)));
    trk = thumb(top, th, src.length);
  } else if (src.length > th) {
    view = src.slice(src.length - th);
  } else {
    view = [...src];
    while (view.length < th) view.push(lineItem([]));
  }
  for (let i = 0; i < view.length; i++) {
    if (view[i].k === "skip") view[i] = lineItem([]);
    else break;
  }
  const o: Item[] = view.map((it, i) => {
    if (it.k !== "line") return it;
    const tk =
      trk != null ? (i >= trk[0] && i < trk[0] + trk[1] ? t("┃", m ? "i" : "ac") : t("│", "dd")) : t(" ", "");
    const l: Line = [...pad(it.line, cw), tk];
    return lineItem(l);
  });
  o.push(...below);
  return o;
}
