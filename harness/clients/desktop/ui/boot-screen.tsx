// The window's first frames (board `design/desktop/desktop.dc.html#app-boot`): the old ADE's loading page over the whole
// window: its 34 pt hairline grid and soft light, the Monogram (118 pt) on its halo, "Orrery", one status line and the
// 140 × 2 brand bar sweeping. Slow: what it waits for, and Open the log file. Failed: what happened, what to do,
// Retry (Enter), Open the log file, Quit. `main.tsx` mounts it and fades to the shell once `boot()` is ready.
// The caption buttons are the shell's (`WinButtons`): passed in as `caption`, never drawn here.
import * as nsh from "nsh";
import { Canvas, cleanup, computed, effect, keymap, signal, Text, untracked, View } from "nsh";
import { Button, colour, ds, palette, radius } from "@getorrery/app/ui";
import { boot, logProblem, openLog, quit, restart, retry } from "./boot.js";
import { lineFor, oldWords, OUTDATED } from "./boot-lines.js";
import { MARK_FRAME_MS, MARK_GRID, MARK_KEYS, MARK_PLAY, MARK_REST, markCells, markFrame } from "./boot-mark.js";
import { TOP, motion } from "./shell.js";

// nsh 0.6.1 serves `nsh/animated` and `nsh/accessibility` from `nsh` itself; its stand-in types name neither.
const A = nsh as any;
const bezier = (a: number, b: number, c: number, d: number) => A.Easing?.bezier?.(a, b, c, d);

const MARK = 118;
const HALO = Math.round(MARK * 0.62);
const BAR = 140;
const SWEEP = BAR * 0.4;

/** `.bt-win`'s background: the light (46 % × 38 % at 50 % 43 %, ink at 5 % to nothing at 72 %), then the grid over it. */
function Backdrop() {
  return (
    <Canvas
      style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
      draw={(cx: any, size: { width: number; height: number }) => {
        const { width: w, height: h } = size;
        cx.save();
        cx.translate(w * 0.5, h * 0.43);
        cx.scale(w * 0.46, h * 0.38);
        const g = cx.createRadialGradient(0, 0, 0, 0, 0, 1);
        g.addColorStop(0, `${palette.ink}0d`); // --ink at 5 %, so paper gets its own glow
        g.addColorStop(0.72, `${palette.ink}00`);
        cx.fillStyle = g;
        cx.fillRect(-0.5 / 0.46, -0.43 / 0.38, 1 / 0.46, 1 / 0.38);
        cx.restore();
        cx.fillStyle = `${palette.ink}05`; // --bg-grid: the ink at 2 % (white on graphite)
        for (let x = 0; x < w; x += 34) cx.fillRect(x, 0, 1, h);
        for (let y = 0; y < h; y += 34) cx.fillRect(0, y, w, 1);
      }}
    />
  );
}

const BAND: Record<string, string> = { b1: "#ff5d9e", b2: "#a855f7", b3: "#6d6af8" }; // OrrLogo's BRAND tones
const hex2 = (a: number) => Math.round(a * 255).toString(16).padStart(2, "0");

/**
 * The pixel Monogram (`<ds-logo type="pixel" grid="40">`), 118 pt: its loading state once, a frame each 100 ms for
 * 3.2 s as the old ADE played it, then at rest. Reduced motion: at rest from the first frame. No colour: the band in
 * `--ink-3`. The timer stops once it rests, or when the screen goes.
 */
