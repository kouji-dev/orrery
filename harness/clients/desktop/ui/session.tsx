// Above the agent's terminal (board: `design/ade/ade.dc.html`). Agent mode: the session's line (its state, project,
// folder and machine) and the action bar (the panes' views, Reload, Stop). IDE mode: one bar with the session's
// name and the same actions; the tabs are in the top bar. No agent: the way to start one.
import { Text, View } from "nsh";
import { Button, Icon, Kbd, ds, palette, type IconName } from "@getorrery/app/ui";
import { params, post } from "app/orrery.js";
import { showInPane } from "app/layout.js";
import { LOCAL, active, base, current, home, statusWord, views, type Tab as AgentTab } from "app/state.js";
import { BAR, HEAD, INSET, PANE_HEAD, belowOpen, belowView, belowViews, centre, mode, rightView, rightViews, sideOpen, terminalsShown } from "./shell.js";
import { Dot, projectOf } from "./bits.js";

/** An outlined button of the action bar (`.o-btn--outline.o-btn--sm`): `on` while what it opens is shown. */
function BarButton(p: { text: string; icon?: IconName; on?: boolean; tip?: string; onPress: () => void }) {
  return (
    <View
      tooltip={p.tip}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: palette.chip }}
      style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 5, paddingHorizontal: 7, borderRadius: 5, borderWidth: 1, borderColor: p.on ? ds.hair2 : ds.hair, backgroundColor: p.on ? palette.chip : "transparent", cursor: "pointer", flexShrink: 0 }}
    >
      {p.icon ? <Icon name={p.icon} size={11} tone={p.on ? "ac" : "d2"} /> : null}
      <Text style={{ numberOfLines: 1, fontSize: 12, color: p.on ? palette.ink : palette.d2 }}>
        {p.text}
      </Text>
    </View>
  );
}
/** A square ghost button (`.o-btn--ghost.o-btn--icon`, 22 points). */
function IconBtn(p: { icon: IconName; tip: string; on?: boolean; tone?: "er"; onPress: () => void }) {
  return (
    <View
      tooltip={p.tip}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: palette.chip }}
      style={{ width: 22, height: 22, borderRadius: 5, alignItems: "center", justifyContent: "center", backgroundColor: p.on ? palette.chip : "transparent", cursor: "pointer", flexShrink: 0 }}
    >
      <Icon name={p.icon} size={13} tone={p.tone ?? (p.on ? "ac" : "d")} />
    </View>
  );
}
const Rule = () => <View style={{ width: 1, height: 16, backgroundColor: ds.hair, flexShrink: 0 }} />;

/** The panes' views and the session's own acts: the same in both modes. */
function Actions(p: { close: (i: number) => void; labels: boolean; run: (command: string) => void }) {
  const t = () => current();
  const showSide = (key: string) => {
    showInPane("right", key);
    sideOpen.set(true);
  };
  const showBelow = (key: string) => {
    showInPane("below", key);
    belowOpen.set(true);
  };
  const isView = () => t()?.kind === "view";
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexShrink: 0 }}>
      {p.labels && !isView()
        ? [
            ...rightViews().map((v) => <BarButton text={v.title} icon="split" on={rightView()?.key === v.key} tip={`${v.title} beside the session`} onPress={() => (rightView()?.key === v.key ? sideOpen.set(false) : showSide(v.key))} />),
            ...belowViews().map((v) => <BarButton text={v.title} icon="panel" on={belowView()?.key === v.key} tip={`${v.title} under the session`} onPress={() => (belowView()?.key === v.key ? belowOpen.set(false) : showBelow(v.key))} />),
            <BarButton text="Terminal" icon="terminal" on={terminalsShown()} tip="Your shell under the session, in its folder" onPress={() => p.run("terminal")} />,
          ]
        : null}
      {p.labels && !isView() ? <Rule /> : null}
      {isView() && t()!.viewKey ? <IconBtn icon="reload" tip="Reload the view" onPress={() => post("reload", { key: t()!.viewKey })} /> : null}
      {!isView() && rightViews().length ? <IconBtn icon="split" tip={sideOpen() ? "Hide the side pane" : "Show the side pane"} on={sideOpen()} onPress={() => sideOpen.update((v) => !v)} /> : null}
      {!isView() ? <IconBtn icon="panel" tip={belowOpen() ? "Hide the bottom pane" : "Show the bottom pane"} on={belowOpen()} onPress={() => belowOpen.update((v) => !v)} /> : null}
      {t() ? (
        t()!.kind === "agent" ? (
          <BarButton text="Stop" icon="stop" tip="Stop the agent and close its tab" onPress={() => p.close(active())} />
        ) : (
          <IconBtn icon="close" tip="Close the tab" onPress={() => p.close(active())} />
        )
      ) : null}
    </View>
  );
}

