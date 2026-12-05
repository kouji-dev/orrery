// The top bar (board: `design/ade/ade.dc.html`, the window's first row): the brand over the rail, the mode's
// counts (Agent mode) or the open tabs (IDE mode), previous and next session, Commands, the mode, the screens.
import { computed, signal, Text, View } from "nsh";
import { Icon, Kbd, ds, lookName, palette, setLook, type IconName } from "@getorrery/app/ui";
import { call, explain, on, params } from "app/orrery.js";
import { active, alive, machines, say, tabs, type Tab as AgentTab } from "app/state.js";
import { TOP, W, mode, narrow, queueOpen, railOpen, railW, setMode } from "./shell.js";
import { waiting as queue } from "./needs.js";
import { UpdateChip } from "./update.js";
import { pause, paused, runAll } from "./pause.js";
import { closeTab } from "app/panels.js";
import { renameAgent, renaming } from "app/panels.js";
import { NameField, renameDone, renameIn } from "./bits.js";
import { Dot, popup, projects, question, saved, sameFolder, shellActs } from "./bits.js";
import { agents as count, closeAsks, closeSet, move, tabMenu } from "./menus.js";

/** A tab's menu (IDE mode): Close, Close others, Close to the right (one question for every working agent), Move. */
function tabMenuOf(tab: AgentTab, close: (i: number) => void, e?: any) {
  const at = tabs().indexOf(tab);
  if (at < 0) return;
  popup(
    tabMenu(at, tabs().length),
    (id) => {
      // The list may have changed while the menu was open: the tab is found again.
      const i = tabs().indexOf(tab);
      if (i < 0) return;
      if (id === "close") return close(i);
      if (id === "move-left" || id === "move-right") {
        const m = move(tabs(), active(), i, id === "move-left" ? -1 : 1);
        if (m) {
          tabs.set(m.list);
          active.set(m.active);
        }
        return;
      }
      const going = closeSet(tabs().length, i, id === "close-right" ? "right" : "others").map((k) => tabs()[k]);
      // Last first, each found again: a view's tab goes at once, an agent's once its node has closed it.
      const shut = () => going.forEach((t) => tabs().indexOf(t) >= 0 && closeTab(tabs().indexOf(t), false));
      const working = going.filter((t) => closeAsks(t.kind, t.status())).length;
      if (!working) return shut();
      question.set({
        title: `Stop ${count(working)}?`,
        text: `${working === 1 ? "One is" : `${working} are`} still working. Stopping ends ${working === 1 ? "its" : "their"} session; the other tabs close too.`,
        yes: "Stop and close",
        act: shut,
      });
    },
    e,
  );
}

/** The brand's mark: the orbit and its planet, drawn with views (no image in the shell). */
function Mark(p: { size?: number }) {
  const s = p.size ?? 24;
  return (
    <View style={{ width: s, height: s, flexShrink: 0 }}>
      <View style={{ position: "absolute", left: 1, top: 1, width: s - 2, height: s - 2, borderRadius: (s - 2) / 2, borderWidth: 2, borderColor: palette.ac }} />
      <View style={{ position: "absolute", left: s - 8, top: 2, width: 6, height: 6, borderRadius: 3, backgroundColor: palette.ink }} />
    </View>
  );
}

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

/** A bordered group of buttons with rules between (`.seg` of the bar): 26 points for the nav, 30 for the screens. */
function Group(p: { children: any; h?: number }) {
  return <View style={{ flexDirection: "row", alignItems: "center", height: p.h ?? 26, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, flexShrink: 0, overflow: "hidden" }}>{p.children}</View>;
}

function ModeSeg() {
  const opt = (m: "agent" | "ide", text: string, icon: "layers" | "columns") => (
    <View
      onPress={() => setMode(m)}
      hoverStyle={{ backgroundColor: palette.chip }}
      style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 8, borderRadius: 5, backgroundColor: mode() === m ? palette.chip : "transparent", cursor: "pointer" }}
    >
      <Icon name={icon} size={12} tone={mode() === m ? "ac" : "d"} />
      <Text style={{ fontSize: 12, color: mode() === m ? palette.ink : palette.d }}>{text}</Text>
    </View>
  );
  return (
    <View style={{ flexDirection: "row", padding: 2, gap: 2, borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, flexShrink: 0 }}>
      {opt("agent", "Agent", "layers")}
      {opt("ide", "IDE", "columns")}
    </View>
  );
}