function Mark() {
  const play = untracked(motion);
  const frame = signal(play ? 0 : -1);
  let timer: any = null;
  if (play) {
    const t0 = Date.now();
    const step = () => {
      const ms = Date.now() - t0;
      const i = markFrame(ms);
      frame.set(i);
      timer = i < 0 ? null : setTimeout(step, MARK_FRAME_MS - (ms % MARK_FRAME_MS));
    };
    timer = setTimeout(step, MARK_FRAME_MS);
  }
  cleanup(() => clearTimeout(timer));
  const cells = computed(() => markCells(frame() < 0 ? MARK_REST : MARK_PLAY[frame()]));
  return (
    <Canvas
      accessibilityLabel="Orrery"
      style={{ position: "absolute", left: 0, top: 0, width: MARK, height: MARK }}
      draw={(cx: any, size: { width: number; height: number }) => {
        const k = Math.min(size.width, size.height) / MARK_GRID;
        const at = (n: number) => Math.round(n * k);
        const tint = colour();
        cells().forEach((row, y) => {
          for (let x = 0; x < row.length; ) {
            const c = row[x];
            let end = x + 1;
            while (end < row.length && row[end] === c) end++;
            if (c >= 0) {
              const [name, alpha] = MARK_KEYS[c];
              cx.fillStyle = (name === "white" ? "#ffffff" : tint ? BAND[name] : palette.d) + (alpha < 1 ? hex2(alpha) : "");
              cx.fillRect(at(x), at(y), at(end) - at(x), at(y + 1) - at(y));
            }
            x = end;
          }
        });
      }}
    />
  );
}

/** `.bt-bar>i`: 40 % of the bar, the brand gradient, from just off its left to past its right in 1.6 s, again and again. */
function Sweep() {
  const x = A.createAnimatedValue?.(-SWEEP);
  x?.keyframes([-SWEEP, SWEEP * 2.5], { duration: 1600, easing: bezier(0.4, 0, 0.2, 1), iterations: "infinite" });
  cleanup(() => void x?.stop());
  return (
    <View
      style={{
        position: "absolute",
        left: 0,
        top: 0,
        bottom: 0,
        width: SWEEP,
        borderRadius: radius.pill,
        backgroundImage: "linear-gradient(90deg, #ff5d9e, #a855f7, #22d3ee)",
        transform: [{ translateX: x ?? 0 }],
      }}
    />
  );
}

/** The bar: sweeping, or (no colour, reduced motion) a full still line in `--ink-3`. */
function Bar() {
  return (
    <View style={{ width: BAR, height: 2, marginTop: 13, borderRadius: radius.pill, overflow: "hidden", backgroundColor: ds.hair }}>
      {motion() && colour() ? <Sweep /> : <View style={{ flexGrow: 1, backgroundColor: colour() ? ds.ind : palette.d }} />}
    </View>
  );
}

const msg = { marginTop: 10, maxWidth: 392, fontFamily: ds.ui, fontSize: 13, lineHeight: 20, textAlign: "center" as const };

function LogProblem() {
  return logProblem() ? <Text style={{ ...msg, color: palette.er }}>{`The log file did not open: ${logProblem()}`}</Text> : null;
}

/** Where Orrery is downloaded from (frame 04e). */
const DOWNLOAD = "https://getorrery.dev";
const download = () => void ((nsh as any).openUrl as ((u: string) => Promise<unknown>) | undefined)?.(DOWNLOAD)?.catch?.(() => undefined);

/** Frame 04: what happened, what to do, then Retry (Enter), Open the log file, Quit. Frame 04b: Restart in Retry's
 *  place; frame 04e: Download. */
function Failed(p: { what: string; fix: string; act?: "restart" | "download" }) {
  const go = p.act === "restart" ? restart : p.act === "download" ? download : retry;
  cleanup(keymap.bind({ enter: () => go() }, { when: "notEditing" }));
  return (
    <View style={{ alignItems: "center" }}>
      <Text accessibilityLabel={p.what} style={{ ...msg, marginTop: 16, color: palette.ink, fontWeight: "500" }}>{p.what}</Text>
      <Text accessibilityLabel={p.fix} style={{ ...msg, marginTop: 2, color: palette.d2 }}>{p.fix}</Text>
      <View style={{ flexDirection: "row", gap: 8, marginTop: 16 }}>
        <Button text={p.act === "restart" ? "Restart" : p.act === "download" ? "Download" : "Retry"} icon={p.act === "download" ? "download" : "refresh"} kind="primary" size="sm" onPress={go} />
        <Button text="Open the log file" size="sm" onPress={openLog} />
        <Button text="Quit" kind="ghost" size="sm" onPress={quit} />
      </View>
      <LogProblem />
    </View>
  );
}

