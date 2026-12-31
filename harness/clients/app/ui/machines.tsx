// Machines (decision 0146 §5, design: machines, machine-add, machine-lost):
// every computer the app runs agents on, reached over the person's own SSH.
// A machine is a label on a tab; its agents sit in the same tab bar.
import { cleanup, keymap, signal } from "nsh";
import { ask, call, explain } from "./orrery.js";
import { sameTerminal } from "./machine.js";
import { active, alive, clip, desktopCommands, machineLabel, machines, say, screen, tabs, where, type MachineInfo, type Tab } from "./state.js";
import { addTab, drop } from "./panels.js";

export function clock(ms?: number | null): string {
  if (!ms) return "";
  const d = new Date(ms);
  const two = (n: number) => String(n).padStart(2, "0");
  return `since ${two(d.getHours())}:${two(d.getMinutes())}`;
}

/**
 * Every terminal a machine's node holds comes back as a tab; one already here attaches again, and one the node no longer
 * has (it was started again) leaves the window. Nothing is asked to close: on an older node its id may be another's.
 */
function restore(name: string) {
  // Those there now: one opened while the list is on its way may not be in it.
  const before = agentsOn(name).map((t) => t.id);
  ask<{ terminals?: any[] }>(name, { t: "terminal.list" }).then(
    (answer) => {
      const rows = answer?.terminals;
      if (!Array.isArray(rows)) return;
      const stopped: string[] = [];
      for (const t of agentsOn(name).filter((x) => before.includes(x.id))) {
        if (rows.some((r) => sameTerminal(t, r))) {
          t.gen.update((n) => n + 1);
          continue;
        }
        if (alive(t.status()) && !rows.some((r) => r.name === t.name)) stopped.push(t.name);
        drop(t);
      }
      // A moment later: a row can have the id of a tab dropped just now, and that tab's terminal has to go first.
      setTimeout(() => {
        for (const r of rows)
          if (!agentsOn(name).some((t) => t.terminal === r.terminal)) addTab({ terminal: r.terminal, name: r.name, command: r.command, cwd: r.cwd, state: r.state, ask: r.ask, machine: name, started: r.started });
      });
      if (stopped.length) desktopCommands.away?.(name, stopped);
    },
    (e) => say(`✗ ${name}: ${explain(e)}`),
  );
}

/** The host's list, whoever asked for it: a machine it says is connected, and was not, has its agents back. */
function heard(list: MachineInfo[] | null) {
  if (!Array.isArray(list) || !list.length) return;
  const was = machines();
  machines.set(list);
  // An unused SSH row shares its name with the relayed one, and is never connected.
  for (const m of list) if (!m.local && m.state === "connected" && !was.some((x) => x.name === m.name && x.state === "connected")) restore(m.name);
}

/** The list from the host, then its changes as they happen. */
export function trackMachines(on: (event: string, cb: (payload: any) => void) => void) {
  call<MachineInfo[]>("machines").then(heard, () => {});
  on("machine.state", (m: MachineInfo) => {
    if (!m?.name) return;
    const was = machines().find((x) => x.name === m.name)?.state;
    // Events are never about an unused SSH row, which shares its name with the relayed one.
    const same = (x: MachineInfo) => x.name === m.name && !x.unused;
    machines.update((l) => (l.some(same) ? l.map((x) => (same(x) ? { ...x, ...m } : x)) : [...l, m]));
    if (m.state === "connected" && was !== "connected") restore(m.name);
  });
}

export function reconnect(name: string) {
  call("machineConnect", { name }).catch((e) => say(`✗ ${explain(e)}`));
}

/** `ssh me@devbox.example`, `relay relay.example.dev`, `local` in `width` cells: the detail is what is cut. */
export function route(m: MachineInfo, width: number): string {
  const how = m.local ? "local" : (m.how ?? "ssh");
  const detail = m.local ? "" : (m.detail ?? m.ssh ?? "");
  return detail && width > how.length + 2 ? `${how} ${clip(detail, width - how.length - 1)}` : how;
}

