// The top bar (board: `design/ade/ade.dc.html`, the window's first row): the brand over the rail, the mode's
// counts (Agent mode) or the open tabs (IDE mode), previous and next session, Commands, the mode, the screens.
import { cleanup, computed, effect, signal, untracked, Text, View } from "nsh";
import { AgentIcon, Icon, Kbd, Logo, MenuHost, ds, lookName, palette, setLook, type IconName } from "@getorrery/app/ui";
import { call, explain, on, params } from "app/orrery.js";
import { machines, say, screen, views } from "app/state.js";
import { TOP, W, unsavedFiles, viewSession, mode, narrow, queueOpen, railIcons, railOpen, railOpenness, railShownW, railW, setMode, tween } from "./shell.js";
import { chords } from "./keybind.js";
import { waiting as queue } from "./needs.js";
import { UpdateChip } from "./update.js";
import { openChangelog } from "./screens/changelog.js";
import { WinButtons, barInset } from "./winbuttons.js";
import { pause, paused, runAll } from "./pause.js";
import { NameField, popup, shellActs, tabOf, watchMenus } from "./bits.js";
import { draft, sessions } from "./sessions.js";
import { closeOthers, closeRight, closeTab as closeDeskTab, cycleTab, deskTabs, moveTab, renameTab, showTab, shownTab, tabName, type DeskTab } from "./tabs.js";
import { cancelDrag, dragOver, dropAt, startDrag } from "./groups.js";
import { launchers, loadLaunchers } from "./bits.js";
import { overflowMenu, type Entry } from "./menus.js";
import { paneName, paneless } from "./arrange.js";
import { WebMark } from "./web.js";
import { iconOf } from "./pane.js";

/** A square icon button of the bar (`.o-btn--ghost.o-btn--icon`). */
function BarIcon(p: { name: IconName; tip: string; label?: string; onPress?: () => void; disabled?: boolean; tone?: "ac" | "d" | "er" | "at"; w?: number; h?: number }) {
  return (
    <View
      tooltip={p.tip}
      // What a screen reader says, and what a test presses: an icon alone has no words.
      accessibilityLabel={p.label ?? p.tip}
      onPress={() => (p.disabled ? undefined : p.onPress?.())}
      hoverStyle={p.disabled ? undefined : { backgroundColor: palette.chip }}
      style={{ width: p.w ?? 28, height: p.h ?? 28, borderRadius: p.w ? 0 : 5, alignItems: "center", justifyContent: "center", opacity: p.disabled ? 0.4 : 1, cursor: p.disabled ? "default" : "pointer", flexShrink: 0 }}
    >
      <Icon name={p.name} size={15} tone={p.tone ?? "d"} />
    </View>
  );
}

/** Icons only: the round Monogram, and in its place under the pointer or the focus the button that opens the sidebar. */
function LogoToggle(p: { tip: string }) {
  // 0: the logo shows, 1: the button's icon; they cross-fade in 120 ms.
  const k = signal(0);
  let stop = () => undefined as void;
  const to = (v: number) => {
    stop();
    stop = tween(untracked(k), v, 120, k.set);
  };
  cleanup(() => stop());
  return (
    <View
      tooltip={p.tip}
      accessibilityLabel="Open the sidebar"
      onPress={() => railOpen.set(true)}
      onMouseEnter={() => to(1)}
      onMouseLeave={() => to(0)}
      onFocus={() => to(1)}
      onBlur={() => to(0)}
      focusVisibleStyle={{ boxShadow: `0 0 0 3px ${ds.ring}` }}
      style={{ width: 24, height: 24, borderRadius: 5, alignItems: "center", justifyContent: "center", backgroundColor: k() > 0.5 ? palette.chip : undefined, cursor: "pointer", flexShrink: 0 }}
    >
      <View style={{ position: "absolute", left: 0, top: 0, opacity: 1 - k() }}>
        <Logo size={24} />
      </View>
      <View style={{ opacity: k() }}>
        <Icon name="sidebar" size={15} tone="d" />
      </View>
    </View>
  );
}

/** A bordered group of buttons with rules between (`.seg` of the bar): 26 points for the nav, 30 for the screens. */
function Group(p: { children: any; h?: number }) {
  return <View style={{ flexDirection: "row", alignItems: "center", height: p.h ?? 26, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, flexShrink: 0, overflow: "hidden" }}>{p.children}</View>;
}