/** The boot screen, the whole window. `caption`: the shell's window buttons, laid at the top right over the screen. */
export function Boot(p: { caption?: any } = {}) {
  // The status line's clock: a tick a second while a step loads, none once it failed or is ready.
  const now = signal(Date.now());
  let timer: any = null;
  const stop = () => (clearTimeout(timer), (timer = null));
  effect(() => {
    const loading = boot().phase === "loading";
    untracked(stop);
    if (!loading) return;
    const tick = () => (now.set(Date.now()), (timer = setTimeout(tick, 1000)));
    untracked(tick);
  });
  cleanup(stop);
  const line = computed(() => lineFor(boot(), now()));

  // Said once per step (not per second): the plain line, or the failure with its fix.
  let said = "";
  effect(() => {
    const b = boot();
    const old = b.phase === "old" ? oldWords(b.sessions) : null;
    const words = b.phase === "failed" ? `${b.what} ${b.fix}` : b.phase === "outdated" ? `${OUTDATED.what} ${OUTDATED.fix}` : old ? `${old.what} ${old.fix}` : lineFor(b, b.phase === "loading" ? b.since : 0).text;
    if (words && words !== said) A.announce?.((said = words));
  });

  // The page comes in from rest over 520 ms, eased out; reduced motion: at once.
  const fade = A.createAnimatedValue?.(untracked(motion) ? 0 : 1);
  fade?.timing(1, { duration: 520, easing: bezier(0, 0, 0.58, 1) });
  cleanup(() => void fade?.stop());

  const failed = () => {
    const b = boot();
    if (b.phase === "failed") return { what: b.what, fix: b.fix, act: undefined };
    if (b.phase === "old") return { ...oldWords(b.sessions), act: "restart" as const };
    return b.phase === "outdated" ? { ...OUTDATED, act: "download" as const } : null;
  };
  return (
    <View style={{ flexGrow: 1, alignSelf: "stretch", backgroundColor: ds.bg, overflow: "hidden", ...(colour() ? {} : { filter: "grayscale(1)" }) }}>
      <Backdrop />
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, alignItems: "center", justifyContent: "center", opacity: fade ?? 1 }}>
        <View style={{ alignItems: "center", maxWidth: 440, paddingHorizontal: 24 }}>
          <View style={{ width: MARK, height: MARK }}>
            {colour() ? (
              <View style={{ position: "absolute", left: (MARK - HALO) / 2, top: (MARK - HALO) / 2, width: HALO, height: HALO, borderRadius: HALO / 2, backgroundColor: `${ds.ind}38`, filter: "blur(26px)" }} />
            ) : null}
            <Mark />
          </View>
          <Text style={{ marginTop: 18, fontFamily: ds.brand, fontSize: 28, lineHeight: 31, fontWeight: "600", letterSpacing: 0.28, color: palette.ink }}>Orrery</Text>
          {failed() ? (
            <Failed what={failed()!.what} fix={failed()!.fix} act={failed()!.act} />
          ) : (
            <View style={{ alignItems: "center" }}>
              <Text accessibilityLabel={line().text} style={{ ...msg, minHeight: 20, color: palette.d }}>{line().text}</Text>
              <Bar />
              {line().slow ? (
                <View style={{ alignItems: "center", marginTop: 12 }}>
                  <Button text="Open the log file" kind="ghost" size="sm" onPress={openLog} />
                  <LogProblem />
                </View>
              ) : null}
            </View>
          )}
        </View>
      </View>
      {/* No system frame: the strip under the caption buttons still moves the window while it starts. */}
      <View desktop={{ windowDrag: true }} style={{ position: "absolute", left: 0, top: 0, right: 0, height: TOP }} />
      {p.caption ? <View style={{ position: "absolute", top: 0, right: 0, flexDirection: "row" }}>{p.caption}</View> : null}
    </View>
  );
}