export function agentsOn(name: string): Tab[] {
  return tabs().filter((t) => t.kind === "agent" && t.machine === name);
}

/** Open: the machine's first tab, or New agent there. */
export function open(m: MachineInfo) {
  if (m.unused) return;
  const first = tabs().findIndex((t) => t.kind === "agent" && t.machine === m.name);
  if (first >= 0) {
    active.set(first);
    return screen.set(null);
  }
  if (m.state !== "connected") return say(`✗ ${machineLabel(m.name)} is not connected: Reconnect it first.`);
  where.set(m.name);
  screen.set("new-agent");
}

/** Reads the list again now, then every 30 s while the screen is open (decision 0161): call in a component. */
export function pollMachines() {
  let timer: number | undefined;
  const poll = () => {
    call<MachineInfo[]>("machines").then(heard, () => {});
    timer = setTimeout(poll, 30_000);
  };
  poll();
  cleanup(() => clearTimeout(timer));
}

/** Takes `m` out of config-ade.toml; rejects with the line to show (a relay's machine leaves from its own side). */
export function removeMachine(m: MachineInfo): Promise<void> {
  if (m.how === "relay") return Promise.reject(`${m.name} is the relay's: run \`orrery node leave\` on ${m.name} to take it off the list.`);
  return call("machineRemove", m.unused ? { name: m.name, unused: true } : { name: m.name }).then(
    () => {
      machines.update((l) => l.filter((x) => x.name !== m.name || !!x.unused !== !!m.unused));
      say(`✓ ${m.name} removed from config-ade.toml.`);
    },
    (e) => Promise.reject(explain(e)),
  );
}

export type Step =
  | { s: "form" }
  | { s: "checking" }
  | { s: "missing"; os: string; install: string }
  | { s: "installing"; os: string }
  | { s: "failed"; error: string; fix: string; joined?: boolean };

/**
 * Add a machine: a name and the address ssh takes. Orrery checks the other
 * side, shows ssh's own error and the check to make, and installs itself
 * there only after the person says yes (decision 0146 Limits).
 */
/** Add a machine's flow, drawn by each client: check over SSH, offer the install, then add. Call in a component. */
export function machineForm() {
  const name = signal("");
  const address = signal("");
  const step = signal<Step>({ s: "form" });
  const back = () => screen.set("machines");
  const add = () =>
    call("machineAdd", { name: name().trim(), ssh: address().trim() }).then(
      () => {
        say(`✓ ${name().trim()} added: connecting over SSH…`);
        back();
      },
      (e) => step.set({ s: "failed", error: explain(e), fix: "" }),
    );
  const connect = () => {
    if (step().s === "checking" || step().s === "installing") return;
    step.set({ s: "checking" });
    call<any>("machineCheck", { name: name().trim(), ssh: address().trim() }).then(
      (c) => {
        if (c?.state === "ready") return add();
        if (c?.state === "missing") return step.set({ s: "missing", os: c.os, install: c.install });
        step.set({ s: "failed", error: String(c?.error ?? "it failed"), fix: String(c?.fix ?? ""), joined: c?.state === "joined" });
      },
      (e) => step.set({ s: "failed", error: explain(e), fix: "" }),
    );
  };
  const install = () => {
    const now = step();
    if (now.s !== "missing") return;
    step.set({ s: "installing", os: now.os });
    call("machineInstall", { ssh: address().trim(), os: now.os }).then(connect, (e) =>
      step.set({ s: "failed", error: explain(e), fix: "" }),
    );
  };
  const stop = keymap.bind({ enter: () => (step().s === "missing" ? install() : connect()) }, { when: "notEditing" });
  // Esc leaves from inside a field too.
  const stopEsc = keymap.bind({ escape: back }, { when: "always" });
  cleanup(() => {
    stop();
    stopEsc();
  });
  return { name, address, step, back, connect, install };
}