/** IDE mode: the open tabs, in the bar (the board's). */
function TabStrip(p: { close: (i: number) => void }) {
  // The strip's room, to the bar's own controls on its right (their widths are fixed; shortcut: an estimate, since
  // nsh reports no layout: measure it when it does). A tab is as wide as an even share, from 120 to 220 points.
  const room = () => Math.max(120, W() - railW() - (narrow() ? 540 : 710));
  const tabW = () => Math.max(120, Math.min(220, Math.floor(room() / Math.max(1, tabs().length))));
  // More tabs than fit: the row slides so the shown tab is always whole.
  const slide = () => Math.max(0, (active() + 1) * tabW() - room());
  return (
    <View style={{ flexDirection: "row", flexGrow: 1, flexBasis: 0, minWidth: 0, height: TOP - 1, overflow: "hidden" }}>
      <View style={{ flexDirection: "row", height: TOP - 1, marginLeft: -slide(), flexShrink: 0 }}>
      <Each of={tabs()} key={(t: AgentTab) => t.id}>
        {(t: () => AgentTab, i: () => number) => {
          const on = () => active() === i();
          // A second press within 400 ms on an agent's tab renames it in place.
          let last = 0;
          const press = () => {
            const now = Date.now();
            if (now - last < 400 && t().kind !== "view") {
              renameIn.set("tab");
              renaming.set(t());
            }
            last = now;
            active.set(i());
          };
          return (
            <View
              onPress={press}
              onContextMenu={(e: any) => tabMenuOf(t(), p.close, e)}
              hoverStyle={on() ? undefined : { backgroundColor: ds.tabHover }}
              style={{ height: TOP - 1, width: tabW(), flexShrink: 0, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 13, borderRightWidth: 1, borderColor: ds.hair, backgroundColor: on() ? palette.bar : "transparent", cursor: "pointer" }}
            >
              {on() ? <View style={{ position: "absolute", left: 0, right: 0, top: 0, height: 2, backgroundColor: ds.ind }} /> : null}
              {t().kind === "view" ? <Icon name="panel" size={12} tone="d" /> : <Dot status={t().status()} size={7} />}
              {renaming()?.id === t().id && (renameIn() === "tab" || !railW()) ? (
                <NameField name={t().name} label="The agent's name" save={(name) => renameAgent(t(), name)} done={renameDone} style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }} />
              ) : (
                <Text style={{ numberOfLines: 1, flexShrink: 1, color: on() ? palette.ink : palette.d, fontSize: 14 }}>
                  {t().name}
                </Text>
              )}
              <View tooltip={t().kind === "agent" ? "Stop" : "Close"} onPress={() => p.close(i())} hoverStyle={{ backgroundColor: palette.chip }} style={{ width: 17, height: 17, borderRadius: 3, alignItems: "center", justifyContent: "center", cursor: "pointer" }}>
                <Icon name="close" size={11} tone="dd" />
              </View>
            </View>
          );
        }}
      </Each>
      </View>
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
  const agents = () => tabs().filter((t) => t.kind !== "view");
  const closedSaved = () => saved().filter((a) => !agents().some((t) => sameFolder(t.cwd, a.folder)));
  const waiting = () => agents().filter((t) => t.status() === "needs-you").length;
  const running = () => agents().filter((t) => alive(t.status())).length;
  const away = () => machines().filter((m) => !m.local && m.state !== "connected").length;
  const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  shellActs.close = p.close;
  const step = (by: number) => active.update((i) => (tabs().length ? (i + by + tabs().length) % tabs().length : 0));
  return (
    <View style={{ height: TOP, flexDirection: "row", alignItems: "center", backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
      {/* The brand, as wide as the rail under it. */}
      <View style={{ width: railW() || undefined, height: TOP - 1, flexDirection: "row", alignItems: "center", gap: 11, paddingHorizontal: 14, borderRightWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <Mark />
        {narrow() ? null : <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
            <Text style={{ fontSize: 16, fontWeight: "600", color: palette.ink }}>orrery</Text>
            {params.version ? (
              // `--dev` (the host's `dev` param): the board's DEV after the version, on the chip tinted attention.
              <View style={{ height: 17, flexDirection: "row", alignItems: "center", gap: 5, paddingHorizontal: 7, borderRadius: 9, borderWidth: 1, borderColor: dev ? palette.at + "6b" : ds.hair2, backgroundColor: dev ? palette.at + "1f" : undefined }}>
                <Text style={{ fontFamily: ds.mono, fontSize: 12, fontWeight: "500", color: palette.d2 }}>{`v${params.version}`}</Text>
                {dev ? <View style={{ width: 1, height: 9, backgroundColor: palette.at + "80" }} /> : null}
                {dev ? <Text style={{ fontFamily: ds.mono, fontSize: 10.5, fontWeight: "600", color: palette.at }}>DEV</Text> : null}
              </View>
            ) : null}
          </View>
          <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{`${plural(projects().length, "project")} · ${plural(agents().length + closedSaved().length, "agent")}`}</Text>
        </View>}
        {narrow() ? null : <BarIcon name="sidebar" label="Sidebar" tip={railOpen() ? "Hide the sidebar" : "Show the sidebar"} onPress={() => railOpen.update((v) => !v)} />}
      </View>

      {mode() === "ide" ? (
        <TabStrip close={p.close} />
      ) : (
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 14, overflow: "hidden" }}>
          <Icon name="layers" size={15} tone="d" />
          <View style={{ height: 17, paddingHorizontal: 6, borderRadius: 4, borderWidth: 1, borderColor: palette.pri + "73", justifyContent: "center", flexShrink: 0 }}>
            <Text style={{ fontFamily: ds.mono, fontSize: 10.5, color: palette.ac }}>Agent mode</Text>
          </View>
          <Text style={{ numberOfLines: 1, flexShrink: 1, fontFamily: ds.mono, fontSize: 13, color: palette.d }}>
            {`${plural(running(), "agent")} running`}
            <Text style={{ color: palette.dd }}>{" · "}</Text>
            <Text style={{ color: waiting() ? palette.at : palette.d }}>{`${waiting()} need you`}</Text>
          </Text>
        </View>
      )}

      {/* Previous and next session, then Commands. */}
      <View style={{ flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 12, flexShrink: 0 }}>
        <Group>
          <BarIcon name="chevron-left" tip="Previous session" w={27} h={24} disabled={tabs().length < 2} onPress={() => step(-1)} />
          <View style={{ width: 1, height: 24, backgroundColor: ds.hair }} />
          <BarIcon name="chevron-right" tip="Next session" w={27} h={24} disabled={tabs().length < 2} onPress={() => step(1)} />
        </Group>
        <Group>
          <BarIcon name="file" label="Go to" tip="Go to a file, an agent, a view or a command" w={27} h={24} onPress={() => p.run("goto")} />
        </Group>
        <View
          tooltip="Commands"
          onPress={() => p.run("commands")}
          hoverStyle={{ borderColor: ds.hair2 }}
          style={{ height: 26, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 8, paddingRight: 6, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, cursor: "pointer", flexShrink: 0 }}
        >
          <Icon name="search" size={13} tone="d" />
          {narrow() ? null : <Text style={{ fontSize: 13, color: palette.d }}>Commands</Text>}
          <Kbd k={`${params.leader} :`} />
        </View>
      </View>

      <View style={{ height: TOP - 1, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 12, borderLeftWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <UpdateChip />
        <ModeSeg />
        {/* Review's queue (the board's Feedback): shown while comments wait to be sent; a press opens Review. */}
        {queued() ? (
          <View
            tooltip={`Feedback: ${plural(queued(), "comment")} queued for your agents`}
            accessibilityLabel="Feedback"
            onPress={() => p.open("review:review")}
            hoverStyle={{ borderColor: ds.hair2 }}
            style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, cursor: "pointer", flexShrink: 0 }}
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
    </View>
  );
}