/** Its machine as a chip (`local`, or the machine's name). */
function MachineChip(p: { tab: () => AgentTab }) {
  return (
    <View style={{ height: 17, flexDirection: "row", alignItems: "center", gap: 4, paddingHorizontal: 6, borderRadius: 4, borderWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
      <Icon name="machines" size={10} tone="d" />
      <Text style={{ fontFamily: ds.mono, fontSize: 10.5, color: palette.d }}>{p.tab().machine === LOCAL ? "local" : p.tab().machine}</Text>
    </View>
  );
}

function SessionHead(p: { close: (i: number) => void; run: (command: string) => void }) {
  const t = () => current()!;
  const where = () => {
    const pr = projectOf(t().cwd);
    return pr ? `${pr.name} · ${base(t().cwd)}` : home(t().cwd);
  };
  return (
    <View style={{ flexShrink: 0 }}>
      <View style={{ height: HEAD, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, backgroundColor: ds.bg, borderBottomWidth: 1, borderColor: ds.hair }}>
        {t().kind === "view" ? <Icon name="panel" size={13} tone="d" /> : <Dot status={t().status()} />}
        <Text style={{ numberOfLines: 1, fontSize: 12, fontWeight: "500", color: palette.d2, flexShrink: 0 }}>
          {t().kind === "view" ? t().name : statusWord(t().status())}
        </Text>
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>
          {t().kind === "view" ? "view" : `${t().name} · ${where()}`}
        </Text>
        <MachineChip tab={t} />
      </View>
      <View style={{ height: BAR, flexDirection: "row", alignItems: "center", justifyContent: "flex-end", paddingHorizontal: 12, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Actions close={p.close} run={p.run} labels />
      </View>
    </View>
  );
}

/** IDE mode: the shown tab's bar over its body (`section` header of the board's IDE). */
function IdeHead(p: { close: (i: number) => void; run: (command: string) => void }) {
  const t = () => current()!;
  // The card is laid out of flow: the tab's body (a terminal, a view, a note) is drawn over its lower part.
  return (
    <View style={{ height: INSET + PANE_HEAD, flexShrink: 0 }}>
    <View style={{ position: "absolute", left: INSET - 1, top: INSET - 1, width: centre().w - 2 * (INSET - 1), height: centre().h - 2 * (INSET - 1), borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.bg, overflow: "hidden" }}>
    <View style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 8, paddingRight: 6, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
      <View style={{ height: 24, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 7, flexGrow: 1, flexBasis: 0, minWidth: 0, overflow: "hidden" }}>
        {t().kind === "view" ? <Icon name="panel" size={12} tone="d" /> : <Dot status={t().status()} size={6} />}
        <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.ink, flexShrink: 0 }}>
          {t().kind === "view" ? (views().find((v) => v.key === t().viewKey)?.title ?? t().name) : t().name}
        </Text>
        {/* The folder gives way first: the actions never sit over it in a narrow centre. */}
        <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11.5, color: palette.d, flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          {t().kind === "view" ? "" : home(t().cwd)}
        </Text>
      </View>
      <Actions close={p.close} run={p.run} labels={false} />
    </View>
    </View>
    </View>
  );
}

export function CentreHead(p: { run: (command: string) => void; close: (i: number) => void }) {
  // A component runs once: the choice is made in JSX, where it follows the signals.
  return <>{current() ? mode() === "ide" ? <IdeHead close={p.close} run={p.run} /> : <SessionHead close={p.close} run={p.run} /> : null}</>;
}

/** No agent open: the way to start one. */
export function Empty(p: { run: (command: string) => void }) {
  return (
    <View style={{ flexGrow: 1, alignItems: "center", justifyContent: "center", gap: 10, width: centre().w, paddingHorizontal: 24 }}>
      <View style={{ width: 44, height: 44, borderRadius: 10, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
        <Icon name="agent" size={22} tone="ac" />
      </View>
      <Text style={{ fontSize: 16, fontWeight: "600", color: palette.ink }}>No agent running</Text>
      <Text style={{ color: palette.d, textAlign: "center" }}>Start one in a folder: it runs in the node and keeps running when this window closes.</Text>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 10, marginTop: 6 }}>
        <Button text="+ New agent" kind="primary" onPress={() => p.run("new-agent")} />
        <Kbd k={`${params.leader} t`} />
      </View>
    </View>
  );
}
