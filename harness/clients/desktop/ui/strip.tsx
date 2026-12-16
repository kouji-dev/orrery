// The session strip (decision 0179, board `proposal-folder-tabs`): a row under the top bar with the tabs of the folder
// in front: a session, a group, a file, a view, a web page. `+` is New session in this folder; the button before it
// lists the folder's sessions that no tab shows. Each session's mark carries its state.
import { cleanup, effect, signal, untracked, Text, View } from "nsh";
import { AgentIcon, Icon, ds, palette, tip } from "@getorrery/app/ui";
import { screen, statusColor, views } from "app/state.js";
import { STRIP, TOP, centre, motion, viewSession } from "./shell.js";
import { NameField, launchers, loadLaunchers, popup } from "./bits.js";
import { draft, folderOf, sessions } from "./sessions.js";
import { stateOf, type Run } from "./lifecycle.js";
import { closeOthers, closeRight, closeTab as closeDeskTab, folderTabs, kindOf, moveTab, openSession, renameTab, showTab, shownFolder, shownTab, tabName, whereOpen, type DeskTab, type Pane } from "./tabs.js";
import { cancelDrag, dragOver, dropAt, startDrag } from "./groups.js";
import { overflowMenu, tabAdded, type Entry } from "./menus.js";
import { isExt, paneKind, paneName, paneless } from "./arrange.js";
import { iconOf } from "./pane.js";
import { renameSession, renamingSession, sessionAct, sessionEntries, sessionSubject } from "./session-menu.js";

/** The board's `.ss-tab`: a tab fits its mark, name and ✕, from 96 to 220 points (the name then ends in an ellipsis). */
const TAB_MIN = 96;
const TAB_MAX = 220;
/** New session's room after the tabs (24 and its 2 in), the folder's unopened sessions' button, the overflow button's. */
const PLUS_W = 26;
const SESSIONS_W = 44;
const MORE_W = 44;

/** The working mark's angle: it turns while a session works (`MOTION`), a step every 100 ms, a turn in 1.2 s. */
const turn = signal(0);
let turning: any = null;
function followWorking(any: boolean) {
  const step = () => {
    turn.update((d) => (d + 30) % 360);
    turning = setTimeout(step, 100);
  };
  if (any && motion() && !turning) turning = setTimeout(step, 100);
  if ((!any || !motion()) && turning) {
    clearTimeout(turning);
    turning = null;
  }
}

/** A state's mark at an icon's corner (rail's `Mark` at HEAD): running a dot, working a turning ring, needs you a dot; stopped none. */
function StateMark(p: { run: () => Run }) {
  const c = () => (p.run() === "needs-you" ? statusColor("needs-you") : statusColor("running")) ?? palette.ac;
  const spin = () => p.run() === "working";
  const z = () => (spin() ? 9 : p.run() === "stopped" ? 1 : 7);
  return (
    <View
      accessibilityLabel={p.run() === "needs-you" ? "needs you" : p.run()}
      style={{
        position: "absolute",
        right: -3 - (spin() ? 1 : 0),
        top: -3 - (spin() ? 1 : 0),
        width: z(),
        height: z(),
        borderRadius: z() / 2,
        borderWidth: spin() ? 1.5 : 0,
        borderColor: c(),
        ...(spin() && motion() ? { borderRightColor: "transparent", transform: [{ rotate: `${turn()}deg` }] } : {}),
        backgroundColor: spin() || p.run() === "stopped" ? "transparent" : c(),
        boxShadow: spin() || p.run() === "stopped" ? undefined : `0 0 0 2px ${ds.panel}`,
      }}
    />
  );
}

