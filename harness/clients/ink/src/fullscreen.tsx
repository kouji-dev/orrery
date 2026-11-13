/**
 * The `fullscreen` layout (decision 0002), drawn from the design's elements
 * (decision 0007): the same regions, order and keys as the ratatui client.
 *
 * `<Fullscreen>` is glue. `Screen` (screen.ts) arranges `@getorrery/cells` rows
 * and decides what each key does; this component feeds it Ink's keys, sends
 * what it returns to the session, and paints its rows with `<Row>`
 * (paint.tsx). Nothing here decides what goes in a cell.
 */

import { Box, useApp, useInput, useStdin, useStdout } from "ink";
import { useEffect, useLayoutEffect, useRef, useState, type ReactElement } from "react";

import { DETACHED_TURN, type StoreState, type SurfaceStore } from "@getorrery/client";
import type { session } from "@getorrery/cells";
import { Row, type ThemeKind, followPalette, frameKey, paint } from "./paint.js";
import { type Key, type Out, Screen } from "./screen.js";
import { ImageLayer } from "@getorrery/anim";
import { findBoxes, getGraphics, isReduced, setGraphics } from "./mark.js";
import { PictureLayer, findPictures, pictureProtocol } from "./picture.js";
import { onDrawn } from "./registry.js";
import { homeEnd, isDelete, useLastRead } from "./caret.js";

/** Each store's screen: made by `prewarm` or by the first `<Fullscreen>` over it. */
const SCREENS = new WeakMap<SurfaceStore, Screen>();

function screenOf(store: SurfaceStore, theme: ThemeKind): Screen {
  let s = SCREENS.get(store);
  if (!s) SCREENS.set(store, (s = new Screen(store, theme)));
  return s;
}

/**
 * Draw the screen once outside React, before the render a store change asks
 * for: your own components (decision 0093) render synchronously here, so the
 * frame that follows has them (inside a render, their Ink render would land
 * only after it). Call it after `store.apply`, before the redraw.
 */
export function prewarm(store: SurfaceStore, width: number, height: number, theme: ThemeKind): void {
  if (declaresFullscreen(store.state())) screenOf(store, theme).draw(width, height);
}

/**
 * Whether anything runs that Esc would stop (decision 0005): any turn not yet
 * settled — not only the one the store calls live, which a refused run
 * settling beside a running one clears.
 */
export function anyRunning(state: StoreState): boolean {
  return state.turns.some((t) => !t.settled && t.id !== DETACHED_TURN);
}

/**
 * How often the idle clock looks for a changed frame: a spinner's 140 ms while
 * something moves, the blink's half second otherwise. Reduced motion has nothing
 * to animate: once a second, for an elapsed count.
 */
export function tickMs(moving: boolean, reduced: boolean = isReduced()): number {
  if (reduced) return 1000;
  return moving ? 140 : 530;
}

/** Whether the document declares a layout this client draws. */
export function declaresFullscreen(state: StoreState): boolean {
  const doc = state.ui;
  if (!doc) return false;
  return doc.nodes[doc.root]?.type === "layout";
}

/** Everything the layout needs to reach the session. */
export interface FullscreenProps {
  store: SurfaceStore;
  width: number;
  height: number;
  /** The palette. */
  theme: ThemeKind;
  onSubmit: (text: string) => void;
  onCommand: (name: string, args?: string) => void;
  onCancel: () => void;
  onIntent: (surface: string, value: unknown) => void;
  onAnswer: (prompt: string, answer: string) => void;
  onAct: (node: string, action: string, value: unknown) => void;
  /** Leave the app. */
  onExit: () => void;
  /** Called on the way out with what to print to the normal screen. */
  onLeave?: (summary: string) => void;
  /** The theme extension's `current`, as `<App>`'s watch heard it. */
  extTheme?: string | null;
  /** Whether `theme` was named by the person (`ORRERY_THEME`, decision 0017). */
  themeNamed?: boolean;
  /** A container session's setup, as `<App>` folded it (decision 0046 §3). */
  setup?: session.SetupView;
  /** This client's connection (decision 0058): another's question is drawn read-only. */
  conn?: number;
}

