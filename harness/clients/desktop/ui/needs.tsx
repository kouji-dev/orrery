// The Needs-you queue (board: `design/ade/ade.dc.html#needs-you`): every agent that waits for the person, the
// longest wait last, under the top bar's bell. A press goes to that agent: the answer is given in its own tab.
import { cleanup, effect, keymap, signal, Text, untracked, View } from "nsh";
import { Icon, Scroll, ds, palette } from "@getorrery/app/ui";
import { active, base, tabs, type Tab } from "app/state.js";
import { TOP, W, overlay, queueOpen } from "./shell.js";
import { Dot, copyPath, popup, shellActs } from "./bits.js";
import { type Entry } from "./menus.js";

/** A row's "more": go to the agent, copy its folder, stop it (Stop asks first when it works). */
const MORE: Entry[] = [
  { id: "goto", label: "Go to", icon: "arrow-right" },
  { id: "copy", label: "Copy folder path", icon: "copy" },
  "sep",
  { id: "stop", label: "Stop", icon: "stop" },
];
function moreOf(tab: Tab, e?: any) {
  popup(
    MORE,
    (id) => {
      // The list may have changed while the menu was open: the tab is found again.
      const i = tabs().indexOf(tab);
      if (id === "copy") return copyPath(shellActs.ask, tab.cwd);
      if (i < 0) return;
      queueOpen.set(false);
      if (id === "goto") return active.set(i);
      active.set(i);
      shellActs.close?.(i);
    },
    e,
  );
}

/** When each agent began to wait (tab id to ms). Kept for the run: the node does not say since when. */
const since = signal<Record<string, number>>({});
const waits = (t: Tab) => t.kind !== "view" && (t.status() === "needs-you" || t.status() === "done");
/** The agents that wait, the one that began last first, each with its place among the tabs. */
export const waiting = () =>
  tabs()
    .map((tab, index) => ({ tab, index }))
    .filter(({ tab }) => waits(tab))
    .sort((a, b) => (since()[b.tab.id] ?? 0) - (since()[a.tab.id] ?? 0));

/** Notes when an agent begins to wait and forgets it when it stops. Called once, by the shell. */
export function watchQueue() {
  effect(() => {
    const ids = tabs().filter(waits).map((t) => t.id);
    untracked(() => {
      const was = since();
      const next: Record<string, number> = {};
      for (const id of ids) next[id] = was[id] ?? Date.now();
      if (Object.keys(next).join() !== Object.keys(was).join()) since.set(next);
    });
  });
}

/** `now`, `4m`, `2h`, `3d`: how long ago `at` was. */
export function ago(at: number, now: number): string {
  const m = Math.floor(Math.max(0, now - at) / 60000);
  return m < 1 ? "now" : m < 60 ? `${m}m` : m < 1440 ? `${Math.floor(m / 60)}h` : `${Math.floor(m / 1440)}d`;
}

export function NeedsQueue() {
  const now = signal(Date.now());
  let live = true;
  const tick = () => setTimeout(() => live && (now.set(Date.now()), tick()), 30000);
  tick();
  // A view is a child window over the shell: off screen while the queue is open.
  const shown = overlay();
  const keys = keymap.bind({ escape: () => queueOpen.set(false) }, { when: "always" });
  cleanup(() => ((live = false), shown(), keys()));
  const width = () => Math.min(560, W() - 24);
  // The board hangs it just past the bell: the bell's group and padding are 122 points from the right edge.
  const left = () => Math.max(12, W() - 104 - width());
  return (
    <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={() => queueOpen.set(false)}>
      <View
        onPress={() => undefined}
        style={{ position: "absolute", left: left(), top: TOP, width: width(), maxHeight: 420, padding: 4, borderRadius: 8, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow, overflow: "hidden" }}
      >
        <View style={{ height: 43, flexDirection: "row", alignItems: "center", gap: 9, paddingHorizontal: 14, borderBottomWidth: 1, borderColor: ds.hair }}>
          <Icon name="bell" size={15} tone="ac" />
          <Text style={{ fontSize: 12, letterSpacing: 1.44, color: palette.d }}>NEEDS YOU</Text>
          <View style={{ minWidth: 20, height: 18, paddingHorizontal: 6, borderRadius: 9, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
            <Text style={{ fontSize: 12, fontWeight: "500", color: palette.d2 }}>{String(waiting().length)}</Text>
          </View>
          <View style={{ flexGrow: 1 }} />
          <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.dd }}>answer in the conversation</Text>
          <View tooltip="Close" onPress={() => queueOpen.set(false)} hoverStyle={{ backgroundColor: palette.chip }} style={{ width: 22, height: 22, borderRadius: 5, alignItems: "center", justifyContent: "center", cursor: "pointer" }}>
            <Icon name="close" size={13} tone="d" />
          </View>
        </View>
        {waiting().length === 0 ? (
          <Text style={{ paddingHorizontal: 14, paddingVertical: 16, color: palette.d }}>No agent is waiting for you.</Text>
        ) : (
          <Scroll style={{ maxHeight: 374 }}>
            {waiting().map(({ tab, index }) => (
              <View
                onPress={() => (active.set(index), queueOpen.set(false))}
                hoverStyle={{ backgroundColor: ds.elevHover }}
                style={{ height: 48, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderRadius: 5, cursor: "pointer" }}
              >
                <Dot status={tab.status()} size={8} />
                <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 1 }}>
                  <Text style={{ numberOfLines: 1, color: palette.d2 }}>
                    <Text style={{ color: palette.ink, fontWeight: "500" }}>{tab.name}</Text>
                    {tab.status() === "needs-you" ? " needs you" : " is done"}
                  </Text>
                  <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>
                    {tab.status() === "needs-you" ? `A permission or a question · ${base(tab.cwd)}` : `Ready for you to look at · ${base(tab.cwd)}`}
                  </Text>
                </View>
                <Text style={{ fontSize: 13, color: palette.dd }}>{ago(since()[tab.id] ?? now(), now())}</Text>
                <View tooltip="More" accessibilityLabel={`More for ${tab.name}`} onPress={(e: any) => moreOf(tab, e)} hoverStyle={{ backgroundColor: palette.chip }} style={{ width: 22, height: 22, borderRadius: 5, alignItems: "center", justifyContent: "center", cursor: "pointer" }}>
                  <Icon name="more" size={15} tone="dd" />
                </View>
              </View>
            ))}
          </Scroll>
        )}
      </View>
    </View>
  );
}
