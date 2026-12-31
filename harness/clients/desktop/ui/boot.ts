// The window's start (the board's `#boot`): what the boot screen (`boot.tsx`) draws, from the steps as the code that
// does them reports them. The host's: finding, starting and connecting to the node (`src/boot.rs`, the `boot` event
// and `orrery.boot`); then the shell's own: the sessions read, the running ones attached again, the views listed.
// Nothing here moves on a timer but the give-up of a terminal that never attaches (`GIVE_UP_MS`).
import { computed, signal } from "nsh";
import { call, on, post } from "app/orrery.js";
import { sessionsFailed } from "./bits.js";
import { loaded } from "./sessions.js";
import { updateExtensions, type ExtStep } from "./ext-update.js";
import { minShowMs } from "./boot-lines.js";

export type BootStep = "service" | "starting" | "connecting" | "replacing" | "sessions" | "restoring" | "views" | "extensions";
export type BootState =
  | { phase: "loading"; step: BootStep; since: number; done?: number; total?: number; name?: string }
  | { phase: "failed"; what: string; fix: string }
  /** The service running here is an older Orrery's (frame 04b): `sessions` run in it (`null`: unknown). */
  | { phase: "old"; sessions: number | null }
  /** The `orrery` the app runs is missing or from before this app (frame 04e): Orrery is installed again. */
  | { phase: "outdated" }
  | { phase: "ready" };

/** The host's part, as `src/boot.rs` reports it; `seq` orders an answer and an event that cross. */
type Host =
  | { phase: "loading"; step: "service" | "starting" | "connecting" | "replacing"; seq: number }
  | { phase: "failed"; what: string; fix: string; seq: number }
  | { phase: "old"; sessions: number | null; seq: number }
  | { phase: "outdated"; seq: number }
  /** `older`: this computer's node is an older build and holds running sessions (decision 0180: `heal.ts` replaces it). */
  | { phase: "ready"; older?: boolean; seq: number };

/** `undefined`: not answered yet; `null`: a host with no boot (an older one, a test's fake): the shell at once. */
const host = signal<Host | null | undefined>(undefined);
/** The host's steps heard at this start: a `starting` or `replacing` one makes it a cold start (`bootMinMs`). */
const steps = new Set<string>();
const take = (h: Host | null) => {
  const was = host();
  if (h && was && h.seq < was.seq) return;
  if (h?.phase === "loading") steps.add(h.step);
  host.set(h ?? null);
};
/** How long the boot screen stays at least: the Monogram's 3.2 s on a cold start, nothing on a warm one. */
export const bootMinMs = () => minShowMs(steps);
call<Host | null>("boot").then(take, () => host.set(null));
on("boot", take);

/** A host with no boot (an older one, a test's fake): no boot screen at all, the shell at once. */
export const noBoot = computed(() => host() === null);
/** The node is reached: the shell's own part may run (`main.tsx` mounts the app then). Once the window was ready it
 *  stays: a replace of the node under it (`heal.ts`) must not unmount the app nor bring the boot screen back. */
let reached = false;
export const nodeReady = computed(() => {
  // Not `boot()`: it is declared below and reads this (the bundle failed with "boot is not initialized").
  if (host() === null || host()?.phase === "ready") reached = true;
  return reached;
});
/** The local node is an older build holding running sessions (decision 0180 §4). */
export const nodeOlder = computed(() => {
  const h = host();
  return h?.phase === "ready" && !!h.older;
});
/** The host's boot state as it last said it: `heal.ts` follows a replace through it. */
export const hostBoot = () => host();

// ── The shell's part ───────────────────────────────────────────────────────────────────────────────────────────
/** The running sessions' terminals, from `terminal.list` (`main.tsx` reports them); `null`: not listed yet. */
const restoring = signal<string[] | null>(null);
/** The terminals that sent their first output (the snapshot an attach sends) or exited. */
const attached = signal<Record<string, true>>({});
const seen = (f: any) => {
  const id = String(f?.terminal ?? "");
  if (id && !attached()[id]) attached.update((a) => ({ ...a, [id]: true }));
};
on("terminal.output", seen);
on("terminal.exit", seen);
/** The running terminals as `terminal.list` answered (an empty list when it failed: the shell says why). */
export function restoreFrom(terminals: string[]) {
  restoring.set(terminals);
}

