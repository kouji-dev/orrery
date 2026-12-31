// The top bar (board: `design/ade/ade.dc.html`, the window's first row): the brand over the rail, the mode's
// counts (Agent mode) or the open tabs (IDE mode), previous and next session, Go to, the mode, the screens.
import { cleanup, computed, effect, signal, untracked, Text, View } from "nsh";
import { Icon, IconButton, Logo, MenuHost, deskTab, deskTabLine, ds, focusRing, fs, keyText, lookName, palette, radius, setLook, type IconName, tip } from "@getorrery/app/ui";
import { StateMark } from "app/catalog/state-mark.js";
import { call, explain, on, params } from "app/orrery.js";
import { machines, say } from "app/state.js";
import { TOP, W, mode, narrow, queueOpen, railIcons, railOpen, railOpenness, railShownW, railW, setMode, tween } from "./shell.js";
import { chords } from "./keybind.js";
import { waiting as queue } from "./needs.js";
import { UpdateChip } from "./update.js";
import { openChangelog } from "./screens/changelog.js";
import { WinButtons, barInset } from "./winbuttons.js";
import { markOf, popup, shellActs, tabOf, watchMenus } from "./bits.js";
import { drawnFolders, sessions, sessionsIn } from "./sessions.js";
import { closeFolder, cycleTab, folderTabs, openFolders, placeOf, showFolder, shownFolder } from "./tabs.js";
import { Plate, folderMenuOf, placeIcon, smallTip } from "./rail.js";
import { MORE_W, PIN_W, TAB_W, pinnedDrawn, stripFit } from "./pins.js";
import { strongest } from "./spawn.js";
import { overflowMenu } from "./menus.js";
import { olderWaits, restartNow } from "./heal.js";
import { olderChip } from "./heal-lines.js";
import { CommentsButton } from "./comments.js";

