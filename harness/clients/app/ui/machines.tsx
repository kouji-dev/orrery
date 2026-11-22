// Machines (decision 0146 §5, design: machines, machine-add, machine-lost):
// every computer the app runs agents on, reached over the person's own SSH.
// A machine is a label on a tab; its agents sit in the same tab bar.
import { cleanup, keymap, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { ask, call, explain } from "./orrery.js";
import { CH, CW, LOCAL, active, clip, cols, label, machines, mono, say, screen, shape, statusWord, tabs, where, type MachineInfo, type Tab } from "./state.js";
import { Panel, addTab } from "./panels.js";

const muted = mono ? undefined : "#8b949e";
const red = mono ? undefined : "#f85149";
const amber = mono ? undefined : "#f59e0b";
const green = mono ? undefined : "#22c55e";

/** `● connected`, `○ offline`: the shape reads without colour. */
export function badge(m: MachineInfo): { text: string; color?: string } {
  switch (m.state) {
    case "connected":
      return { text: "● connected", color: green };
    case "connecting":
      return { text: "◌ connecting", color: amber };
    case "lost":
      return { text: "◌ reconnecting", color: amber };
    default:
      return { text: "○ offline", color: muted };
  }
}

function clock(ms?: number | null): string {
  if (!ms) return "";
  const d = new Date(ms);
  const two = (n: number) => String(n).padStart(2, "0");
  return `since ${two(d.getHours())}:${two(d.getMinutes())}`;
}

/** Every terminal a machine's node holds comes back as a tab; one already here attaches again. */
function restore(name: string) {
  ask<{ terminals?: any[] }>(name, { t: "terminal.list" }).then(
    (answer) => {
      for (const t of answer?.terminals ?? []) {
        const known = tabs().find((x) => x.machine === name && x.terminal === t.terminal);
        if (known) known.gen.update((n) => n + 1);
        else addTab({ terminal: t.terminal, name: t.name, command: t.command, cwd: t.cwd, state: t.state, machine: name });
      }
    },
    (e) => say(`✗ ${name}: ${explain(e)}`),
  );
}

/** The list from the host, then its changes as they happen. */
export function trackMachines(on: (event: string, cb: (payload: any) => void) => void) {
  call<MachineInfo[]>("machines").then(
    (list) => {
      if (!Array.isArray(list) || !list.length) return;
      machines.set(list);
      // Connected before the shell asked: their agents come back now.
      for (const m of list) if (!m.local && m.state === "connected") restore(m.name);
    },
    () => {},
  );
  on("machine.state", (m: MachineInfo) => {
    if (!m?.name) return;
    const was = machines().find((x) => x.name === m.name)?.state;
    machines.update((l) => (l.some((x) => x.name === m.name) ? l.map((x) => (x.name === m.name ? { ...x, ...m } : x)) : [...l, m]));
    if (m.state === "connected" && was !== "connected") restore(m.name);
  });
}

export function reconnect(name: string) {
  call("machineConnect", { name }).catch((e) => say(`✗ ${explain(e)}`));
}

function agentsOn(name: string): Tab[] {
  return tabs().filter((t) => t.kind === "agent" && t.machine === name);
}

/** Open: the machine's first tab, or New agent there. */
function open(m: MachineInfo) {
  const first = tabs().findIndex((t) => t.kind === "agent" && t.machine === m.name);
  if (first >= 0) {
    active.set(first);
    return screen.set(null);
  }
  if (m.state !== "connected") return say(`✗ ${m.name} is not connected: Reconnect it first.`);
  where.set(m.name);
  screen.set("new-agent");
}

export function Machines() {
  const pick = signal(0);
  const failed = signal<string | null>(null);
  const chosen = () => machines()[pick()];
  const remove = (m: MachineInfo) => {
    if (m.local) return;
    failed.set(null);
    call("machineRemove", { name: m.name }).then(
      () => {
        machines.update((l) => l.filter((x) => x.name !== m.name));
        pick.set(0);
        say(`✓ ${m.name} removed from config-ade.toml.`);
      },
      (e) => failed.set(explain(e)),
    );
  };
  const stop = keymap.bind(
    {
      up: () => pick.update((i) => Math.max(0, i - 1)),
      down: () => pick.update((i) => Math.min(machines().length - 1, i + 1)),
      enter: () => chosen() && open(chosen()!),
      a: () => screen.set("machine-add"),
      r: () => chosen() && !chosen()!.local && reconnect(chosen()!.name),
      x: () => chosen() && remove(chosen()!),
      escape: () => screen.set(null),
    },
    // No input here; the hidden agent terminal may still hold the focus.
    { when: "always" },
  );
  cleanup(stop);
  const count = (m: MachineInfo) => {
    const n = agentsOn(m.name).length;
    return n === 1 ? "1 agent" : `${n} agents`;
  };
  return (
    <View style={{ flexGrow: 1 }}>
      <View style={{ height: CH, flexDirection: "row", width: cols() * CW }}>
        <Text style={{ fontWeight: "700" }}> Machines</Text>
        <Text style={{ flexGrow: 1, color: muted }} numberOfLines={1}>
          {cols() >= 80 ? "    every computer Orrery runs agents on" : ""}
        </Text>
        <Text onPress={() => screen.set("machine-add")}>{label("+ Add a machine")}  </Text>
      </View>
      <Text style={{ color: muted }}>{"─".repeat(cols())}</Text>
      <Each of={machines()}>
        {(m: () => MachineInfo, i: () => number) => (
          <View>
            <View style={{ height: CH, flexDirection: "row", width: cols() * CW }}>
              <Text onPress={() => pick.set(i())} numberOfLines={1} style={{ fontWeight: pick() === i() ? "700" : "400" }}>
                {`${pick() === i() ? " ▌ " : "   "}${clip(m().name, 17).padEnd(18)}${clip(m().local ? "local" : `ssh ${m().ssh}`, 30).padEnd(31)}`}
              </Text>
              <Text style={{ color: badge(m()).color }}>{badge(m()).text.padEnd(15)}</Text>
              <Text style={{ flexGrow: 1 }} numberOfLines={1}>
                {m().state === "offline" || m().state === "lost" ? clock(m().since) : count(m())}
              </Text>
              {pick() === i() && !m().local ? (
                <View style={{ height: CH, flexDirection: "row" }}>
                  {m().state === "connected" ? (
                    <Text onPress={() => open(m())}>{label("Open")}   </Text>
                  ) : (
                    <Text onPress={() => reconnect(m().name)}>{label("Reconnect")}   </Text>
                  )}
                  <Text onPress={() => remove(m())}>{label("Remove")}  </Text>
                </View>
              ) : null}
            </View>
            {pick() === i() ? (
              <Each of={agentsOn(m().name)}>
                {(t: () => Tab) => (
                  <Text numberOfLines={1} style={{ color: muted }}>
                    {`        ${tabs().indexOf(t()) + 1} ${shape(t().status())} ${clip(t().name, 18).padEnd(20)}${shape(t().status())} ${statusWord(t().status())}`}
                  </Text>
                )}
              </Each>
            ) : null}
            {pick() === i() && m().error && m().state !== "connected" ? (
              <Text numberOfLines={2} style={{ color: muted }}>{`        ${clip(String(m().error), cols() * 2 - 10)}`}</Text>
            ) : null}
          </View>
        )}
      </Each>
      {failed() ? <Text numberOfLines={3} style={{ color: red }}>{` ✗ ${failed()}`}</Text> : null}
      {machines().length === 1 ? (
        <Text style={{ color: muted }}>{"   Run agents on another computer: Add a machine, with the address you give ssh."}</Text>
      ) : null}
    </View>
  );
}

type Step =
  | { s: "form" }
  | { s: "checking" }
  | { s: "missing"; os: string; install: string }
  | { s: "installing"; os: string }
  | { s: "failed"; error: string; fix: string };

/**
 * Add a machine: a name and the address ssh takes. Orrery checks the other
 * side, shows ssh's own error and the check to make, and installs itself
 * there only after the person says yes (decision 0146 Limits).
 */
export function AddMachine() {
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
        step.set({ s: "failed", error: String(c?.error ?? "it failed"), fix: String(c?.fix ?? "") });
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
  const st = () => step();
  return (
    <Panel title="Add a machine" hint="esc" width={64}>
      <Text style={{ fontWeight: "700" }}> Name</Text>
      <Input value={name()} onChange={({ value }: any) => name.set(value)} placeholder="devbox" accessibilityLabel="Name" autoFocus />
      <Text style={{ fontWeight: "700" }}> SSH address</Text>
      <Input value={address()} onChange={({ value }: any) => address.set(value)} onSubmit={connect} placeholder="me@devbox.example" accessibilityLabel="SSH address" />
      <Text style={{ color: muted }}> Uses your ssh config and keys. Orrery stores no password.</Text>
      {st().s === "checking" ? <Text style={{ color: muted }}>  ⠋ Connecting over SSH…</Text> : null}
      {st().s === "installing" ? <Text style={{ color: muted }}>{`  ⠋ Installing Orrery on ${name()}…`}</Text> : null}
      {st().s === "missing" || st().s === "installing" ? (
        <View>
          <Text style={{ color: green }}>  ✓ Connected over SSH</Text>
          <Text style={{ color: green }}>{`  ✓ ${(st() as any).os}`}</Text>
          <Text style={{ color: amber }}>  ◆ Orrery is not installed there</Text>
        </View>
      ) : null}
      {st().s === "missing" ? (
        <View>
          <Text>{` Install it on ${name() || "that machine"}? It runs there:`}</Text>
          <Text numberOfLines={2} style={{ color: muted }}>{`  ${(st() as any).install}`}</Text>
        </View>
      ) : null}
      {st().s === "failed" ? (
        <View>
          <Text style={{ color: red }}>  ✗ Could not connect</Text>
          <Text numberOfLines={3}>{` ${(st() as any).error}`}</Text>
          {(st() as any).fix ? <Text numberOfLines={2} style={{ color: muted }}>{` ${(st() as any).fix}`}</Text> : null}
        </View>
      ) : null}
      <View style={{ height: CH, flexDirection: "row", justifyContent: "flex-end" }}>
        <Text onPress={back}>{label("Cancel")}   </Text>
        {st().s === "missing" ? (
          <Text onPress={install} style={{ fontWeight: "700" }}>{label("Install and connect")} </Text>
        ) : (
          <Text onPress={connect} style={{ fontWeight: "700" }}>{label(st().s === "failed" ? "Try again" : "Connect")} </Text>
        )}
      </View>
    </Panel>
  );
}

/** The machines in the key bar: `● this computer  ● devbox  ○ gpu-box`. */
export function machineDots(width: number): string {
  const dots = machines().map((m) => `${m.local || m.state === "connected" ? "●" : "○"} ${m.name}`);
  let out = "";
  for (const d of dots) {
    if ([...out].length + [...d].length + 2 > width) break;
    out += `${d}  `;
  }
  return out || `● ${LOCAL}  `;
}