/** The mode switch; `tight`, its icons alone (the tooltip names each). */
function ModeSeg() {
  const opt = (m: "agent" | "ide", text: string, icon: "layers" | "columns") => (
    <View
      tooltip={squeeze() ? `${text} mode` : undefined}
      accessibilityLabel={`${text} mode`}
      onPress={() => setMode(m)}
      hoverStyle={{ backgroundColor: palette.chip }}
      style={{ height: 24, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 8, borderRadius: 5, backgroundColor: mode() === m ? palette.chip : "transparent", cursor: "pointer" }}
    >
      <Icon name={icon} size={12} tone={mode() === m ? "ac" : "d"} />
      {squeeze() ? null : <Text style={{ fontSize: 12, color: mode() === m ? palette.ink : palette.d }}>{text}</Text>}
    </View>
  );
  return (
    <View style={{ flexDirection: "row", padding: 2, gap: 2, borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, flexShrink: 0 }}>
      {opt("agent", "Agent", "layers")}
      {opt("ide", "IDE", "columns")}
    </View>
  );
}

/** The board's `.ss-tab`: a tab fits its mark, name and ✕, from 96 to 220 points (the name then ends in an ellipsis). */
const TAB_MIN = 96;
/** New session's room after the tabs (24 and its 2 in), and the overflow button's at the strip's end. */
const PLUS_W = 26;
const MORE_W = 44;
/** Under this much bar right of the sidebar, Commands gives its words to the tab strip. */
const tight = computed(() => narrow() || W() - railShownW() < 1000);
/** The bar's width beside the strip, as last measured with every control shown (a start guess: 1280's). */
const besideStrip = signal(787);
/** IDE mode, the tabs at their minimum do not fit beside every control: previous, next, Go to and the words of
 *  Commands and the mode switch give their room to the strip. Measured with them shown only, so it never flickers. */
const squeeze = computed(() => mode() === "ide" && W() - railShownW() - besideStrip() < deskTabs().length * TAB_MIN + PLUS_W);
const compact = () => tight() || squeeze();
const TAB_MAX = 220;

