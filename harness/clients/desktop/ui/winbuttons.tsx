// The window's own buttons (boards: design/ade/ade.dc.html `.o-btn--caption`, 36 by 43 points, the close red under
// the pointer): minimize, maximize or restore, close, at the top bar's right end. Windows: the window has no system
// frame (nsh's `frame: "none"`, its shadow, rounded corners, resize border and taskbar-aware maximize kept), the bar
// drags it (`windowDrag` in topbar.tsx) and each button is the system's (`windowControl`): Windows hit-tests it as its
// own button (snap layouts over maximize) and nsh carries out its press. macOS keeps its traffic lights: the title bar
// is hidden and the bar leaves their room at its left (`barInset`).
import * as nsh from "nsh";
import { cleanup, signal, View } from "nsh";
import { Application, currentWindow } from "nsh/desktop";
import { Icon, ds, palette } from "@getorrery/app/ui";
import { on, params, post } from "app/orrery.js";
import { covered, quit } from "./boot.js";
import { TOP } from "./shell.js";

declare module "nsh/desktop" {
  export type WindowRef = {
    state(): { mode: "normal" | "maximized" | "fullScreen"; minimized: boolean } | null;
    titleBar(): { height: number; left: number; right: number };
    set(attributes: Record<string, unknown>): void;
    minimize(): void;
    setMode(mode: "normal" | "maximized" | "fullScreen"): void;
    on(event: "closePress", listener: (e: { reason: string }) => void): () => void;
  };
  export function currentWindow(): WindowRef | null;
  export const Application: { on(event: "quitRequest", listener: () => void): () => void };
}

/** The smallest the window can be made, in points: the top bar and its caption buttons still fit. */
export const MIN_WINDOW = { width: 640, height: 400 };

const os = String((nsh as any).platform?.os ?? "");
const mac = os === "macos";

/** The main window: in the window only (never in a terminal), on the two systems the title bar is the app's. */
function mainWindow() {
  if (!params.window || (os !== "windows" && !mac)) return null;
  try {
    return currentWindow();
  } catch {
    return null;
  }
}

/** The room macOS's traffic lights take at the bar's left, in points; 0 elsewhere. */
export const barInset = () => (mac ? (mainWindow()?.titleBar().left ?? 0) : 0);

function Caption(p: { icon: string; label: string; control: "minimize" | "maximize" | "close"; danger?: boolean; act: () => void }) {
  const over = signal(false);
  return (
    <View
      accessibilityLabel={p.label}
      desktop={{ windowControl: p.control }}
      // Where nsh does not hit-test the window (headless): the same act. In the window, nsh carries the press out.
      onPress={p.act}
      onMouseEnter={() => over.set(true)}
      onMouseLeave={() => over.set(false)}
      style={{ width: 36, height: TOP - 1, alignItems: "center", justifyContent: "center", flexShrink: 0, backgroundColor: over() ? (p.danger ? palette.er : palette.chip) : "transparent" }}
    >
      <Icon name={p.icon} size={13} color={over() ? (p.danger ? ds.onSolid : palette.ink) : palette.d} />
    </View>
  );
}

/** The mounted buttons' closes, the newest last: the window's close goes to that one only. The boot screen's and the
 *  top bar's are both mounted while the boot screen fades: one close, asked once. */
const closers: ((command: string) => void)[] = [];
// A quit asked outside the window's buttons: the same close; under the boot screen a question would not be seen, and
// nothing can be unsaved yet. Past `until` the host asked in the system's box: that was the answer.
// Here and not in the component, whose listeners go with it.
on("quit.ask", (e) => {
  if (e?.until < Date.now()) return;
  post("quitHeard");
  const close = closers.at(-1);
  if (covered() || !close) quit();
  else close("quit");
});
// The Mac's menu and Dock: by the host, which brings the window in front.
if (params.window) Application.on("quitRequest", () => post("askQuit"));

/** `run("quit")`: the app's close, which asks first while sessions keep running. */
export function WinButtons(p: { run: (command: string) => void }) {
  const run = (c: string) => p.run(c);
  closers.push(run);
  cleanup(() => closers.splice(closers.indexOf(run), 1));
  const w = mainWindow();
  if (!w) return null;
  // Every close the person asks for (these buttons, Alt+F4, the taskbar's) is the app's; the system's (log off) quits.
  // `minSize`: below it the layout was larger than the window and the close button was cut off.
  w.set({ ...(mac ? { titleBar: { style: "hidden", height: TOP } } : { frame: "none" }), closeOnPress: false, minSize: MIN_WINDOW });
  // Each mount listens: nsh drops a listener with the component that added it, so the boot screen's alone went
  // with the boot screen and the window's close did nothing after it. Only the newest acts: one close, asked once.
  w.on("closePress", (e) => {
    if (closers[closers.length - 1] !== run) return;
    if (e.reason === "system") post("quit");
    else run("quit");
  });
  if (mac) return null;
  const max = () => w.state()?.mode === "maximized";
  return (
    <View style={{ flexDirection: "row", height: TOP - 1, flexShrink: 0 }}>
      <Caption icon="minus" label="Minimize" control="minimize" act={() => w.minimize()} />
      {max() ? (
        <Caption icon="restore" label="Restore" control="maximize" act={() => w.setMode("normal")} />
      ) : (
        <Caption icon="square" label="Maximize" control="maximize" act={() => w.setMode("maximized")} />
      )}
      <Caption icon="close" label="Close" control="close" danger act={() => closers[closers.length - 1]?.("quit")} />
    </View>
  );
}
