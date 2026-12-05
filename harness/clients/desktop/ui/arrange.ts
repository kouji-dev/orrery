// The layout's moves with no drawing and no imports (node runs it as it is, `arrange.test.ts`): every pane view as a
// row a draft changes, and the `[layout]` lists the draft writes (as the terminal's layout mode writes them).

export type Region = "left" | "right" | "below";
/** Where a row is: its pane, or off screen. */
export type Spot = Region | "hidden";
export interface Row {
  key: string;
  title: string;
  region: Region;
  hidden: boolean;
  /** `[layout]` names it but no extension gives it: kept in the file as it is, never moved. */
  installed: boolean;
}
/** `[layout]` as the file has it. */
export interface Lists {
  right?: string[];
  left?: string[];
  below?: string[];
  hidden?: string[];
}

export const PLACES: Record<Region, string> = { left: "pane.left", right: "pane.right", below: "below" };
const REGION: Record<string, Region> = { "pane.left": "left", "pane.right": "right", below: "below" };
export const REGIONS: Region[] = ["right", "left", "below"];

export const spot = (r: Row): Spot => (r.hidden ? "hidden" : r.region);

/** The pane views in the order given, then the ones `[layout]` names that are not installed. */
export function rowsOf(views: { key: string; title: string; place: string }[], hidden: string[], file: Lists = {}): Row[] {
  const rows: Row[] = views.filter((v) => REGION[v.place]).map((v) => ({ key: v.key, title: v.title, region: REGION[v.place], hidden: hidden.includes(v.key), installed: true }));
  for (const region of REGIONS)
    for (const key of file[region] ?? [])
      if (!rows.some((r) => r.key === key)) rows.push({ key, title: key, region, hidden: (file.hidden ?? []).includes(key), installed: false });
  return rows;
}

/** `key` to a pane (last among its new neighbours, as layout mode moves) or off screen; shown again in place. */
export function place(rows: Row[], key: string, to: Spot): Row[] {
  const r = rows.find((x) => x.key === key);
  if (!r || !r.installed) return rows;
  if (to === "hidden" || to === r.region) return rows.map((x) => (x.key === key ? { ...x, hidden: to === "hidden" } : x));
  return [...rows.filter((x) => x.key !== key), { ...r, region: to, hidden: false }];
}

/** `key` swapped with its neighbour in the same spot (only among `among` when given); the same list when it cannot. */
export function shift(rows: Row[], key: string, by: -1 | 1, among?: string[]): Row[] {
  const i = rows.findIndex((x) => x.key === key);
  if (i < 0) return rows;
  const same = (x: Row) => spot(x) === spot(rows[i]) && (!among || among.includes(x.key));
  let j = i + by;
  while (j >= 0 && j < rows.length && !same(rows[j])) j += by;
  if (j < 0 || j >= rows.length) return rows;
  const out = rows.slice();
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

/** The draft `orrery.layout` writes: each pane's keys in order (hidden ones too), and every hidden key (`others`: ones that are not pane views). */
export function draft(rows: Row[], others: string[] = []): Required<Lists> {
  const keys = (r: Region) => rows.filter((x) => x.region === r).map((x) => x.key);
  const hidden = rows.filter((x) => x.hidden).map((x) => x.key);
  return { right: keys("right"), left: keys("left"), below: keys("below"), hidden: [...others.filter((k) => !rows.some((x) => x.key === k)), ...hidden] };
}

/** The views in the draft's order, each with its new place; the rest (tabs, footers, popups) after them. */
export function order<V extends { key: string; place: string }>(views: V[], rows: Row[]): V[] {
  const pane = rows.flatMap((r) => {
    const v = views.find((x) => x.key === r.key);
    return v ? [{ ...v, place: PLACES[r.region] } as V] : [];
  });
  return [...pane, ...views.filter((v) => !REGION[v.place])];
}

/** The tab row under a point, if any. */
export function dropAt(rects: { region: Region; x: number; y: number; w: number; h: number }[], x: number, y: number): Region | null {
  return rects.find((r) => x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)?.region ?? null;
}

export function selfCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  const views = [
    { key: "a", title: "A", place: "pane.right" },
    { key: "t", title: "T", place: "tab" },
    { key: "b", title: "B", place: "pane.right" },
    { key: "c", title: "C", place: "below" },
  ];
  const rows = rowsOf(views, ["c"], { left: ["gone"], right: ["a"], hidden: ["gone"] });
  eq(rows.map((r) => `${r.key}:${spot(r)}:${r.installed}`), ["a:right:true", "b:right:true", "c:hidden:true", "gone:hidden:false"], "rows");
  // Moved: last in its new pane; the file keeps the one not installed.
  const moved = place(rows, "a", "left");
  eq(draft(moved, ["c", "foot"]), { right: ["b"], left: ["gone", "a"], below: ["c"], hidden: ["foot", "c", "gone"] }, "move");
  eq(place(rows, "gone", "right"), rows, "not installed stays");
  // Shown again where it was.
  eq(draft(place(rows, "c", "below")).hidden, ["gone"], "show");
  eq(place(rows, "c", "below").map((r) => r.key), ["a", "b", "c", "gone"], "show in place");
  eq(shift(rows, "b", -1).map((r) => r.key), ["b", "a", "c", "gone"], "left");
  eq(shift(rows, "a", -1), rows, "first stays");
  eq(shift(rows, "a", 1, ["a"]), rows, "only among the row's tabs");
  eq(order(views, moved).map((v) => `${v.key}@${v.place}`), ["b@pane.right", "c@below", "a@pane.left", "t@tab"], "order");
  const rects = [
    { region: "right" as Region, x: 900, y: 44, w: 300, h: 34 },
    { region: "below" as Region, x: 220, y: 600, w: 680, h: 34 },
  ];
  eq(dropAt(rects, 950, 60), "right", "drop right");
  eq(dropAt(rects, 950, 100), null, "drop nowhere");
}