/** A tab's mark (`.ss-mark`): the launcher's when an agent runs in the session, else a terminal's. No state: that is the rail's. */
function TabMark(p: { session: string }) {
  loadLaunchers();
  const s = () => sessions().find((x) => x.name === p.session);
  const l = () => launchers().find((x) => x.id === s()?.run);
  return s()?.run ? (
    <AgentIcon brand={s()!.run!} label={l()?.title ?? s()!.run!} glyph={l()?.glyph ?? s()!.run!.slice(0, 1).toUpperCase()} color={l()?.color ?? undefined} size={14} />
  ) : (
    <View style={{ width: 14, height: 14, borderRadius: 4, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
      <Icon name="terminal" size={10} tone="d" />
    </View>
  );
}

/** A tab's menu (app-drawn, an icon before each item): Rename group (a group's), Close tab, Close others, Close to the right. */
function deskTabMenu(t: DeskTab, rename: () => void, e?: any) {
  const list = deskTabs();
  const i = list.findIndex((x) => x.id === t.id);
  const entries: Entry[] = [
    ...(t.panes.length > 1 ? [{ id: "rename", label: "Rename group", icon: "edit" } as Entry, "sep" as Entry] : []),
    { id: "close", label: "Close tab", icon: "close" },
    { id: "close-others", label: "Close others", icon: "x", disabled: list.length < 2 },
    { id: "close-right", label: "Close to the right", icon: "arrow-right", disabled: i >= list.length - 1 },
  ];
  popup(entries, (id) => {
    if (id === "rename") rename();
    else if (id === "close") closeDeskTab(t.id);
    else if (id === "close-others") closeOthers(t.id);
    else if (id === "close-right") closeRight(t.id);
  }, e);
}

/** IDE mode: what is open, in the bar (the board's `.ss-tabs`): a session, a group, a file; `+` for a new session. */
function TabStrip() {
  // Where each tab lies in its row, and the row's room: nsh says (`onLayout`).
  const spans = signal<Record<string, { x: number; w: number }>>({});
  const room = signal(0);
  const laid = (id: string, b: any) => {
    const s = { x: Math.round(b?.origin?.x ?? 0), w: Math.round(b?.size?.width ?? 0) };
    const was = spans()[id];
    if (!was || was.x !== s.x || was.w !== s.w) spans.update((m) => ({ ...m, [id]: s }));
  };
  // Crowded, the tabs shrink toward their minimum; past it only the tabs that fit are drawn, from `first`, and the
  // overflow button lists them all. Never drawn cut, never under the bar's buttons.
  const first = signal(0);
  const crowded = () => room() > 0 && deskTabs().length * TAB_MIN > room() - PLUS_W;
  const fit = () => (crowded() ? Math.max(1, Math.floor((room() - PLUS_W - MORE_W) / TAB_MIN)) : deskTabs().length);
  const tabMin = () => Math.min(TAB_MIN, Math.max(0, room() - PLUS_W - MORE_W));
  const start = () => Math.max(0, Math.min(first(), deskTabs().length - fit()));
  const inView = () => deskTabs().slice(start(), start() + fit());
  // The shown tab is always scrolled into view (a new tab, a press in the menu, a key).
  effect(() => {
    const i = deskTabs().findIndex((t) => t.id === shownTab());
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
    if (n) first.set(Math.max(0, Math.min(start() + n, deskTabs().length - fit())));
  };
  const more = (e: any) =>
    popup(
      overflowMenu(deskTabs().map((t) => ({ id: t.id, name: tabName(t), kind: t.file ? "file" : t.view ? "view" : t.panes.length > 1 ? "group" : "session" })), shownTab()),
      showTab,
      e,
      { w: MORE_W, h: 24 },
    );
  /** A group's name being typed (its tab's id). */
  const naming = signal<string | null>(null);
  // A tab dragged: within the bar it lands before the tab under the pointer; over a pane, it joins it (`groups.tsx`).
  const dragged = signal<string | null>(null);
  const over = signal<{ before: string | null } | null>(null);
  const rowX = (pageX: number) => pageX - barInset() - railShownW() - 4;
  const beforeAt = (pageX: number): string | null => {
    const x = rowX(pageX);
    const hit = inView().find((t) => {
      const s = spans()[t.id];
      return s && x < s.x + s.w / 2;
    });
    return hit?.id ?? null;
  };
  const page = (e: any, k: "pageX" | "pageY") => Number(e?.[k] ?? e?.nativeEvent?.[k] ?? 0);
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
      over.set(y < TOP ? { before: beforeAt(x) } : null);
    },
    onResponderRelease: (e: any) => {
      const id = dragged();
      dragged.set(null);
      over.set(null);
      const y = page(e, "pageY");
      if (y < TOP || paneless(t())) {
        cancelDrag();
        if (id && y < TOP) moveTab(id, beforeAt(page(e, "pageX")));
      } else dropAt(page(e, "pageX"), y);
    },
    onResponderTerminate: () => {
      dragged.set(null);
      over.set(null);
      cancelDrag();
    },
  });
  const newSession = () => {
    draft.set({});
    screen.set("new-agent");
  };
  return (
    <View
      testID="tabstrip"
      onLayout={(e: any) => {
        const w = Math.round(e?.bounds?.size?.width ?? 0);
        room.set(Math.max(0, w - 4));
        if (!untracked(squeeze)) besideStrip.set(untracked(W) - untracked(railShownW) - w);
      }}
      onWheel={onWheel}
      style={{ flexDirection: "row", alignItems: "center", flexGrow: 1, flexBasis: 0, minWidth: 0, height: TOP - 1, paddingLeft: 4, overflow: "hidden" }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", height: TOP - 1, flexShrink: 1, minWidth: 0 }}>
      <Each of={inView()} key={(t: DeskTab) => t.id}>
        {(t: () => DeskTab) => {
          const on = () => shownTab() === t().id;
          const group = () => t().panes.length > 1;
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
              tooltip={t().file ? t().file!.path : t().view ? [t().view!.title, viewSession()].filter(Boolean).join(" · ") : group() ? t().panes.map(paneName).join(" · ") : undefined}
              hoverStyle={on() ? undefined : { backgroundColor: ds.tabHover }}
              {...drag(t)}
              // `.ss-tab`: 10 in on the left, 2 on the right (the ✕'s press area ends it), 6 between.
              style={{ height: TOP - 1, minWidth: tabMin(), maxWidth: TAB_MAX, flexShrink: 1, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 10, paddingRight: 2, borderRightWidth: 1, borderColor: ds.hair, backgroundColor: on() ? palette.bar : "transparent", opacity: dragged() === t().id ? 0.4 : 1, cursor: "pointer" }}
            >
              {on() ? <View style={{ position: "absolute", left: 0, right: 0, top: 0, height: 2, backgroundColor: ds.ind }} /> : null}
              {drop() ? <View style={{ position: "absolute", left: -1, top: 4, bottom: 4, width: 2, borderRadius: 1, backgroundColor: ds.ind }} /> : null}
              {t().file ? (
                <Icon name="file" size={13} tone="d" />
              ) : t().view ? (
                <Icon name={iconOf(views().find((v) => v.key === t().view!.key) ?? ({ ext: "" } as any))} size={13} tone="d" />
              ) : (
                // `.ss-tmarks`: a group's marks overlap by 3.
                <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0 }}>
                  {t().panes.map((x, i) => (
                    <View style={{ marginLeft: i ? -3 : 0 }}>
                      {x.web !== undefined ? <WebMark /> : <TabMark session={x.session} />}
                    </View>
                  ))}
                </View>
              )}
              {naming() === t().id ? (
                <NameField name={tabName(t())} label="The group's name" save={(name) => (renameTab(t().id, name), Promise.resolve(null))} done={() => naming.set(null)} style={{ width: 100, flexShrink: 1, minWidth: 0 }} />
              ) : (
                // Grows in a tab held at its minimum, so the ✕ stays at the right end.
                <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, color: on() ? palette.ink : palette.d, fontSize: 13, fontWeight: on() ? "500" : "400" }}>
                  {tabName(t())}
                </Text>
              )}
              {t().file && unsavedFiles().includes(t().file!.path) ? (
                <View accessibilityLabel="unsaved" style={{ width: 7, height: 7, borderRadius: 4, backgroundColor: palette.d2, flexShrink: 0 }} />
              ) : null}
              {/* No hover of the tab reaches its children in nsh: the others' ✕ is dimmed, full under the pointer. */}
              <View
                tooltip="Close the tab: what runs in it keeps running"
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
      {/* `.ss-tnew`: New session, after the last tab; a drop past the last tab lands here. */}
      <View
        tooltip="New session"
        accessibilityLabel="New session"
        onPress={newSession}
        hoverStyle={{ backgroundColor: palette.chip }}
        style={{ width: 24, height: 24, marginLeft: 2, borderRadius: 4, alignItems: "center", justifyContent: "center", flexShrink: 0, cursor: "pointer", borderLeftWidth: over() && over()!.before === null ? 2 : 0, borderColor: ds.ind }}
      >
        <Icon name="plus" size={13} tone="d" />
      </View>
      {/* Not every tab fits: the count left out, and a menu of them all (the board draws none; the old ADE only scrolled). */}
      {crowded() ? <View style={{ flexGrow: 1 }} /> : null}
      {crowded() ? (
        <View
          tooltip="Every tab"
          accessibilityLabel={`Every tab: ${deskTabs().length - inView().length} not shown`}
          onPress={more}
          hoverStyle={{ backgroundColor: palette.chip }}
          style={{ width: MORE_W - 4, height: 24, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 3, borderRadius: 4, flexShrink: 0, cursor: "pointer" }}
        >
          <Icon name="chevron-down" size={12} tone="d" />
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{String(deskTabs().length - inView().length)}</Text>
        </View>
      ) : null}
    </View>
  );
}

