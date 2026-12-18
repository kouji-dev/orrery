// Stop all agents and Run all (Commands' `pause` and `run-all`; the old ADE's pause-all): every running agent session
// stopped after one question (its session stays, stopped), then started again, on its last conversation when it can.
import { signal } from "nsh";
import { LOCAL, desktopCommands, machines, say } from "app/state.js";
import { explain } from "app/orrery.js";
import { quitGuard } from "app/wiring.js";
import { askBeforeQuit } from "./tabs.js";
import { load, loaded, sessions } from "./sessions.js";
import { canContinue, confirm, continueLast, start, stateOf, stop } from "./lifecycle.js";

/** The sessions Pause stopped and Run all has not started again (this run only). */
export const paused = signal<string[]>([]);

const connected = (machine: string) => machine === LOCAL || machines().some((m) => m.name === machine && m.state === "connected");
const agents = (n: number) => `${n} agent${n === 1 ? "" : "s"}`;

/** What Pause stops: sessions that run an agent and are not stopped (never a shell session or the dock's terminals). */
export function pausable(): { going: string[]; skipped: number } {
  const live = sessions().filter((s) => s.run && stateOf(s.name) !== "stopped");
  const going = live.filter((s) => connected(s.machine ?? LOCAL)).map((s) => s.name);
  return { going, skipped: live.length - going.length };
}

/** Pause: one question, then each running agent session is stopped. */
export function pause(): void {
  if (!loaded()) return void load().then(pause, (e) => say(`✗ ${explain(e)}`));
  const { going, skipped } = pausable();
  const away = skipped ? ` ${agents(skipped)} on a machine that is not connected ${skipped === 1 ? "is" : "are"} left as ${skipped === 1 ? "it is" : "they are"}.` : "";
  if (!going.length) return say(skipped ? `✗ Nothing paused:${away} Connect the machine (Machines), then pause again.` : "Nothing to pause: no agent is running.");
  confirm({
    title: `Stop ${agents(going.length)}?`,
    text: `Their work so far stays in their folders; Run all paused agents (Commands) starts them again.${away}`,
    yes: "Stop all",
    act: () => {
      paused.update((l) => [...l, ...going.filter((n) => !l.includes(n))]);
      going.forEach((n) => void stop(n, true));
      say(`✓ Stopped ${agents(going.length)}: Run all paused agents (Commands) starts them again.${away}`);
    },
  });
}

// The `pause` and `run-all` commands (palette, a view's `run`) come here through the shell's hook.
desktopCommands.pause = (what) => (what === "pause" ? pause() : runAll());
// The leader's `q` asks about unsaved items first, as Commands' Quit and the window's close do (`main.tsx`).
quitGuard.ask = (go) => askBeforeQuit(go);

/** Run all: each paused session starts again, on its last conversation when its launcher can continue. */
export function runAll() {
  const list = paused();
  if (!list.length) return say("Nothing to run: no agent was paused in this window.");
  paused.set([]);
  // A session removed since the pause is gone: nothing to start.
  const left = list.filter((n) => sessions().some((s) => s.name === n));
  left.forEach((n) => void (canContinue(n) ? continueLast(n) : start(n)));
  say(left.length ? `✓ Starting ${agents(left.length)} again.` : "Nothing to run: the paused sessions were removed.");
}