/** A tab's mark (`.ss-mark`): the launcher's when an agent runs in the session, else a terminal's; its state at the corner. */
function TabMark(p: { session: string }) {
  loadLaunchers();
  const s = () => sessions().find((x) => x.name === p.session);
  const l = () => launchers().find((x) => x.id === s()?.run);
  const run = () => stateOf(p.session);
  return (
    <View style={{ width: 14, height: 14, flexShrink: 0 }}>
      {s()?.run ? (
        <AgentIcon brand={s()!.run!} label={l()?.title ?? s()!.run!} dim={run() === "stopped"} glyph={l()?.glyph ?? s()!.run!.slice(0, 1).toUpperCase()} color={l()?.color ?? undefined} size={14} />
      ) : (
        <View style={{ width: 14, height: 14, borderRadius: 4, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center", opacity: run() === "stopped" ? 0.5 : 1 }}>
          <Icon name="terminal" size={10} tone="d" />
        </View>
      )}
      <StateMark run={run} />
    </View>
  );
}

/** The session of a tab that is one session alone (not a group, a file, a view or a web page). */
const soleSession = (t: DeskTab): string | null => (!paneless(t) && t.panes.length === 1 && paneKind(t.panes[0]) === "terminal" ? t.panes[0].session : null);
/** An extension pane's mark: its icon (else its kind's), in the terminal mark's box. */
const ExtMark = (p: { pane: Pane }) => (
  <View style={{ width: 14, height: 14, borderRadius: 4, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
    <Icon name={p.pane.icon ?? kindOf(p.pane.kind)?.icon ?? "panel"} size={10} tone="d" />
  </View>
);

/** A tab's menu (an icon before each item): Rename group (a group's), Close tab, Close others, Close to the right; a session's own below. */
function deskTabMenu(t: DeskTab, rename: () => void, e?: any) {
  const list = folderTabs(untracked(shownFolder));
  const i = list.findIndex((x) => x.id === t.id);
  const mine = soleSession(t);
  const entries: Entry[] = [
    ...(t.panes.length > 1 ? [{ id: "rename", label: "Rename group", icon: "edit" } as Entry, "sep" as Entry] : []),
    { id: "close", label: "Close tab", icon: "close" },
    { id: "close-others", label: "Close others", icon: "x", disabled: list.length < 2 },
    { id: "close-right", label: "Close to the right", icon: "arrow-right", disabled: i >= list.length - 1 },
    ...(mine ? ["sep" as Entry, ...sessionEntries(mine)] : []),
    // `app.tab` (and `app.session` for one session alone): what extensions add, one group last.
    ...tabAdded({ tab: t.id, name: tabName(t), kind: t.view ? "view" : t.panes.length > 1 ? "group" : "session", session: mine ?? undefined }, mine ? sessionSubject(mine) : undefined),
  ];
  popup(entries, (id) => {
    if (id === "close") closeDeskTab(t.id);
    else if (id === "close-others") closeOthers(t.id);
    else if (id === "close-right") closeRight(t.id);
    else if (mine) sessionAct(mine, id);
    else if (id === "rename") rename();
  }, e);
}

const stateWord = (r: Run) => (r === "needs-you" ? "needs you" : r);

/** The folder in front's tabs, the folder's unopened sessions, and New session. */
export function Strip() {
  // Where each tab lies in its row, and the row's room: nsh says (`onLayout`).
  const spans = signal<Record<string, { x: number; w: number }>>({});
  const room = signal(0);
  const laid = (id: string, b: any) => {
    const s = { x: Math.round(b?.origin?.x ?? 0), w: Math.round(b?.size?.width ?? 0) };
    const was = spans()[id];
    if (!was || was.x !== s.x || was.w !== s.w) spans.update((m) => ({ ...m, [id]: s }));
  };
  const tabs = () => folderTabs(shownFolder());
  // The folder's sessions no tab shows: Open ones are tabs already.
  const closed = () => sessions().filter((s) => folderOf(s.name) === shownFolder() && !whereOpen(s.name));
  effect(() => {
    followWorking(tabs().some((t) => t.panes.some((x) => paneKind(x) === "terminal" && stateOf(x.session) === "working")));
  });
  cleanup(() => followWorking(false));
  // Crowded, the tabs shrink toward their minimum; past it only the tabs that fit are drawn, from `first`, and the
  // overflow button lists them all. Never drawn cut.
  const first = signal(0);
  const reserve = () => PLUS_W + (closed().length ? SESSIONS_W : 0);
  const crowded = () => room() > 0 && tabs().length * TAB_MIN > room() - reserve();
  const fit = () => (crowded() ? Math.max(1, Math.floor((room() - reserve() - MORE_W) / TAB_MIN)) : tabs().length);
  const tabMin = () => Math.min(TAB_MIN, Math.max(0, room() - reserve() - MORE_W));
  const start = () => Math.max(0, Math.min(first(), tabs().length - fit()));
  const inView = () => tabs().slice(start(), start() + fit());
  // The shown tab is always scrolled into view (a new tab, a press in the menu, a key).
  effect(() => {
    const i = tabs().findIndex((t) => t.id === shownTab());
    const k = fit();
    const s = untracked(start);
    if (i >= 0 && i < s) first.set(i);
    else if (i >= s + k) first.set(i - k + 1);
  });
  // The wheel over the strip moves it a tab a notch (a touchpad's points add up to one), either axis.
  let wheel = 0;
  const onWheel = (e: any) => {
    const d = Math.abs(e?.delta?.x ?? 0) > Math.abs(e?.delta?.y ?? 0) ? e.delta.x : (e?.delta?.y ?? 0);
    wheel += e?.deltaMode === "lines" ? d : d / 40;
    const n = Math.trunc(wheel);
    wheel -= n;
    if (n) first.set(Math.max(0, Math.min(start() + n, tabs().length - fit())));
  };
  const more = (e: any) =>
    popup(
      overflowMenu(tabs().map((t) => ({ id: t.id, name: tabName(t), kind: t.view ? "view" : t.panes.length > 1 ? "group" : "session" })), shownTab()),
      showTab,
      e,
      { w: MORE_W, h: 24 },
    );
  const unopened = (e: any) =>
    popup(
      closed().map((s) => ({ id: s.name, label: `${s.name} · ${stateWord(stateOf(s.name))}`, icon: "terminal" })),
      openSession,
      e,
      { w: SESSIONS_W, h: 24 },
    );
  /** A group's name being typed (its tab's id). */
  const naming = signal<string | null>(null);
  // A tab dragged: within the strip it lands before the tab under the pointer; over a pane, it joins it (`groups.tsx`).
  const dragged = signal<string | null>(null);
  const over = signal<{ before: string | null } | null>(null);
  const rowX = (pageX: number) => pageX - centre().x - 4;
  const beforeAt = (pageX: number): string | null => {
    const x = rowX(pageX);
    const hit = inView().find((t) => {
      const s = spans()[t.id];
      return s && x < s.x + s.w / 2;
    });
    return hit?.id ?? null;
  };
  const page = (e: any, k: "pageX" | "pageY") => Number(e?.[k] ?? e?.nativeEvent?.[k] ?? 0);
  const inStrip = (y: number) => y < TOP + STRIP;
  const drag = (t: () => DeskTab) => ({
    onMoveShouldSetResponder: (_e: any, g: any) => Math.hypot(g?.dx ?? 0, g?.dy ?? 0) > 6,
    // A file's or a view's tab moves along the strip only: it never joins a pane, so no drop zone shows for it.
    onResponderGrant: () => {
      dragged.set(t().id);
      if (!paneless(t())) startDrag({ tab: t().id });
    },
    onResponderMove: (e: any) => {
      const x = page(e, "pageX");
      const y = page(e, "pageY");
      if (!paneless(t())) dragOver(x, y);
      over.set(inStrip(y) ? { before: beforeAt(x) } : null);
    },
    onResponderRelease: (e: any) => {
      const id = dragged();
      dragged.set(null);
      over.set(null);
      const y = page(e, "pageY");
      if (inStrip(y) || paneless(t())) {
        cancelDrag();
        if (id && inStrip(y)) moveTab(id, beforeAt(page(e, "pageX")));
      } else dropAt(page(e, "pageX"), y);
    },
    onResponderTerminate: () => {
      dragged.set(null);
      over.set(null);
      cancelDrag();
    },
  });
  const newSession = () => {
    draft.set({ folder: untracked(shownFolder) ?? undefined });
    screen.set("new-agent");
  };
  return (
    <View
      testID="tabstrip"
      onLayout={(e: any) => room.set(Math.max(0, Math.round(e?.bounds?.size?.width ?? 0) - 4))}
      onWheel={onWheel}
      style={{ flexDirection: "row", alignItems: "center", width: centre().w, height: STRIP, paddingLeft: 4, overflow: "hidden", backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", height: STRIP - 1, flexShrink: 1, minWidth: 0 }}>
      <Each of={inView()} key={(t: DeskTab) => t.id}>
        {(t: () => DeskTab) => {
          const on = () => shownTab() === t().id;
          const group = () => t().panes.length > 1;
          const sole = () => soleSession(t());
          // A second press within 400 ms on a group renames it in place.
          let last = 0;
          const press = () => {
            const now = Date.now();
            if (now - last < 400 && group()) naming.set(t().id);
            last = now;
            showTab(t().id);
          };
          const drop = () => over() && dragged() !== t().id && over()!.before === t().id;
          return (
            <View
              onPress={press}
              onContextMenu={(e: any) => deskTabMenu(t(), () => naming.set(t().id), e)}
              onLayout={(e: any) => laid(t().id, e?.bounds)}
              accessibilityLabel={`Tab ${tabName(t())}`}
              tooltip={tip(t().view ? [t().view!.title, viewSession()].filter(Boolean).join(" · ") : group() ? t().panes.map(paneName).join(" · ") : undefined)}
              hoverStyle={on() ? undefined : { backgroundColor: ds.tabHover }}
              {...drag(t)}
              // `.ss-tab`: 10 in on the left, 2 on the right (the ✕'s press area ends it), 6 between.
              style={{ height: STRIP - 1, minWidth: tabMin(), maxWidth: TAB_MAX, flexShrink: 1, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 10, paddingRight: 2, borderRightWidth: 1, borderColor: ds.hair, backgroundColor: on() ? palette.bar : "transparent", opacity: dragged() === t().id ? 0.4 : 1, cursor: "pointer" }}
            >
              {on() ? <View style={{ position: "absolute", left: 0, right: 0, top: 0, height: 2, backgroundColor: ds.ind }} /> : null}
              {drop() ? <View style={{ position: "absolute", left: -1, top: 4, bottom: 4, width: 2, borderRadius: 1, backgroundColor: ds.ind }} /> : null}
              {t().view ? (
                <Icon name={iconOf(views().find((v) => v.key === t().view!.key) ?? ({ ext: "" } as any))} size={13} tone="d" />
              ) : (
                // `.ss-tmarks`: a group's marks overlap by 3.
                <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0 }}>
                  {t().panes.map((x, i) => (
                    <View style={{ marginLeft: i ? -3 : 0 }}>
                      {isExt(x) ? <ExtMark pane={x} /> : <TabMark session={x.session} />}
                    </View>
                  ))}
                </View>
              )}
              {naming() === t().id ? (
                <NameField name={tabName(t())} label="The group's name" save={(name) => (renameTab(t().id, name), Promise.resolve(null))} done={() => naming.set(null)} style={{ width: 100, flexShrink: 1, minWidth: 0 }} />
              ) : sole() && renamingSession() === sole() ? (
                <NameField name={sole()!} label="The session's name" save={(name) => renameSession(sole()!, name)} done={() => renamingSession.set(null)} style={{ width: 100, flexShrink: 1, minWidth: 0 }} />
              ) : (
                // Grows in a tab held at its minimum, so the ✕ stays at the right end.
                <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, color: on() ? palette.ink : palette.d, fontSize: 13, fontWeight: on() ? "500" : "400" }}>
                  {tabName(t())}
                </Text>
              )}
              {/* No hover of the tab reaches its children in nsh: the others' ✕ is dimmed, full under the pointer. */}
              <View
                tooltip={tip("Close the tab: what runs in it keeps running")}
                accessibilityLabel={`Close tab ${tabName(t())}`}
                onPress={() => closeDeskTab(t().id)}
                hoverStyle={{ backgroundColor: palette.chip, opacity: 1 }}
                style={{ width: 24, height: 24, borderRadius: 4, alignItems: "center", justifyContent: "center", opacity: on() ? 1 : 0.45, flexShrink: 0, cursor: "pointer" }}
              >
                <Icon name="close" size={11} tone="dd" />
              </View>
            </View>
          );
        }}
      </Each>
      </View>
      {/* The folder's sessions no tab shows: their count, and a menu of them. */}
      {closed().length ? (
        <View
          testID="strip-more"
          tooltip={tip("Sessions of this folder with no tab")}
          accessibilityLabel={`${closed().length} more sessions`}
          onPress={unopened}
          hoverStyle={{ backgroundColor: palette.chip }}
          style={{ height: 24, minWidth: SESSIONS_W - 6, marginLeft: 2, paddingHorizontal: 6, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 3, borderRadius: 4, flexShrink: 0, cursor: "pointer" }}
        >
          <Icon name="terminal" size={12} tone="d" />
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{String(closed().length)}</Text>
        </View>
      ) : null}
      {/* `.ss-tnew`: New session in this folder; a drop past the last tab lands here. */}
      <View
        testID="strip-new"
        tooltip={tip("New session")}
        accessibilityLabel="New session"
        onPress={newSession}
        hoverStyle={{ backgroundColor: palette.chip }}
        style={{ width: 24, height: 24, marginLeft: 2, borderRadius: 4, alignItems: "center", justifyContent: "center", flexShrink: 0, cursor: "pointer", borderLeftWidth: over() && over()!.before === null ? 2 : 0, borderColor: ds.ind }}
      >
        <Icon name="plus" size={13} tone="d" />
      </View>
      {/* Not every tab fits: the count left out, and a menu of them all. */}
      <View style={{ flexGrow: 1 }} />
      {crowded() ? (
        <View
          tooltip={tip("Every tab")}
          accessibilityLabel={`Every tab: ${tabs().length - inView().length} not shown`}
          onPress={more}
          hoverStyle={{ backgroundColor: palette.chip }}
          style={{ width: MORE_W - 4, height: 24, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 3, borderRadius: 4, flexShrink: 0, cursor: "pointer" }}
        >
          <Icon name="chevron-down" size={12} tone="d" />
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{String(tabs().length - inView().length)}</Text>
        </View>
      ) : null}
    </View>
  );
}