/** Ink's key, as the screen reads it. */
export function keyOf(input: string, key: import("ink").Key, read = ""): Key {
  const base = { ctrl: key.ctrl, shift: key.shift };
  if (key.delete && isDelete(read)) return { code: "delete", ...base };
  if (key.upArrow) return { code: "up", ...base };
  if (key.downArrow) return { code: "down", ...base };
  if (key.leftArrow) return { code: "left", ...base };
  if (key.rightArrow) return { code: "right", ...base };
  if (key.pageUp) return { code: "pgup", ...base };
  if (key.pageDown) return { code: "pgdn", ...base };
  // Alt+Enter is a new line, like Shift+Enter (decision 0083 §1).
  if (key.return) return { code: "enter", ctrl: key.ctrl, shift: key.shift || key.meta };
  if (key.escape) return { code: "esc", ...base };
  if (key.tab) return { code: "tab", ...base };
  // Ink reads `\x7f` (what Backspace sends on most terminals) as delete.
  if (key.backspace || key.delete) return { code: "backspace", ...base, alt: key.meta };
  if (input) return { code: "char", ch: input, ...base, alt: key.meta };
  return { code: "none", ...base };
}

/** A mouse report (SGR, 1-based cells), as what the screen does with it. */
export type Mouse = { t: "press"; col: number; row: number } | { t: "drag"; col: number; row: number } | { t: "release" } | { t: "wheel"; rows: number };

