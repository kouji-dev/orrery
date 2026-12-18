// Machines and Add a machine: every computer Orrery runs agents on, over SSH or through the relay, never both.
// The list, its polling, Open, Reconnect, Remove and the add flow are the app's (`app/machines.js`).
import { cleanup, keymap, signal, Text, View } from "nsh";
import { Badge, Button, Field, Muted, Notice, Scroll, ds, palette, radius } from "@getorrery/app/ui";
import { agentsOn, clock, machineForm, open, pollMachines, reconnect, removeMachine, route } from "app/machines.js";
import { badge, machineLabel, machines, screen, shape, statusColor, statusWord, tabs, type MachineInfo } from "app/state.js";
import { Frame, NavItem } from "./addons.js";

function Nav(p: { adding: boolean }) {
  return (
    <View style={{ gap: 2 }}>
      <NavItem icon="machines" text="Machines" on={!p.adding} onPress={() => screen.set("machines")} />
      <NavItem icon="plus" text="Add a machine" on={p.adding} onPress={() => screen.set("machine-add")} />
    </View>
  );
}

/** The state's badge in its tint: the app's words (`● connected`, `◌ reconnecting`, `○ offline`). */
function StateBadge(p: { m: MachineInfo }) {
  const b = () => badge(p.m);
  const tint = () => (p.m.state === "connected" ? "ok" : p.m.state === "offline" ? "d" : "at");
  return <Badge text={b().text} tint={tint()} />;
}

export function Machines() {
  const failed = signal<string | null>(null);
  pollMachines();
  const stop = keymap.bind({ escape: () => screen.set(null), a: () => screen.set("machine-add") }, { when: "always" });
  cleanup(stop);
  const remove = (m: MachineInfo) => {
    failed.set(null);
    removeMachine(m).catch((e) => failed.set(String(e)));
  };
  const count = (m: MachineInfo) => {
    const n = agentsOn(m.name).length;
    return n === 1 ? "1 agent" : `${n} agents`;
  };
  return (
    <Frame
      icon="machines"
      title="Machines"
      sub="Every computer Orrery runs agents on"
      nav={<Nav adding={false} />}
      head="Machines"
      headSub="Reached over your own SSH, or through the relay"
      right={<Button text="+ Add a machine" kind="primary" onPress={() => screen.set("machine-add")} />}
    >
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <Scroll style={{ flexGrow: 1, flexBasis: 0, borderWidth: 1, borderColor: ds.hair, borderRadius: 8 }}>
        <Each of={machines()}>
          {(m: () => MachineInfo) => (
            <View style={{ flexDirection: "column", gap: 4, paddingHorizontal: 12, paddingVertical: 10, borderBottomWidth: 1, borderColor: ds.hair }}>
              <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
                <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
                  <Text style={{ numberOfLines: 1, fontWeight: "600", color: palette.ink }}>{machineLabel(m().name)}</Text>
                  <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{route(m(), 60)}</Text>
                </View>
                {m().unused ? <Badge text="unused" tint="d" /> : <StateBadge m={m()} />}
                <Text style={{ numberOfLines: 1, width: 90, fontSize: 12, color: palette.d }}>
                  {m().unused ? "" : m().state === "offline" || m().state === "lost" ? clock(m().since) : count(m())}
                </Text>
                {m().local || m().unused ? null : m().state === "connected" ? (
                  <Button text="Open" kind="primary" onPress={() => open(m())} />
                ) : (
                  <Button text="Reconnect" onPress={() => reconnect(m().name)} />
                )}
                {m().local || m().how === "relay" ? null : <Button text="Remove" kind="ghost" onPress={() => remove(m())} />}
              </View>
              {m().unused ? <Muted style={{ fontSize: 12 }}>{`Reached through the relay; this SSH entry is never dialled. Remove it: orrery machine remove ${m().name}`}</Muted> : null}
              {m().error && m().state !== "connected" ? <Notice kind="er" text={String(m().error)} /> : null}
              {agentsOn(m().name).map((t) => (
                <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 4 }}>
                  <Text style={{ width: 22, fontSize: 12, color: palette.d }}>{String(tabs().indexOf(t) + 1)}</Text>
                  <Text style={{ color: statusColor(t.status()) }}>{shape(t.status())}</Text>
                  <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, color: palette.d2 }}>{t.name}</Text>
                  <Muted style={{ fontSize: 12 }}>{statusWord(t.status())}</Muted>
                </View>
              ))}
            </View>
          )}
        </Each>
      </Scroll>
      {machines().length === 1 ? <Muted>Run agents on another computer: Add a machine, with the address you give ssh.</Muted> : null}
    </Frame>
  );
}