/** Dark to light and back: shown at once, and written as `[look] theme` (Settings shows the same key). */
function toggleTheme() {
  const next = lookName() === "light" ? "dark" : "light";
  setLook(next);
  call("setting", { key: ["look", "theme"], value: next }).catch((e) => say(`✗ The theme is shown but not saved: ${explain(e)}. Set it again in Settings.`));
}

/** Review's queued comments, as its view says (`setShared("queued", n)`; the host tells the shell). */
const queued = signal(0);
on("view.shared", (s) => {
  if (s?.ext === "review" && s?.key === "queued") queued.set(Number(s.value) || 0);
});
// What it counted before this shell started (a reload): the host kept it.
call<{ ext: string; key: string; value: unknown }[]>("viewShared").then(
  (all) => (all ?? []).forEach((s) => s.ext === "review" && s.key === "queued" && queued.set(Number(s.value) || 0)),
  () => undefined,
);

/** Started with `--dev`: the host says so (`params.dev`). */
const dev = (params as { dev?: unknown }).dev === true;
/** Yes/no only: the bar's button is remounted when it flips, not on every agent paused. */
const anyPaused = computed(() => paused().length > 0);

export function TopBar(p: { run: (command: string) => void; close: (i: number) => void; open: (key: string) => void }) {
  // The board's: the sessions, and those with an agent in them that wait for the person (a session's tab is its name's).
  const waiting = () => sessions().filter((s) => s.run && tabOf(s.name)?.status() === "needs-you").length;
  const away = () => machines().filter((m) => !m.local && m.state !== "connected").length;
  const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  shellActs.close = p.close;
  // The board's: what a press does, then the chord that does the same (none when unbound).
  const railTip = () => `${railOpen() ? "Compact sidebar" : "Open the sidebar"}${chords().sidebar ? ` · ${chords().sidebar.replace(/\b\w/g, (c) => c.toUpperCase())}` : ""}`;
  const step = (by: 1 | -1) => cycleTab(by);
  // Every menu of the shell is drawn here (the kit's `openMenu`), shown over the views.
  watchMenus();
  // The window's title bar: its free area drags the window (a double press maximizes); its controls stay controls.
  return (
    <>
    <View desktop={{ windowDrag: true }} style={{ height: TOP, paddingLeft: barInset(), flexDirection: "row", alignItems: "center", backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
      {/* The brand on one line, as wide as the rail under it (and moving with it); the logo stays at 12 in either
          form. Over the icons-only rail the logo alone, the button that opens the rail in its place under the pointer. */}
      <View style={{ width: railShownW() || undefined, height: TOP - 1, flexDirection: "row", alignItems: "center", gap: 13, paddingLeft: 12, paddingRight: railIcons() ? 0 : 14, borderRightWidth: 1, borderColor: ds.hair, flexShrink: 0, overflow: "hidden" }}>
        {railIcons() ? <LogoToggle tip={railTip()} /> : <Logo size={24} />}
        {/* The wordmark and the chip come in from the logo's right as the rail opens, clipped by the block. */}
        {narrow() || railIcons() ? null : <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8, overflow: "hidden", opacity: Math.max(0, railOpenness() * 1.4 - 0.4) }}>
          <Logo wordmark={16} />
          {params.version ? (
            // `--dev` (the host's `dev` param): the board's DEV after the version, on the chip tinted attention.
            <View tooltip={`What's new in v${params.version}`} accessibilityLabel="What's new" onPress={() => openChangelog("all")} hoverStyle={{ borderColor: palette.d }} style={{ height: 17, flexDirection: "row", alignItems: "center", gap: 5, paddingHorizontal: 7, borderRadius: 9, borderWidth: 1, borderColor: dev ? palette.at + "6b" : ds.hair2, backgroundColor: dev ? palette.at + "1f" : undefined, cursor: "pointer", flexShrink: 0 }}>
              <Text style={{ fontFamily: ds.mono, fontSize: 12, fontWeight: "500", color: palette.d2 }}>{`v${params.version}`}</Text>
              {dev ? <View style={{ width: 1, height: 9, backgroundColor: palette.at + "80" }} /> : null}
              {dev ? <Text style={{ fontFamily: ds.mono, fontSize: 11, fontWeight: "600", color: palette.at }}>DEV</Text> : null}
            </View>
          ) : null}
        </View>}
        {narrow() ? null : <BarIcon name="sidebar" label="Sidebar" tip={railTip()} onPress={() => railOpen.update((v) => !v)} />}
      </View>

      {mode() === "ide" ? (
        <TabStrip />
      ) : (
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 14, paddingRight: 0, overflow: "hidden" }}>
          <Icon name="layers" size={15} tone="d" />
          <View style={{ height: 17, paddingHorizontal: 6, borderRadius: 4, borderWidth: 1, borderColor: palette.pri + "73", justifyContent: "center", flexShrink: 0 }}>
            <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.ac }}>Agent mode</Text>
          </View>
          {/* Out of room, the line ends in an ellipsis (the board's `text-overflow`). */}
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 13, color: palette.d }}>
            {plural(sessions().length, "session")}
            <Text style={{ color: palette.dd }}>{" · "}</Text>
            <Text style={{ color: waiting() ? palette.at : palette.d }}>{`${waiting()} need you`}</Text>
          </Text>
        </View>
      )}

      {/* Previous and next session, then Commands. */}
      <View style={{ flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 12, flexShrink: 0 }}>
        {/* Squeezed, the tabs get their room: previous, next and Go to stay on their keys and in Commands. */}
        {squeeze() ? null : (
          <Group>
            <BarIcon name="chevron-left" tip="Previous session" w={27} h={24} disabled={deskTabs().length < 2} onPress={() => step(-1)} />
            <View style={{ width: 1, height: 24, backgroundColor: ds.hair }} />
            <BarIcon name="chevron-right" tip="Next session" w={27} h={24} disabled={deskTabs().length < 2} onPress={() => step(1)} />
          </Group>
        )}
        <View
          tooltip="Commands"
          accessibilityLabel="Commands"
          onPress={() => p.run("commands")}
          hoverStyle={{ borderColor: ds.hair2 }}
          style={{ height: 26, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 8, paddingRight: 6, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, cursor: "pointer", flexShrink: 0 }}
        >
          <Icon name="search" size={13} tone="d" />
          {/* The tabs come first: with little room beside a wide sidebar, Commands is its icon (the tooltip names it). */}
          {compact() ? null : <Text style={{ fontSize: 13, color: palette.d }}>Commands</Text>}
          {compact() ? null : <Kbd k={`${params.leader} :`} />}
        </View>
      </View>

      <View style={{ height: TOP - 1, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 12, borderLeftWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <UpdateChip open={openChangelog} />
        <ModeSeg />
        {/* Review's queue (the board's Feedback): shown while comments wait to be sent; a press opens Review. */}
        {queued() ? (
          <View
            tooltip={`Feedback: ${plural(queued(), "comment")} queued for your agents`}
            accessibilityLabel="Feedback"
            onPress={() => p.open("review:review")}
            hoverStyle={{ borderColor: ds.hair2 }}
            style={{ height: 26, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, cursor: "pointer", flexShrink: 0 }}
          >
            <Icon name="feedback" size={14} tone="ac" />
            <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{String(queued())}</Text>
          </View>
        ) : null}
        {/* The Needs-you queue: every agent that waits for the person. */}
        <View style={{ flexShrink: 0 }}>
          <BarIcon name="bell" label="Needs you" tip={queue().length ? `${plural(queue().length, "agent")} waiting for you` : "No agent is waiting for you"} tone={waiting() ? "at" : "d"} onPress={() => queueOpen.update((v) => !v)} />
          {queue().length ? <View style={{ position: "absolute", right: 4, top: 4, width: 7, height: 7, borderRadius: 4, backgroundColor: waiting() ? palette.at : palette.ok }} /> : null}
        </View>
        <Group h={30}>
          {/* Pause every running agent; while this window keeps what it paused, Run all opens them again. */}
          {anyPaused() ? (
            <BarIcon name="play" label="Run all" tip={`Run all agents: open the ${paused().length} paused again`} tone="ac" w={33} onPress={() => void runAll()} />
          ) : (
            <BarIcon name="pause" label="Pause all" tip="Pause all agents" w={33} onPress={pause} />
          )}
          <View style={{ width: 1, height: 28, backgroundColor: ds.hair }} />
          <BarIcon name={lookName() === "light" ? "moon" : "sun"} label="Theme" tip={lookName() === "light" ? "Dark theme" : "Light theme"} w={33} onPress={toggleTheme} />
          <View style={{ width: 1, height: 28, backgroundColor: ds.hair }} />
          <BarIcon name="machines" label="Machines" tip={away() ? `Machines: ${away()} not connected` : "Machines"} tone={away() ? "er" : "d"} w={33} onPress={() => p.run("machines")} />
          <View style={{ width: 1, height: 28, backgroundColor: ds.hair }} />
          <BarIcon name="extensions" tip="Add-ons" w={33} onPress={() => p.run("extensions")} />
          <View style={{ width: 1, height: 28, backgroundColor: ds.hair }} />
          <BarIcon name="settings" tip="Settings" w={33} onPress={() => p.run("settings")} />
        </Group>
      </View>
      <WinButtons run={p.run} />
    </View>
    <MenuHost />
    </>
  );
}
