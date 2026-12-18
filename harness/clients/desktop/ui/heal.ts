// The app heals its node (decision 0180, plan 62 T5): a local node of an older build that holds running sessions is
// replaced, and its sessions start again, continued when their launcher can. The host says the node is older (`boot`'s
// `older`), keeps the note (`orrery.heal`) and replaces the node (`orrery.bootReplace`); this file decides when, and
// says what happened. The pure rules and the words are `heal-lines.ts`'s.
import { computed, effect, signal, untracked } from "nsh";
import { call, explain, on } from "app/orrery.js";
import { LOCAL, active, desktopCommands, notice, say, tabs } from "app/state.js";
import type { Launcher } from "app/panels.js";
import { launchers } from "./bits.js";
import { load, loaded, sessions, type Session } from "./sessions.js";
import { canContinue, keepFound, startSession, stateOf } from "./lifecycle.js";
import { continueArgs } from "./spawn.js";
import { boot, hostBoot, noBoot, nodeOlder } from "./boot.js";
import { updateState } from "./update.js";
import { askLine, failedLine, footer, merge, plan, waitLine, type Note, type Seen } from "./heal-lines.js";

/** A restart or a finish runs: nothing else starts one. */
const busy = signal(false);
/** The node is being replaced by this window: its loss is expected and not said. */
let replacing = false;
/** This window wrote the note on disk (another window's note makes it wait, decision 0180 Risks: two windows). */
let wrote = false;
let saidWait = false;
let saidAsk = false;
let checkedSeq = -1;

/** Whether the heal speaks at this start (an older node, or a note to finish): `sayRestored` then stays quiet. */
let settle: (healed: boolean) => void = () => {};
export const healChecked = new Promise<boolean>((done) => (settle = done));

// shortcut: `[updates] service` comes with the updater's state, which the shell reads once; until it is there (3 s at
// most) nothing restarts, so an `"ask"` is not run over. A host that never says it means "restart".
const graceOver = signal(false);
const service = () => {
  const s = (updateState() as { service?: string }).service;
  return s ?? (graceOver() ? "restart" : null);
};

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const read = () => call<Note | null>("heal", { op: "read" }).then((n) => (n && Array.isArray(n.sessions) ? n : null), () => null);
/** This computer's sessions as the heal sees them (never another machine's; the dock's terminals are no session). */
const seen = (): Seen[] => sessions().filter((s) => (s.machine ?? LOCAL) === LOCAL).map((s) => ({ name: s.name, state: stateOf(s.name), cont: false }));

/** The next boot frame that ends a replace: ready on a node of this build, or failed. */
const settled = () =>
  new Promise<any>((done) => {
    const off = on("boot", (h) => {
      if ((h?.phase === "ready" && !h.older) || h?.phase === "failed") {
        off();
        done(h);
      }
    });
  });

/** Starts `s` again: on its last conversation when `cont` and its launcher can, else fresh. Answers whether it continued. */
async function relaunch(s: Session, cont: boolean): Promise<boolean> {
  if (cont) {
    // Its arguments only: `startSession` probes its launcher, once.
    const found = await call<Launcher[]>("launchers", { probe: false }).catch(() => launchers());
    launchers.set(keepFound(found));
    const l = (found ?? []).find((x) => x.id === s.run) as (Launcher & { continue?: string[]; resume?: string[] }) | undefined;
    const args = l ? continueArgs(l.continue, l.resume, s.session) : [];
    if (args.length) return startSession(s, { picked: args }).then(() => true);
  }
  return startSession(s).then(() => false);
}

/** Each noted session that is not running starts again; the note is deleted; the footer says how it went. */
async function finish(note: Note) {
  if (!loaded()) await load().catch(() => undefined);
  let continued = 0;
  let started = 0;
  const failed: { name: string; why: string }[] = [];
  for (const n of note.sessions) {
    const s = sessions().find((x) => x.name === n.name);
    // Removed since, or already running (another window started it): nothing to do.
    if (!s || stateOf(n.name) !== "stopped") continue;
    await relaunch(s, n.cont).then(
      (c) => void (c ? continued++ : started++),
      (e) => void failed.push({ name: n.name, why: explain(e) }),
    );
  }
  await call("heal", { op: "clear" }).catch(() => undefined);
  wrote = false;
  say(footer({ continued, started, failed }));
}

