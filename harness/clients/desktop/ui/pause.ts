// Pause and Run all (board: the top bar's pause button; the old ADE's pause-all): every running agent's terminal
// closed after one question, then opened again from what this window kept (this run only).
import { signal } from "nsh";
import { call, explain } from "app/orrery.js";
import { LOCAL, alive, desktopCommands, machines, say, tabs, type Tab } from "app/state.js";
import { closeTab, openAgent, type Launcher } from "app/panels.js";
import { openSaved } from "app/wiring.js";
import { launchers, question, saved, sameFolder } from "./bits.js";
import { terminalSize } from "./shell.js";

/** A paused agent: what reopens it. `saved`: the saved agent it was, resumed through the rail's route. */
interface Kept {
  name: string;
  command: string;
  cwd: string;
  machine: string;
  saved: string | null;
}
/** What Pause stopped and Run all has not opened again. */
export const paused = signal<Kept[]>([]);

const connected = (machine: string) => machine === LOCAL || machines().some((m) => m.name === machine && m.state === "connected");
const agents = (n: number) => `${n} agent${n === 1 ? "" : "s"}`;

/** What Pause stops: agents whose process runs (never a view, Orrery's own agent or the dock's plain terminals). */
export function pausable(): { going: Tab[]; skipped: number } {
  const live = tabs().filter((t) => t.kind === "agent" && alive(t.status()));
  const going = live.filter((t) => connected(t.machine));
  return { going, skipped: live.length - going.length };
}

/** Pause: one question, then each running agent's terminal is closed through the tab's own close. */
export function pause() {
  const { going, skipped } = pausable();
  const away = skipped ? ` ${agents(skipped)} on a machine that is not connected ${skipped === 1 ? "is" : "are"} left as ${skipped === 1 ? "it is" : "they are"}.` : "";
  if (!going.length) return say(skipped ? `✗ Nothing paused:${away} Connect the machine (Machines), then pause again.` : "Nothing to pause: no agent is running.");
  question.set({
    title: `Stop ${agents(going.length)}?`,
    text: `Their work so far stays in their folders; a saved one can be resumed.${away}`,
    yes: "Pause all",
    act: () => {
      const kept = going.map((t): Kept => ({
        name: t.name,
        command: t.command,
        cwd: t.cwd,
        machine: t.machine,
        // The same folder and the same CLI: a pi tab in a saved Claude agent's folder must not reopen as that Claude.
        saved: t.machine === LOCAL ? (saved().find((a) => sameFolder(a.folder, t.cwd) && launchers().find((l) => l.id === a.launcher)?.command === t.command)?.name ?? null) : null,
      }));
      paused.update((l) => [...l, ...kept]);
      // Found again each time: a tab closed before shifts the others.
      going.forEach((t) => tabs().indexOf(t) >= 0 && closeTab(tabs().indexOf(t), false));
      say(`✓ Paused ${agents(going.length)}: Run all opens them again.${away}`);
    },
  });
}

// The `pause` and `run-all` commands (palette, a view's `run`) come here through the shell's hook.
desktopCommands.pause = (what) => (what === "pause" ? pause() : void runAll());

/** Run all: each paused agent opens again, a saved one with its session, any other with its launcher's command. */
export async function runAll() {
  const list = paused();
  if (!list.length) return say("Nothing to run: no agent was paused in this window.");
  paused.set([]);
  const found = await call<Launcher[]>("launchers").catch(() => [] as Launcher[]);
  const left: Kept[] = [];
  const failed: string[] = [];
  for (const k of list) {
    if (!connected(k.machine)) {
      left.push(k);
      failed.push(`${k.name}: ${k.machine} is not connected; connect it (Machines), then Run all again`);
      continue;
    }
    if (k.saved) {
      const r = await openSaved(k.saved, false, terminalSize());
      if (!r.ok) {
        left.push(k);
        failed.push(`${k.name}: ${r.refused ? `${r.refused.why}: ${r.refused.fix}` : r.error}`);
      }
      continue;
    }
    // A tab does not hold its arguments: the launcher of the same command gives its own.
    const launcher = found.find((l) => l.command === k.command) ?? null;
    if (!launcher) {
      failed.push(`${k.name}: its arguments are not known and no launcher runs ${k.command}; open it again from New agent`);
      continue;
    }
    await openAgent({ launcher, command: launcher.command, args: launcher.args, folder: k.cwd, machine: k.machine, name: k.name, size: terminalSize() }).catch((e) => {
      left.push(k);
      failed.push(`${k.name}: ${explain(e)}`);
    });
  }
  paused.update((l) => [...left, ...l]);
  const opened = list.length - failed.length;
  say(failed.length ? `✗ ${opened ? `Opened ${agents(opened)}; ` : ""}not opened: ${failed.join(" · ")}` : `✓ Opened ${agents(opened)} again.`);
}