/** A square icon button of the bar (`.o-btn--ghost.o-btn--icon`). */
function BarIcon(p: { name: IconName; tip: string; label?: string; onPress?: () => void; disabled?: boolean; tone?: "ac" | "d" | "er" | "at"; w?: number; h?: number }) {
  return (
    <View
      tooltip={tip(p.tip)}
      // What a screen reader says, and what a test presses: an icon alone has no words.
      accessibilityLabel={p.label ?? p.tip}
      onPress={() => (p.disabled ? undefined : p.onPress?.())}
      hoverStyle={p.disabled ? undefined : { backgroundColor: palette.chip }}
      focusVisibleStyle={focusRing()}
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
      tooltip={tip(p.tip)}
      accessibilityLabel="Open the sidebar"
      onPress={() => railOpen.set(true)}
      onMouseEnter={() => to(1)}
      onMouseLeave={() => to(0)}
      onFocus={() => to(1)}
      onBlur={() => to(0)}
      focusVisibleStyle={focusRing()}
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
      tooltip={tip(squeeze() ? `${text} mode` : undefined)}
      accessibilityLabel={`${text} mode`}
      onPress={() => setMode(m)}
      hoverStyle={{ backgroundColor: palette.chip }}
      focusVisibleStyle={focusRing()}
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

// A folder tab is at least `TAB_W` (96 points); past that it takes the width its name needs, and only shrinks
// (ellipsis) when the tabs do not fit. The sizes and what fits are `pins.ts`'s.
/** Under this much bar right of the sidebar, the restart chip keeps its button and drops its words (the tooltip keeps them). */
const tight = computed(() => narrow() || W() - railShownW() < 1000);
/** The bar's width beside the strip, as last measured with every control shown (a start guess: 1280's, 787, less the Commands box it no longer has). */
const besideStrip = signal(637);
/** IDE mode, the tabs at their minimum do not fit beside every control: previous, next, Go to and the mode switch's words
 *  give their room to the strip. Measured with them shown only, so it never flickers. */
const squeeze = computed(() => mode() === "ide" && W() - railShownW() - besideStrip() < openFolders().length * TAB_W);

/** A folder's mark (`.ss-ftab`'s dot): its sessions' strongest, done and exited included (UX A7); stopped shows none. */
const folderRun = (name: string) => strongest(sessionsIn(name).map((s) => markOf(s.name)));

/**
 * The open folders, in the bar (decision 0179, the board's `proposal-folder-tabs`): a press brings one in front, ✕ closes
 * its tab only. Pinned folders come first and have a pin where the ✕ is: no press closes them. Crowded, they are small
 * (the plate and the pin) and stay, and the others scroll in what is left.
 */
function FolderStrip() {
  const room = signal(0);
  // Crowded, the tabs shrink toward their minimum; past it only the folders that fit are drawn (`stripFit`): the pinned
  // ones small, the others from `first`, and the overflow button lists them all.
  const first = signal(0);
  const list = () => openFolders();
  // The bar's order, split once per change: the pinned names, and the two groups in it.
  const parts = computed(() => {
    const pins = new Set(drawnFolders().filter((f) => f.pinned).map((f) => f.name));
    const open = list();
    return { pins, pinned: open.filter((f) => pins.has(f)), rest: open.filter((f) => !pins.has(f)) };
  });
  const fit = computed(() => stripFit(room(), parts().pinned.length, parts().rest.length, first()));
  const crowded = () => fit().crowded;
  const inView = computed(() => [...pinnedDrawn(parts().pinned, fit().pinned, shownFolder()), ...parts().rest.slice(fit().start, fit().start + fit().rest)]);
  // What one of the others has at least: the room the small pinned tabs and the overflow button leave.
  const tabMin = () => Math.min(TAB_W, Math.max(0, room() - MORE_W - (crowded() ? fit().pinned * PIN_W : 0)));
  // The folder in front is always scrolled into view (a pinned one is always drawn: `pinnedDrawn`). Not tracked on
  // `first`: the wheel may scroll it away.
  effect(() => {
    const i = parts().rest.indexOf(shownFolder() ?? "");
    room();
    const { rest: k, start: s } = untracked(fit);
    if (i >= 0 && i < s) first.set(i);
    else if (i >= s + k) first.set(i - k + 1);
  });
  let wheel = 0;
  const onWheel = (e: any) => {
    const d = Math.abs(e?.delta?.x ?? 0) > Math.abs(e?.delta?.y ?? 0) ? e.delta.x : (e?.delta?.y ?? 0);
    wheel += e?.deltaMode === "lines" ? d : d / 40;
    const n = Math.trunc(wheel);
    wheel -= n;
    if (n) first.set(Math.max(0, Math.min(fit().start + n, parts().rest.length - fit().rest)));
  };
  const more = (e: any) => popup(overflowMenu(list().map((f) => ({ id: f, name: f, kind: parts().pins.has(f) ? ("pinned" as const) : ("folder" as const), icon: placeIcon(f) })), shownFolder()), showFolder, e, { w: MORE_W, h: 24 });
  return (
    <View
      testID="folderstrip"
      onLayout={(e: any) => {
        const w = Math.round(e?.bounds?.size?.width ?? 0);
        room.set(Math.max(0, w - 4));
        if (!untracked(squeeze)) besideStrip.set(untracked(W) - untracked(railShownW) - w);
      }}
      onWheel={onWheel}
      style={{ flexDirection: "row", alignItems: "center", flexGrow: 1, flexBasis: 0, minWidth: 0, height: TOP - 1, paddingLeft: 4, overflow: "hidden" }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", height: TOP - 1, flexShrink: 1, minWidth: 0 }}>
      <Each of={inView()} key={(f: string) => f}>
        {(f: () => string) => {
          const on = () => shownFolder() === f();
          const run = () => folderRun(f());
          // A place's: what its page says of itself (its badge), or nothing.
          const count = () => (placeIcon(f()) ? (placeOf(f())?.page?.badge ?? "") : String(sessionsIn(f()).length));
          const pin = () => parts().pins.has(f());
          // Pinned in a crowded bar: `PIN_W` wide, the sidebar's plate (its initial, its sessions' state) and the pin.
          const small = () => pin() && crowded();
          return (
            <View
              testID={`folder-tab:${f()}`}
              onPress={() => showFolder(f())}
              onContextMenu={(e: any) => folderMenuOf(f(), e)}
              // A pin is a shape only: said in words for a screen reader.
              accessibilityLabel={`Folder ${f()}${placeIcon(f()) ? ", extension" : ""}${pin() ? ", pinned" : ""}`}
              tooltip={tip(small() ? smallTip(f()) : undefined)}
              hoverStyle={deskTab(on()).hoverStyle}
              focusVisibleStyle={focusRing()}
              style={{
                ...deskTab(on()).style,
                height: TOP - 1,
                flexDirection: "row",
                alignItems: "center",
                borderRightWidth: 1,
                borderColor: ds.hair,
                cursor: "pointer",
                ...(small()
                  ? { width: PIN_W, flexShrink: 0, justifyContent: "center", gap: 4 }
                  : { minWidth: tabMin(), flexShrink: 1, gap: 6, paddingLeft: 10, paddingRight: 2 }),
              }}
            >
              {on() ? deskTabLine() : null}
              {small() ? <Plate name={f()} at={-5} /> : <Icon name={placeIcon(f()) ?? "folder"} size={13} tone={on() ? "ac" : "d"} />}
              {small() ? null : <Text tooltip={tip(f())} style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, color: on() ? palette.ink : palette.d, fontSize: 13, fontWeight: on() ? "500" : "400" }}>{f()}</Text>}
              {small() ? null : <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d2, flexShrink: 0 }}>{count()}</Text>}
              {/* The strongest state of its sessions, the window's one mark (UX C7): none while all are stopped. Small, the plate has it. */}
              {small() ? null : <StateMark state={run} />}
              {/* Pinned: the pin where the ✕ is, in the ✕'s 24-point box, so the tab is as wide either way. Not a
                  button: a slip on it would move the tab back. Unpin is in the tab's menu. */}
              {small() ? (
                <Icon name="pin" size={12} tone="d" />
              ) : pin() ? (
                <View tooltip={tip("Pinned · right-click to unpin")} style={{ width: 24, height: 24, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
                  <Icon name="pin" size={12} tone="d" />
                </View>
              ) : (
                <IconButton icon="close" size="sm" dim={!on()} title={placeIcon(f()) ? "Close · the folder stays" : "Close · the folder and its sessions stay"} label={`Close folder ${f()}`} onPress={() => closeFolder(f())} />
              )}
            </View>
          );
        }}
      </Each>
      </View>
      {crowded() ? <View style={{ flexGrow: 1 }} /> : null}
      {crowded() ? (
        <View
          tooltip={tip("Every folder")}
          accessibilityLabel={`Every folder: ${list().length - inView().length} not shown`}
          onPress={more}
          hoverStyle={{ backgroundColor: palette.chip }}
          focusVisibleStyle={focusRing()}
          style={{ width: MORE_W - 4, height: 24, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 3, borderRadius: 4, flexShrink: 0, cursor: "pointer" }}
        >
          <Icon name="chevron-down" size={12} tone="d" />
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{String(list().length - inView().length)}</Text>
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

/** What a Review from before Comments still holds (`setShared("queued", n)`; the host tells the shell). */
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
            <View tooltip={tip(`What's new in v${params.version}`)} accessibilityLabel="What's new" onPress={() => openChangelog("all")} hoverStyle={{ borderColor: palette.d }} focusVisibleStyle={focusRing()}style={{ height: 17, flexDirection: "row", alignItems: "center", gap: 5, paddingHorizontal: 7, borderRadius: radius.pill, borderWidth: 1, borderColor: dev ? palette.at + "6b" : ds.hair2, backgroundColor: dev ? palette.at + "1f" : undefined, cursor: "pointer", flexShrink: 0 }}>
              <Text style={{ fontFamily: ds.mono, fontSize: 12, fontWeight: "500", color: palette.d2 }}>{`v${params.version}`}</Text>
              {dev ? <View style={{ width: 1, height: 9, backgroundColor: palette.at + "80" }} /> : null}
              {dev ? <Text style={{ fontFamily: ds.mono, fontSize: 11, fontWeight: "600", color: palette.at }}>DEV</Text> : null}
            </View>
          ) : null}
        </View>}
        {narrow() ? null : <BarIcon name="sidebar" label="Sidebar" tip={railTip()} onPress={() => railOpen.update((v) => !v)} />}
      </View>

      {mode() === "ide" ? (
        <FolderStrip />
      ) : (
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 14, paddingRight: 0, overflow: "hidden" }}>
          <Icon name="layers" size={15} tone="d" />
          <View style={{ height: 17, paddingHorizontal: 6, borderRadius: 4, borderWidth: 1, borderColor: palette.pri + "73", justifyContent: "center", flexShrink: 0 }}>
            <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.ac }}>Agent mode</Text>
          </View>
          {/* Out of room, the line ends in an ellipsis (the board's `text-overflow`). */}
          <Text tooltip={tip(`${plural(sessions().length, "session")} · ${waiting()} need you`)} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 13, color: palette.d }}>
            {plural(sessions().length, "session")}
            <Text style={{ color: palette.d }}>{" · "}</Text>
            <Text style={{ color: waiting() ? palette.at : palette.d }}>{`${waiting()} need you`}</Text>
          </Text>
        </View>
      )}

      {/* Previous and next session, and Go to. */}
      <View style={{ flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 12, flexShrink: 0 }}>
        {/* Squeezed, the tabs get their room: previous, next and Go to stay on their keys and in Commands. */}
        {squeeze() ? null : (
          <Group>
            <BarIcon name="chevron-left" tip="Previous session" w={27} h={24} disabled={folderTabs(shownFolder()).length < 2} onPress={() => step(-1)} />
            <View style={{ width: 1, height: 24, backgroundColor: ds.hair }} />
            <BarIcon name="chevron-right" tip="Next session" w={27} h={24} disabled={folderTabs(shownFolder()).length < 2} onPress={() => step(1)} />
            <View style={{ width: 1, height: 24, backgroundColor: ds.hair }} />
            {/* Go to (UX A26): a session, a folder, a view, a command or a file, by name; its chord in the tooltip. */}
            <BarIcon name="enter" label="Go to" tip={`Go to a session, a folder or a file · ${chords().goto ? keyText(chords().goto) : `${params.leader} f`}`} w={27} h={24} onPress={() => p.run("goto")} />
          </Group>
        )}
      </View>

      <View style={{ height: TOP - 1, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 12, borderLeftWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <UpdateChip open={openChangelog} />
        {/* The service is an older build (decision 0180): said while it holds, not once; a press restarts it now. */}
        {olderWaits() !== null ? (
          <View
            tooltip={tip(`${olderChip(olderWaits() ?? 0)}: Orrery's background service is older than the app. Restart now replaces it; running sessions start again, continued where their agent can.`)}
            accessibilityLabel="Restart now"
            onPress={restartNow}
            hoverStyle={{ borderColor: ds.hair2 }}
            focusVisibleStyle={focusRing()}
            style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 9, borderRadius: 5, borderWidth: 1, borderColor: palette.at + "73", backgroundColor: palette.bar, cursor: "pointer", flexShrink: 0 }}
          >
            <Icon name="alert" size={13} tone="at" />
            {/* Out of room (`tight`), the words are the tooltip's only: Restart now stays. */}
            {tight() ? null : <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.ink }}>{olderChip(olderWaits() ?? 0)}</Text>}
            <Text style={{ numberOfLines: 1, fontSize: 12, fontWeight: "500", color: palette.ac }}>Restart now</Text>
          </View>
        ) : null}
        <ModeSeg />
        {/* Every session's comments, while one is open. */}
        <CommentsButton bar />
        {/* An older Review keeps its own list: its button stays while that holds something; a press opens Review. */}
        {queued() ? (
          <View
            tooltip={tip(`Review holds ${queued()} more: open Review`)}
            accessibilityLabel="Review queue"
            onPress={() => p.open("review:review")}
            hoverStyle={{ borderColor: ds.hair2 }}
            focusVisibleStyle={focusRing()}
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
        {/* Stopping every agent is in Commands (`pause`, `run-all`): one press here stopped them all. */}
        <Group h={30}>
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
