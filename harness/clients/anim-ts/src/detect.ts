/** What the terminal can show: asked once at startup, never assumed. */

import type { Protocol } from "./mode.js";

export type { Protocol } from "./mode.js";

/** Image id used in the Kitty support query. */
const QUERY_ID = 31;
/** Cell size in pixels when the terminal does not say. */
export const DEFAULT_CELL: [number, number] = [8, 16];
/** How long to wait for the terminal. DA1 is answered by every terminal worth drawing in, so the wait ends at its reply; this is the ceiling. */
export const PROBE_TIMEOUT_MS = 200;

/** What the queries came back with. */
export interface Replies {
  kitty: boolean;
  /** Attributes of the DA1 reply; absent if it never came. */
  da1?: number[];
  /** Whether DA1 lists Sixel (attribute 4). */
  sixel: boolean;
  /** Cell [width, height] in pixels, from `CSI 16 t`. */
  cellPx?: [number, number];
  /** Text area [width, height] in pixels, from `CSI 14 t`. */
  windowPx?: [number, number];
  /** XTVERSION text, e.g. `iTerm2 3.5.0`. */
  xtversion?: string;
}

/** Parse everything recognisable in `buf`; unknown bytes are skipped. */
export function parseReplies(buf: string): Replies {
  const r: Replies = { kitty: false, sixel: false };
  for (const m of buf.matchAll(/\x1b_G([^\x1b\x07]*)(?:\x1b\\|\x07)/g)) {
    if (new RegExp(`i=${QUERY_ID}(?!\\d)`).test(m[1]!)) r.kitty = true;
  }
  const x = /\x1bP>\|([^\x1b\x07]*)(?:\x1b\\|\x07)/.exec(buf);
  if (x) r.xtversion = x[1]!.trim();
  const da = /\x1b\[\?([\d;]*)c/.exec(buf);
  if (da) {
    r.da1 = da[1]!.split(";").filter(Boolean).map(Number);
    r.sixel = r.da1.includes(4);
  }
  for (const m of buf.matchAll(/\x1b\[(6|4);(\d+);(\d+)t/g)) {
    const h = Number(m[2]);
    const w = Number(m[3]);
    if (w <= 0 || h <= 0) continue;
    if (m[1] === "6") r.cellPx = [w, h];
    else r.windowPx = [w, h];
  }
  return r;
}

/** The terminal's answer, settled. */
export interface Caps {
  protocol: Protocol | null;
  /** Cell [width, height] in pixels. */
  cellPx: [number, number];
}

type Env = (name: string) => string | undefined;

function override(v: string | undefined): Protocol | null | undefined {
  switch (v?.trim().toLowerCase()) {
    case "kitty":
      return "kitty";
    case "iterm2":
    case "iterm":
      return "iterm2";
    case "sixel":
      return "sixel";
    case "none":
    case "off":
    case "0":
      return null;
    default:
      return undefined;
  }
}

/**
 * Settle `replies` and the environment into [`Caps`]. `grid` is the terminal
 * size in cells, used to turn a window pixel size into a cell size.
 * `ORRERY_GRAPHICS` (`kitty`, `iterm2`, `sixel`, `none`) wins over everything;
 * the order otherwise is Kitty, iTerm2, Sixel.
 */
export function resolve(env: Env, replies: Replies, grid: [number, number]): Caps {
  let cellPx = replies.cellPx;
  if (!cellPx && replies.windowPx && grid[0] > 0 && grid[1] > 0) {
    const c: [number, number] = [Math.floor(replies.windowPx[0] / grid[0]), Math.floor(replies.windowPx[1] / grid[1])];
    if (c[0] > 0 && c[1] > 0) cellPx = c;
  }
  cellPx ??= DEFAULT_CELL;
  const forced = override(env("ORRERY_GRAPHICS"));
  if (forced !== undefined) return { protocol: forced, cellPx };
  const iterm = (env("TERM_PROGRAM") ?? "").includes("iTerm") || (replies.xtversion ?? "").includes("iTerm2");
  const protocol: Protocol | null = replies.kitty ? "kitty" : iterm ? "iterm2" : replies.sixel ? "sixel" : null;
  return { protocol, cellPx };
}

/** The bytes that ask: Kitty support, cell size, text-area size, XTVERSION, and DA1 last (terminals answer in order, so DA1 means "that was all"). */
export function queries(): string {
  return `\x1b_Gi=${QUERY_ID},s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[16t\x1b[14t\x1b[>q\x1b[c`;
}

/** The raw stdin the probe listens on. */
export interface ProbeInput {
  on(event: "data", cb: (chunk: Buffer | string) => void): unknown;
  removeListener(event: "data", cb: (chunk: Buffer | string) => void): unknown;
  setRawMode?: (raw: boolean) => unknown;
  isRaw?: boolean;
  resume?: () => unknown;
  pause?: () => unknown;
}

export interface ProbeOpts {
  input: ProbeInput;
  write: (s: string) => unknown;
  env?: Env;
  grid?: [number, number];
  timeoutMs?: number;
}

/**
 * Ask the terminal and settle the answer. Puts stdin in raw mode while it
 * listens, restores it, and never waits past `timeoutMs` (200 ms): a silent
 * terminal has no protocol. With `ORRERY_GRAPHICS=none` nothing is written.
 */
export async function probe(opts: ProbeOpts): Promise<Caps> {
  const env: Env = opts.env ?? ((k) => process.env[k]);
  const grid = opts.grid ?? [process.stdout.columns ?? 0, process.stdout.rows ?? 0];
  if (override(env("ORRERY_GRAPHICS")) === null) return { protocol: null, cellPx: DEFAULT_CELL };
  const { input } = opts;
  const wasRaw = input.isRaw === true;
  input.setRawMode?.(true);
  input.resume?.();
  let got = "";
  await new Promise<void>((done) => {
    const onData = (c: Buffer | string): void => {
      got += typeof c === "string" ? c : c.toString("latin1");
      if (parseReplies(got).da1) finish();
    };
    const timer = setTimeout(finish, opts.timeoutMs ?? PROBE_TIMEOUT_MS);
    function finish(): void {
      clearTimeout(timer);
      input.removeListener("data", onData);
      done();
    }
    input.on("data", onData);
    opts.write(queries());
  });
  input.setRawMode?.(wasRaw);
  input.pause?.();
  return resolve(env, parseReplies(got), grid);
}
