/**
 * The `fullscreen` layout (decision 0002), drawn from the design's elements
 * (decision 0007): the same regions, order and keys as the ratatui client.
 *
 * `<Fullscreen>` is glue. `Screen` (screen.ts) arranges `@orrery/cells` rows
 * and decides what each key does; this component feeds it Ink's keys, sends
 * what it returns to the session, and paints its rows with `<Row>`
 * (paint.tsx). Nothing here decides what goes in a cell.
 */

import { Box, useApp, useInput, useStdin, useStdout } from "ink";
import { useEffect, useRef, useState, type ReactElement } from "react";

import { DETACHED_TURN, type StoreState, type SurfaceStore } from "@orrery/client";
import { Row, type ThemeKind, followPalette, frameKey, paint } from "./paint.js";
import { type Key, type Out, Screen } from "./screen.js";

/**
 * Whether anything runs that Esc would stop (decision 0005): any turn not yet
 * settled — not only the one the store calls live, which a refused run
 * settling beside a running one clears.
 */
export function anyRunning(state: StoreState): boolean {
  return state.turns.some((t) => !t.settled && t.id !== DETACHED_TURN);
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
}

/** Ink's key, as the screen reads it. */
export function keyOf(input: string, key: import("ink").Key): Key {
  const base = { ctrl: key.ctrl, shift: key.shift };
  if (key.upArrow) return { code: "up", ...base };
  if (key.downArrow) return { code: "down", ...base };
  if (key.leftArrow) return { code: "left", ...base };
  if (key.rightArrow) return { code: "right", ...base };
  if (key.pageUp) return { code: "pgup", ...base };
  if (key.pageDown) return { code: "pgdn", ...base };
  if (key.return) return { code: "enter", ...base };
  if (key.escape) return { code: "esc", ...base };
  if (key.tab) return { code: "tab", ...base };
  // Ink reads `\x7f` (what Backspace sends on most terminals) as delete.
  if (key.backspace || key.delete) return { code: "backspace", ...base };
  if (input) return { code: "char", ch: input, ...base };
  return { code: "none", ...base };
}

/** Home or End, with ctrl, from a raw escape sequence; `null` for anything else. */
export function homeEnd(data: string): Key | null {
  const m = /^\u001B(?:\[(?:1;(\d))?([HF])|\[([1478])~|O([HF]))$/.exec(data);
  if (!m) return null;
  const letter = m[2] ?? m[4] ?? (m[3] === "1" || m[3] === "7" ? "H" : "F");
  const mods = m[1] !== undefined ? Number(m[1]) - 1 : 0;
  return { code: letter === "H" ? "home" : "end", ctrl: (mods & 4) !== 0, shift: (mods & 1) !== 0 };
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
}: FullscreenProps): ReactElement {
  const ref = useRef<Screen | null>(null);
  if (ref.current === null) {
    ref.current = new Screen(store, theme);
    ref.current.themeNamed = themeNamed;
  }
  const screen = ref.current;
  screen.setExtTheme(extTheme ?? null);
  const [, bump] = useState(0);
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

  useInput((input, key) => {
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
    send(screen.key(keyOf(input, key)));
    bump((n) => n + 1);
  });
  const { internal_eventEmitter: events } = useStdin();
  useEffect(() => {
    const onData = (data: string): void => {
      const k = homeEnd(String(data));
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
        if (frameKey(screen.draw(w, h), w, screen.kind, Date.now()) !== shown.current) bump((n) => n + 1);
      },
      moving ? 140 : 530,
    );
    return () => clearInterval(timer);
  }, [moving, screen]);

  // Paper is the terminal's own background too (decision 0017): straight to
  // a real terminal, never down a pipe or into a test's frames.
  const { stdout } = useStdout();
  useEffect(() => {
    if (stdout.isTTY) followPalette(screen.kind, (s) => stdout.write(s));
  }, [screen.kind, stdout]);

  const rows = screen.draw(width, height);
  const now = Date.now();
  shown.current = frameKey(rows, width, screen.kind, now);
  return (
    <Box flexDirection="column" width={width} height={height}>
      {rows.map((l, i) => (
        <Row key={i} line={l} w={width} kind={screen.kind} now={now} />
      ))}
    </Box>
  );
}
