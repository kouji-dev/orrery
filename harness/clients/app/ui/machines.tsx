// Machines (decision 0146 §5, design: machines, machine-add, machine-lost):
// every computer the app runs agents on, reached over the person's own SSH.
// A machine is a label on a tab; its agents sit in the same tab bar.
import { cleanup, keymap, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { ask, call, explain } from "./orrery.js";
import { C, CH, CW, LOCAL, active, badge, clip, cols, machineLabel, machines, say, screen, shape, statusBg, statusColor, statusWord, tabs, where, type MachineInfo, type Tab } from "./state.js";
import { Buttons, Gap, Panel, addTab } from "./panels.js";
import { Badge, Button, clamp } from "./sdk/ui.js";

export function clock(ms?: number | null): string {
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
        else addTab({ terminal: t.terminal, name: t.name, command: t.command, cwd: t.cwd, state: t.state, ask: t.ask, machine: name });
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

/** ` Machines    every computer Orrery runs agents on        + Add a machine `, then the rule. */
function MachinesHeader() {
  return (
    <View>
      <View style={{ height: CH, flexDirection: "row", width: cols() * CW }}>
        <Text style={{ fontWeight: "700" }}> Machines</Text>
        <Text style={{ ...clamp(1), flexGrow: 1, color: C.d }}>
          {cols() >= 80 ? "    every computer Orrery runs agents on" : ""}
        </Text>
        <Button text="+ Add a machine" kind="primary" onPress={() => screen.set("machine-add")} />
        <Gap />
      </View>
      <Text style={{ color: C.dd }}>{"─".repeat(cols())}</Text>
    </View>
  );
}

/** Reads the list again now, then every 30 s while the screen is open (decision 0161): call in a component. */
export function pollMachines() {
  let timer: number | undefined;
  const poll = () => {
    call<MachineInfo[]>("machines").then((l) => Array.isArray(l) && l.length && machines.set(l), () => {});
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

export function Machines() {
  const pick = signal(0);
  const failed = signal<string | null>(null);
  const chosen = () => machines()[pick()];
  pollMachines();
  const remove = (m: MachineInfo) => {
    if (m.local) return;
    failed.set(null);
    removeMachine(m).then(
      () => pick.set(0),
      (e) => failed.set(String(e)),
    );
  };
  const stop = keymap.bind(
    {
      up: () => pick.update((i) => Math.max(0, i - 1)),
      down: () => pick.update((i) => Math.min(machines().length - 1, i + 1)),
      enter: () => chosen() && open(chosen()!),
      a: () => screen.set("machine-add"),
      r: () => chosen() && !chosen()!.local && !chosen()!.unused && reconnect(chosen()!.name),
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
      <MachinesHeader />
      <Each of={machines()}>
        {(m: () => MachineInfo, i: () => number) => {
          const on = () => pick() === i();
          return (
            <View>
              <View style={{ height: CH, flexDirection: "row", width: cols() * CW, backgroundColor: on() ? C.sel : undefined }}>
                <Text onPress={() => pick.set(i())} style={{ color: C.ac }}>
                  {on() ? " ▌ " : "   "}
                </Text>
                <Text onPress={() => pick.set(i())} style={{ ...clamp(1), fontWeight: "700" }}>
                  {clip(machineLabel(m().name), 17).padEnd(18)}
                </Text>
                <Text style={{ ...clamp(1), color: C.d }}>
                  {route(m(), Math.max(5, Math.min(30, cols() - 50))).padEnd(Math.max(5, Math.min(30, cols() - 50)) + 1)}
                </Text>
                {m().unused ? null : <Badge {...badge(m())} />}
                <Text style={{ ...clamp(1), flexGrow: 1, color: m().unused ? C.d : C.d2 }}>
                  {m().unused ? "unused: reached through the relay" : `   ${m().state === "offline" || m().state === "lost" ? clock(m().since) : count(m())}`}
                </Text>
                {on() && !m().local ? (
                  <View style={{ height: CH, flexDirection: "row" }}>
                    {m().unused ? null : m().state === "connected" ? (
                      <Button text="Open" kind="primary" onPress={() => open(m())} />
                    ) : (
                      <Button text="Reconnect" onPress={() => reconnect(m().name)} />
                    )}
                    <Gap />
                    {m().how === "relay" ? null : <Button text="Remove" onPress={() => remove(m())} />}
                    <Gap />
                  </View>
                ) : null}
              </View>
              {m().unused ? (
                <Text style={{ ...clamp(1), color: C.d }}>{`      remove it: orrery machine remove ${m().name}`}</Text>
              ) : null}
              {on() ? (
                <Each of={agentsOn(m().name)}>
                  {(t: () => Tab) => (
                    <Text style={{ ...clamp(1) }}>
                      <Text style={{ color: C.d }}>{`      ${tabs().indexOf(t()) + 1} `}</Text>
                      <Text style={{ color: statusColor(t().status()) }}>{shape(t().status())}</Text>
                      {` ${clip(t().name, 18).padEnd(20)}`}
                      <Text style={{ color: statusColor(t().status()), backgroundColor: statusBg(t().status()) }}>
                        {` ${shape(t().status())} ${statusWord(t().status())} `}
                      </Text>
                    </Text>
                  )}
                </Each>
              ) : null}
              {on() && m().error && m().state !== "connected" ? (
                <Text style={{ ...clamp(2), color: C.d }}>{`        ${clip(String(m().error), cols() * 2 - 10)}`}</Text>
              ) : null}
            </View>
          );
        }}
      </Each>
      {failed() ? <Text style={{ ...clamp(3), color: C.er }}>{` ✗ ${failed()}`}</Text> : null}
      {machines().length === 1 ? (
        <Text style={{ color: C.d }}>{"   Run agents on another computer: Add a machine, with the address you give ssh."}</Text>
      ) : null}
    </View>
  );
}

export type Step =
  | { s: "form" }
  | { s: "checking" }
  | { s: "missing"; os: string; install: string }
  | { s: "installing"; os: string }
  | { s: "failed"; error: string; fix: string; joined?: boolean };

/** A step of the check: `  ✓ Connected over SSH`, its mark in its colour. */
function Check(p: { mark: string; color?: string; text: string }) {
  return (
    <View style={{ height: CH, flexDirection: "row" }}>
      <Text style={{ color: p.color }}>{`  ${p.mark} `}</Text>
      <Text>{p.text}</Text>
    </View>
  );
}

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

export function AddMachine() {
  const { name, address, step, back, connect, install } = machineForm();
  const st = () => step();
  return (
    <View style={{ flexGrow: 1 }}>
      <MachinesHeader />
      <Panel title="Add a machine" hint="esc" width={64}>
        <Text style={{ color: C.d }}> Name</Text>
        <Input value={name()} onChange={({ value }: any) => name.set(value)} placeholder="devbox" accessibilityLabel="Name" autoFocus />
        <Text style={{ color: C.d }}> SSH address</Text>
        <Input value={address()} onChange={({ value }: any) => address.set(value)} onSubmit={connect} placeholder="me@devbox.example" accessibilityLabel="SSH address" />
        <Text style={{ color: C.d }}> Uses your ssh config and keys. Orrery stores no password.</Text>
        {st().s === "checking" ? <Text style={{ color: C.d }}>  ⠋ Connecting over SSH…</Text> : null}
        {st().s === "installing" ? <Text style={{ color: C.d }}>{`  ⠋ Installing Orrery on ${name()}…`}</Text> : null}
        {st().s === "missing" || st().s === "installing" ? (
          <View>
            <Check mark="✓" color={C.ok} text="Connected over SSH" />
            <Check mark="✓" color={C.ok} text={String((st() as any).os)} />
            <Check mark="◆" color={C.at} text="Orrery is not installed there" />
          </View>
        ) : null}
        {st().s === "missing" ? (
          <View>
            <Text>{` Install it on ${name() || "that machine"}? It runs there:`}</Text>
            <Text style={{ ...clamp(2), color: C.d }}>{`  ${(st() as any).install}`}</Text>
          </View>
        ) : null}
        {st().s === "failed" ? (
          <View>
            <View style={{ height: CH, flexDirection: "row" }}>
              <Text> </Text>
              <Badge text={(st() as any).joined ? "✗ Joined to a relay" : "✗ Could not connect"} fg={C.er} bg={C.bgErP} />
            </View>
            <Text style={{ ...clamp(3), color: C.d }}>{` ${(st() as any).error}`}</Text>
            {(st() as any).fix ? <Text style={{ ...clamp(2) }}>{` ${(st() as any).fix}`}</Text> : null}
          </View>
        ) : null}
        <Buttons>
          <Button text="Cancel" onPress={back} />
          <Gap />
          {st().s === "missing" ? (
            <Button text="Install and connect" kind="primary" onPress={install} />
          ) : (
            <Button text={st().s === "failed" ? "Try again" : "Connect"} kind="primary" onPress={connect} />
          )}
          <Gap />
        </Buttons>
      </Panel>
    </View>
  );
}

/** The machines in the key bar, as many as fit `width`: `● this computer  ● devbox  ○ gpu-box`. */
export function machineDots(width: number): { on: boolean; name: string }[] {
  const out: { on: boolean; name: string }[] = [];
  let used = 0;
  for (const m of machines()) {
    if (m.unused) continue;
    const name = machineLabel(m.name);
    used += [...name].length + 4;
    if (used > width) break;
    out.push({ on: m.local || m.state === "connected", name });
  }
  return out.length ? out : [{ on: true, name: machineLabel(LOCAL) }];
}