/** The views as the host lists them: `null` until its window has listed them once. */
const listed = signal<{ state?: string }[] | null>(null);
const gotViews = (v: unknown) => Array.isArray(v) && listed.set(v);
on("views", gotViews);

/** A terminal that never attaches (its attach failed: the shell says so in its pane) holds the start this long, no more. */
export const GIVE_UP_MS = 20000;
const gaveUp = signal(false);
let giveUpTimer: any = null;

let viewsAsked = false;
/** The extensions step (`ext-update.ts`): where it is, and whether it is over. */
const extStep = signal<ExtStep>({});
const extOver = signal(false);
let extAsked = false;
let lastStep = "";
let lastSince = Date.now();
let wasReady = false;

export const boot = computed<BootState>(() => {
  if (wasReady) return { phase: "ready" };
  const h = host();
  const at = (step: BootStep, more: { done?: number; total?: number; name?: string } = {}): BootState => {
    if (step !== lastStep) {
      lastStep = step;
      lastSince = Date.now();
    }
    return { phase: "loading", step, since: lastSince, ...more };
  };
  if (h === undefined) return at("service");
  if (h === null) return ready();
  if (h.phase === "failed") {
    lastStep = "";
    return { phase: "failed", what: h.what, fix: h.fix };
  }
  if (h.phase === "old") {
    lastStep = "";
    return { phase: "old", sessions: h.sessions ?? null };
  }
  if (h.phase === "outdated") {
    lastStep = "";
    return { phase: "outdated" };
  }
  if (h.phase === "loading") return at(h.step);
  // The node is there: the shell's own steps, in order.
  if (!viewsAsked) {
    viewsAsked = true;
    call("views").then(gotViews, () => listed.set([]));
  }
  if (!loaded() && sessionsFailed() === null) return at("sessions");
  const ids = restoring();
  if (ids === null) return at("restoring");
  const done = ids.filter((id) => attached()[id]).length;
  if (done < ids.length && !gaveUp()) {
    if (!giveUpTimer) giveUpTimer = setTimeout(() => gaveUp.set(true), GIVE_UP_MS);
    return at("restoring", { done, total: ids.length });
  }
  const v = listed();
  if (v === null || v.some((x) => x?.state === "building")) return at("views");
  if (!extAsked) {
    extAsked = true;
    updateExtensions((s) => extStep.set(s)).then(() => extOver.set(true), () => extOver.set(true));
  }
  if (!extOver()) return at("extensions", extStep());
  return ready();
});
function ready(): BootState {
  wasReady = true;
  clearTimeout(giveUpTimer);
  return { phase: "ready" };
}

/** Runs the host's start again (Retry, after a failure): the app is not restarted. */
export function retry(): void {
  const was = host();
  host.set({ phase: "loading", step: "service", seq: was ? was.seq : 0 });
  call("bootRetry").catch(() => undefined);
}
/** Stops the older service and starts the app's own (Restart, frame 04b), then the start goes on. */
export function restart(): void {
  const was = host();
  steps.add("replacing");
  host.set({ phase: "loading", step: "replacing", seq: was ? was.seq : 0 });
  call("bootRestart").catch(() => undefined);
}
/** The boot screen is over the shell (it fades out once `boot()` is ready): the views' windows stay hidden under it. */
export const covered = signal(true);

/** Quits the app at once: nothing asks here. */
export function quit(): void {
  post("quit");
}
/** Why the log did not open (`openLog`'s refusal), for the screen to say; `null` when it did. */
export const logProblem = signal<string | null>(null);
/** Opens the log file with the system's app for it (`orrery.openLog`). */
export function openLog(): void {
  call("openLog").then(
    () => logProblem.set(null),
    (e) => logProblem.set(e instanceof Error ? e.message : String(e)),
  );
}