/** This node's terminals leave the window without asking the node to close them: the node is going away. */
function dropLocalTabs() {
  const shown = tabs()[active()];
  tabs.update((l) => l.filter((t) => t.kind === "view" || t.machine !== LOCAL));
  active.set(Math.max(0, shown ? tabs().indexOf(shown) : 0));
}

/** Notes the running sessions, replaces the node, starts them again. `now`: Restart now (no wait for agents). */
async function restart(now = false) {
  if (busy()) return;
  busy.set(true);
  replacing = true;
  try {
    // A replace that failed (the new service did not start): the old one is gone, so this reaches the node again
    // (the boot's own Retry), then starts what the note holds.
    if (hostBoot()?.phase === "failed") {
      const kept = await read();
      const end = settled();
      await call("bootRetry");
      const h = await end;
      if (h?.phase === "failed") return say(failedLine(String(h.what ?? ""), String(h.fix ?? "")));
      if (kept) await finish(kept);
      return;
    }
    let old = await read();
    // Another window wrote it and replaces the node: wait for it (2 s steps, 60 s at most) rather than restart twice.
    if (old && !wrote && nodeOlder() && !now) {
      for (let i = 0; i < 30 && old && nodeOlder(); i++) {
        await sleep(2000);
        old = await read();
      }
      if (!nodeOlder()) return;
    }
    const mine = plan(seen().map((s) => ({ ...s, cont: s.state !== "stopped" && canContinue(s.name) }))).note;
    const note = merge(old, mine);
    if (!nodeOlder() && !old) return say("The service is up to date: nothing to restart.");
    await call("heal", { op: "write", note });
    wrote = true;
    dropLocalTabs();
    const end = settled();
    const asked = call("bootReplace").then(
      () => null,
      (e) => ({ phase: "failed", what: explain(e), fix: "" }),
    );
    const h = await Promise.race([end, asked.then((f) => f ?? end)]);
    if (h?.phase === "failed") return say(failedLine(String(h.what ?? ""), String(h.fix ?? "")));
    await finish(note);
  } catch (e) {
    say(`✗ The service was not restarted: ${explain(e)}`);
  } finally {
    replacing = false;
    saidWait = false;
    busy.set(false);
  }
}

/** While this computer's service is older and no restart runs: how many agents the restart waits for (the top bar's
 *  chip, with Restart now); `null` once it is replaced, or while a restart runs. */
export const olderWaits = computed(() => (!noBoot() && nodeOlder() && !busy() ? plan(seen()).wait.length : null));

/** Restart now (Commands › Restart service, the top bar's chip): the wait for agents is skipped. */
export function restartNow(): void {
  void restart(true);
}

/** A ready node of this build: a note on disk means a restart was cut short; it is finished first. */
async function checkNote(seq: number) {
  if (seq === checkedSeq) return;
  checkedSeq = seq;
  const note = await read();
  if (!note || !note.sessions.length) {
    settle(false);
    if (note) void call("heal", { op: "clear" }).catch(() => undefined);
    return;
  }
  settle(true);
  busy.set(true);
  try {
    await finish(note);
  } finally {
    busy.set(false);
  }
}

let watching = false;
/** Starts the heal, once, after the app's wiring (its `node.lost` line is taken back while this window replaces). */
export function watchHeal() {
  if (watching) return;
  watching = true;
  setTimeout(() => graceOver.set(true), 3000);
  // shortcut: the app's own `node.lost` line is said, then cleared here; it still reaches the log. Upgrade when the
  // host sends no `node.lost` during a `bootReplace`.
  on("node.lost", () => replacing && notice.set(null));
  // The palette's `restart-service` (wiring hands it to the desktop's hook, as `pause`).
  desktopCommands.restartService = restartNow;
  effect(() => {
    if (noBoot()) return settle(false);
    if (boot().phase !== "ready" || busy()) return;
    const h = hostBoot();
    if (h?.phase !== "ready") return;
    if (!h.older) return untracked(() => void checkNote(h.seq));
    settle(true);
    if (!loaded()) return;
    const mode = service();
    if (mode === null) return;
    if (mode === "ask") {
      if (!saidAsk) (saidAsk = true), untracked(() => say(askLine));
      return;
    }
    const { wait } = plan(seen());
    if (wait.length) {
      if (!saidWait) (saidWait = true), untracked(() => say(waitLine(wait.length)));
      return;
    }
    untracked(() => void restart());
  });
}