/** Every SGR mouse report in a read (`\x1b[<b;x;yM`), 0-based. Motion without a button never arrives: 1002 reports it only while one is held. */
export function parseMouse(data: string): Mouse[] {
  const out: Mouse[] = [];
  for (const m of data.matchAll(/\u001B\[<(\d+);(\d+);(\d+)([Mm])/g)) {
    const b = Number(m[1]);
    const col = Number(m[2]) - 1;
    const row = Number(m[3]) - 1;
    if (m[4] === "m") out.push({ t: "release" });
    else if (b === 64) out.push({ t: "wheel", rows: 3 });
    else if (b === 65) out.push({ t: "wheel", rows: -3 });
    else if ((b & 3) === 0 && (b & 32) !== 0) out.push({ t: "drag", col, row });
    else if ((b & 3) === 0) out.push({ t: "press", col, row });
  }
  return out;
}

export { homeEnd } from "./caret.js";

/** F6, from a raw escape sequence (Ink reads it as no key): it moves focus into a pane (decision 0087, W0.2). */
export function isF6(data: string): boolean {
  return /^\u001B\[17(?:;\d+)?~$/.test(data);
}

/** A read carrying several keys, as the keys: text runs, and each control character as its chord. */
export function splitKeys(input: string): Key[] {
  const out: Key[] = [];
  let run = "";
  const flush = (): void => {
    if (run !== "") out.push({ code: "char", ch: run });
    run = "";
  };
  for (const ch of input) {
    const c = ch.charCodeAt(0);
    if (c >= 0x20 || ch === "\r" || ch === "\n") {
      run += ch;
      continue;
    }
    flush();
    if (c === 0x1b) out.push({ code: "esc" });
    else if (c === 0x09) out.push({ code: "tab" });
    else if (c === 0x08) out.push({ code: "backspace" });
    else out.push({ code: "char", ch: String.fromCharCode(c + 96), ctrl: true });
  }
  flush();
  return out;
}

/** OSC 52: put text on the terminal's clipboard. */
function osc52(text: string): string {
  return `\x1b]52;c;${Buffer.from(text, "utf8").toString("base64")}\x07`;
}

/** The screen. */
export function Fullscreen({
  store,
  width,
  height,
  theme,
  onSubmit,
  onCommand,
  onCancel,
  onIntent,
  onAnswer,
  onAct,
  onExit,
  onLeave,
  extTheme,
  themeNamed = false,
  setup,
  conn = 0,
}: FullscreenProps): ReactElement {
  const ref = useRef<Screen | null>(null);
  if (ref.current === null) {
    ref.current = screenOf(store, theme);
    ref.current.themeNamed = themeNamed;
  }
  const screen = ref.current;
  screen.setExtTheme(extTheme ?? null);
  if (setup) screen.setup = setup;
  screen.conn = conn;
  const [, bump] = useState(0);
  // A component drawn while Ink rendered lands after it: redraw then.
  useEffect(() => onDrawn(() => bump((n) => n + 1)), []);
  const { write } = useStdout();
  useApp();

  const send = (outs: Out[]): void => {
    for (const o of outs) {
      switch (o.t) {
        case "submit":
          onSubmit(o.text);
          break;
        case "command":
          onCommand(o.name, o.args);
          break;
        case "cancel":
          onCancel();
          break;
        case "consent":
          onAnswer(o.prompt, o.answer);
          break;
        case "intent":
          onIntent(o.surface, o.value);
          break;
        case "ui":
          onAct(o.node, o.action, o.value);
          break;
        case "copy":
          write(osc52(o.text));
          break;
        case "exit":
          onLeave?.(paint(screen.exitSummary(width), screen.kind));
          onExit();
          break;
      }
    }
  };

  // What the frames changed: echo lines, the next queued line.
  const pending = screen.sync();
  useEffect(() => {
    if (pending.length > 0) send(pending);
  });

  const lastRead = useLastRead();
  useInput((input, key) => {
    // A mouse report is read raw, below; it is never typing.
    if (/\[<\d+;\d+;\d+[Mm]/.test(input)) return;
    // Home and End are read from the raw input below: Ink names them
    // but does not say which (a bare one arrives as nothing, a ctrl one as
    // the word).
    if (key.ctrl && (input === "home" || input === "end")) return;
    // Esc and a ctrl chord in one read (`\x1b\x0b`) reach Ink as one bare
    // control character: they are two keys.
    const c = input.length === 1 ? input.charCodeAt(0) : -1;
    if (!key.ctrl && c > 0 && c < 0x20 && !key.return && !key.tab && !key.backspace && !key.escape) {
      send(screen.key({ code: "esc" }));
      send(screen.key({ code: "char", ch: String.fromCharCode(c + 96), ctrl: true }));
      bump((n) => n + 1);
      return;
    }
    // Several keys in one read (`^C^C`, typed text and a chord): one at a
    // time, a control character as its chord. `\r` and `\n` stay in the
    // text: the composer reads them as the Enter.
    if (!key.ctrl && input.length > 1 && /[\u0000-\u0009\u000b\u000c\u000e-\u001f]/.test(input)) {
      for (const k of splitKeys(input)) send(screen.key(k));
      bump((n) => n + 1);
      return;
    }
    send(screen.key(keyOf(input, key, lastRead.current)));
    bump((n) => n + 1);
  });
  const { internal_eventEmitter: events } = useStdin();
  useEffect(() => {
    const onData = (data: string): void => {
      const mice = parseMouse(String(data));
      if (mice.length > 0) {
        for (const e of mice) {
          if (e.t === "press") send(screen.clickAt(e.col, e.row));
          else if (e.t === "drag") screen.drag(e.col, e.row);
          else if (e.t === "release") screen.release();
          else screen.scrollBy(e.rows);
        }
        bump((n) => n + 1);
        return;
      }
      const k = homeEnd(String(data)) ?? (isF6(String(data)) ? ({ code: "f6" } as Key) : null);
      if (!k) return;
      send(screen.key(k));
      bump((n) => n + 1);
    };
    events?.on("input", onData);
    return () => {
      events?.removeListener("input", onData);
    };
  });

  // A spinner, a clock, a toast or an armed ctrl+c moves by itself; the
  // mark and anything blinking alternate at half a second. The caret is
  // steady (decision 0018), so an idle frame is the same frame.
  // A tick redraws only when what it would draw differs from what is on
  // screen: an unchanged fullscreen frame, written again, flashes.
  const moving = screen.moving();
  const shown = useRef("");
  const size = useRef({ width, height });
  size.current = { width, height };
  useEffect(() => {
    const timer = setInterval(
      () => {
        const { width: w, height: h } = size.current;
        if (frameKey(screen.draw(w, h), w, screen.kind, Date.now(), store.state().anims) !== shown.current) bump((n) => n + 1);
      },
      tickMs(moving),
    );
    return () => clearInterval(timer);
  }, [moving, screen]);

  // Paper is the terminal's own background too (decision 0017): straight to
  // a real terminal, never down a pipe or into a test's frames.
  const { stdout } = useStdout();
  // The mouse (1002 + 1006): a click opens a block's header or grabs the
  // scrollbar, a held button drags it, the wheel scrolls. Motion is reported
  // only while a button is held, never a hover. Shift+drag still selects text
  // in most terminals.
  useEffect(() => {
    if (!stdout.isTTY) return;
    stdout.write("[?1002h[?1006h");
    return () => {
      stdout.write("[?1002l[?1006l");
    };
  }, [stdout]);
  useEffect(() => {
    if (stdout.isTTY) followPalette(screen.kind, (s) => stdout.write(s));
  }, [screen.kind, stdout]);

  const rows = screen.draw(width, height);
  // The mark as an image (decision 0043): Ink reserves its boxes as blank
  // cells; the layer writes the picture over them after each of Ink's paints
  // and on its own clock while one is on screen.
  const anims = store.state().anims;
  const layer = useRef<ImageLayer | null>(null);
  // A layout effect: its cleanup runs as Ink unmounts, before the screen is given back.
  useLayoutEffect(() => {
    const g = getGraphics();
    if (!g.protocol || !stdout.isTTY) return;
    const l = new ImageLayer({
      write: (s) => stdout.write(s),
      protocol: g.protocol,
      cellPx: g.cell,
      screen: () => ({ cols: stdout.columns ?? width, rows: stdout.rows ?? height }),
      // A rasteriser that fails once will fail again: draw the pixel mark instead.
      onError: (e) => {
        // Never into the screen: only where a developer asked to see it.
        if (process.env.ORRERY_DEBUG) process.stderr.write(`orrery: the mark's image failed (${String(e)}); drawing the pixel mark\n`);
        setGraphics({ ...g, protocol: null });
        bump((n) => n + 1);
      },
    });
    layer.current = l;
    l.boxes = findBoxes(rows, width, anims, screen.kind);
    const off = l.install(stdout as never);
    return () => {
      off();
      layer.current = null;
    };
  }, [stdout]);
  if (layer.current) layer.current.boxes = getGraphics().protocol ? findBoxes(rows, width, anims, screen.kind) : [];
  // A catalog `image`'s picture (picture.ts): written over its box after each
  // paint, through the stream's own write so the mark's layer is not woken.
  const pics = useRef<PictureLayer | null>(null);
  useLayoutEffect(() => {
    const protocol = pictureProtocol();
    if (!protocol || !stdout.isTTY) return;
    const raw = Object.getPrototypeOf(stdout).write as (s: string) => boolean;
    const l = new PictureLayer({ write: (s) => void raw.call(stdout, s), protocol });
    pics.current = l;
    l.boxes = findPictures(rows, width);
    const off = l.install(stdout as never);
    return () => {
      off();
      pics.current = null;
    };
  }, [stdout]);
  if (pics.current) pics.current.boxes = findPictures(rows, width);
  const now = Date.now();
  shown.current = frameKey(rows, width, screen.kind, now, anims);
  return (
    <Box flexDirection="column" width={width} height={height}>
      {rows.map((l, i) => (
        <Row key={i} line={l} w={width} kind={screen.kind} now={now} anims={anims} />
      ))}
    </Box>
  );
}
