// Comments on a picture, apart from drawing (`image.tsx` draws them): its size in the pane, which place of it a press
// names, where a pin stands, which threads are on it, and why it takes none.

import type { Mark as Thread, PicturePlace } from "@getorrery/app";

export interface Size {
  width: number;
  height: number;
}
export interface Point {
  x: number;
  y: number;
}

/** What the app reads as a picture to comment on. */
export const PICTURE = /\.(png|jpe?g)$/i;

/** The size a picture of `px` shows at in `room`: whole, and never over its own pixels. */
export function fit(px: Size, room: Size): Size {
  const k = Math.max(0, Math.min(1, room.width / px.width, room.height / px.height));
  return { width: px.width * k, height: px.height * k };
}

/** The place `at` (points from the top left) of a picture shown at `box`, in percent, to one decimal. */
export function spotOf(at: Point, box: Size): Point {
  const percent = (n: number, of: number) => Math.round(Math.max(0, Math.min(1, n / of)) * 1000) / 10;
  return { x: percent(at.x, box.width), y: percent(at.y, box.height) };
}

/** A pin's ring and the number beside it, in points. */
export const RING = 14;
export const BADGE = 22;
const GAP = 3;
/** Where both stand on a picture shown at `box`, by their top left: the number up and to the right, inwards at an edge. */
export function pinAt(spot: Point, box: Size): { ring: Point; badge: Point } {
  const at = { x: (spot.x / 100) * box.width, y: (spot.y / 100) * box.height };
  const away = RING / 2 + GAP;
  return {
    ring: { x: at.x - RING / 2, y: at.y - RING / 2 },
    badge: {
      x: at.x + away + BADGE > box.width ? at.x - away - BADGE : at.x + away,
      y: at.y - away - BADGE < 0 ? at.y + away : at.y - away - BADGE,
    },
  };
}

/** A thread on a picture. */
export type Pin = Thread & { place: PicturePlace };
/** The open ones of `all` on the picture `id`, by number: not those on another picture the file held before. */
export const pinsOn = (all: readonly Thread[], id: string | undefined): Pin[] =>
  all
    .filter((m): m is Pin => m.state === "open" && "picture" in m.place && !!id && (m.place as PicturePlace).picture.id === id)
    .sort((a, b) => (a.place.picture.n ?? 0) - (b.place.picture.n ?? 0));

/** Why `path` takes no comment. `old`: the app gives no pictures; `session`: one runs in its folder; `said`: what the app answered. */
export function whyOff(path: string, o: { old: boolean; session: boolean; said?: string }): string {
  if (!PICTURE.test(path)) return "Only a png or jpg picture takes a comment";
  if (o.old) return "Comments on a picture need a newer Orrery: update the app";
  return o.session && o.said ? o.said : "No session runs in this picture's folder: start one there to comment on it";
}