/** A check's line: `✓ Connected over SSH`, its mark in its colour. */
function Check(p: { mark: string; color: string; text: string }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
      <Text style={{ width: 14, color: p.color }}>{p.mark}</Text>
      <Text style={{ color: palette.d2 }}>{p.text}</Text>
    </View>
  );
}

export function AddMachine() {
  const { name, address, step, back, connect, install } = machineForm();
  const st = () => step() as any;
  return (
    <Frame icon="machines" title="Machines" sub="Every computer Orrery runs agents on" nav={<Nav adding />} head="Add a machine" headSub="Orrery checks the other side, then installs itself there only if you say yes">
      <View style={{ width: 520, maxWidth: "100%", gap: 12 }}>
        <Field label="Name" value={name()} onChange={({ value }: any) => name.set(value)} placeholder="devbox" accessibilityLabel="Name" autoFocus />
        <Field label="SSH address" value={address()} onChange={({ value }: any) => address.set(value)} onSubmit={connect} placeholder="me@devbox.example" accessibilityLabel="SSH address" />
        <Muted style={{ fontSize: 12 }}>Uses your ssh config and keys. Orrery stores no password.</Muted>
        {st().s === "checking" ? <Muted>⠋ Connecting over SSH…</Muted> : null}
        {st().s === "installing" ? <Muted>{`⠋ Installing Orrery on ${name()}…`}</Muted> : null}
        {st().s === "missing" || st().s === "installing" ? (
          <View style={{ gap: 4 }}>
            <Check mark="✓" color={palette.ok} text="Connected over SSH" />
            <Check mark="✓" color={palette.ok} text={String(st().os)} />
            <Check mark="◆" color={palette.at} text="Orrery is not installed there" />
          </View>
        ) : null}
        {st().s === "missing" ? (
          <View style={{ gap: 4 }}>
            <Text style={{ color: palette.ink }}>{`Install it on ${name() || "that machine"}? It runs there:`}</Text>
            <View style={{ padding: 8, borderRadius: radius.sm, backgroundColor: ds.well, borderWidth: 1, borderColor: ds.hair }}>
              <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{String(st().install)}</Text>
            </View>
          </View>
        ) : null}
        {st().s === "failed" ? (
          <View style={{ gap: 6 }}>
            <Notice kind="er" text={st().joined ? "Joined to a relay" : "Could not connect"} />
            <Text style={{ color: palette.d }}>{String(st().error)}</Text>
            {st().fix ? <Text style={{ color: palette.ink }}>{String(st().fix)}</Text> : null}
          </View>
        ) : null}
        <View style={{ flexDirection: "row", gap: 8, justifyContent: "flex-end" }}>
          <Button text="Cancel" onPress={back} />
          {st().s === "missing" ? (
            <Button text="Install and connect" kind="primary" onPress={install} />
          ) : (
            <Button
              text={st().s === "failed" ? "Try again" : "Connect"}
              kind="primary"
              disabled={st().s === "checking" || st().s === "installing"}
              onPress={connect}
            />
          )}
        </View>
      </View>
    </Frame>
  );
}
