// The Needs-you queue (board: `design/ade/ade.dc.html#needs-you`): every agent that waits for the person, the
// longest wait last, under the top bar's bell. A press goes to that agent: the answer is given in its own tab. A
// permission for a tool its launcher lists gets Allow and Deny (decisions 0173, 0216, board `desktop.dc.html#session-needs-you`).
import { cleanup, effect, keymap, signal, Text, untracked, View } from "nsh";
import { Button, Icon, IconButton, Scroll, ds, focusRing, palette, tip, radius } from "@getorrery/app/ui";
import { call, explain, refusal } from "app/orrery.js";
import { base, current, say, tabs, type Ask, type Tab } from "app/state.js";
import { nextAfter } from "./nav.js";
import { openSession } from "./tabs.js";
import { stop } from "./lifecycle.js";
import { TOP, W, overlay, queueOpen } from "./shell.js";
import { Dot, copyPath, escCloses, launchers, loadLaunchers, popup, shellActs } from "./bits.js";
import { type Entry } from "./menus.js";
import { sessions } from "./sessions.js";
import { sessionLine } from "./session-menu.js";

/** A row's "more": go to the agent, copy its folder, stop it (Stop asks first: it works or waits for you). */
const MORE: Entry[] = [
  { id: "goto", label: "Go to", icon: "arrow-right" },
  { id: "copy", label: "Copy folder path", icon: "copy" },
  "sep",
  { id: "stop", label: "Stop", icon: "stop", danger: true },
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
      if (id === "goto") return openSession(tab.name);
      // The session's own Stop (closing its pane alone left the agent running), which asks first.
      void stop(tab.name);
    },
    e,
    { w: 24, h: 24 },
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

/** `next-waiting`: shows the session that waits after the one shown (around the end), its pane with the keys. */
export function showNextWaiting() {
  const t = untracked(current);
  const name = nextAfter(untracked(waiting).map(({ tab }) => tab.name), t && t.kind !== "view" ? t.name : null);
  if (name === null) return say("No session is waiting for you.");
  openSession(name);
}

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

/** The question's own words, when it gave them. */
const askedBy = (t: Tab) => (t.status() === "needs-you" && t.ask?.()?.text) || "";
/** What an agent that waits last told the person, beside the bell of its pane's header; "" while it works. A question's own words come after `Asks: `: they never read as the app's. */
export const noteOf = (t: Tab) => (askedBy(t) ? `Asks: ${askedBy(t)}` : t.status() === "needs-you" ? "A permission, a question or a reply that failed" : t.status() === "done" ? "Ready for you to look at" : "");

/** The permission `t` asks that its session's launcher can answer (its `answers`, over a `tool` the node checked), or null: no Allow, no Deny. */
export function answerable(t: Tab): Ask | null {
  const a = t.status() === "needs-you" ? (t.ask?.() ?? null) : null;
  if (a?.kind !== "permission" || !a.tool) return null;
  const run = sessions().find((s) => s.name === t.name)?.run;
  return run && launchers().find((l) => l.id === run)?.answers?.permission ? a : null;
}

/** The answer on its way, by tab id: that question's id. Its buttons are off meanwhile: one answer, sent once. */
const sending = signal<Record<string, number>>({});

/** Allow or Deny `a`, asked in `t`: the host types the launcher's keys, only while that question holds. */
export function answer(t: Tab, a: Ask, what: "allow" | "deny") {
  if (untracked(sending)[t.id] === a.id) return;
  sending.update((m) => ({ ...m, [t.id]: a.id }));
  const run = untracked(sessions).find((s) => s.name === t.name)?.run;
  const done = () => sending.update(({ [t.id]: _, ...rest }) => rest);
  call("terminalAnswer", { terminal: t.terminal, machine: t.machine, launcher: run, ask: a.id, answer: what }).then(
    // Off until the next state: the row goes when the needs-you ends; a new question has its own id.
    () => undefined,
    (e) => {
      done();
      const r = refusal(e);
      if (r.code === "not_asking") say("The question is gone: it was answered or the agent moved on.");
      else say(`✗ ${t.name}: ${explain(e)}. Answer in the conversation.`);
    },
  );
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
  loadLaunchers();
  const keys = keymap.bind({ escape: () => queueOpen.set(false) }, { when: "always" });
  const esc = escCloses(() => queueOpen.set(false));
  cleanup(() => ((live = false), shown(), keys(), esc()));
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
          <View style={{ minWidth: 20, height: 18, paddingHorizontal: 6, borderRadius: radius.pill, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
            <Text style={{ fontSize: 12, fontWeight: "500", color: palette.d2 }}>{String(waiting().length)}</Text>
          </View>
          <View style={{ flexGrow: 1 }} />
          <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>answer in the conversation</Text>
          <IconButton icon="close" title="Close" label="Close" size="sm" onPress={() => queueOpen.set(false)} />
        </View>
        {waiting().length === 0 ? (
          <Text style={{ paddingHorizontal: 14, paddingVertical: 16, color: palette.d }}>No agent is waiting for you.</Text>
        ) : (
          <Scroll style={{ maxHeight: 374 }}>
            {waiting().map(({ tab, index }) => (
              <Row tab={tab} index={index} now={now} />
            ))}
          </Scroll>
        )}
      </View>
    </View>
  );
}

/** One agent that waits: a press opens it; a permission it can answer has Allow and Deny, which do not. */
function Row(p: { tab: Tab; index: number; now: () => number }) {
  const tab = p.tab;
  const asked = () => answerable(tab);
  const busy = () => {
    const a = asked();
    return !!a && sending()[tab.id] === a.id;
  };
  const press = (what: "allow" | "deny") => () => {
    const a = asked();
    if (a) answer(tab, a, what);
  };
  // What it asks, in its own words; else what happened (a finished one: what it was for) and where. A question's row
  // never shows its line: the agent writes that one too, and it would stand beside Allow.
  const says = () => askedBy(tab) || `${(tab.status() === "done" && sessionLine(tab.name)) || noteOf(tab)} · ${base(tab.cwd)}`;
  // Made once: the row shows them only while a permission it can answer is asked.
  const allow = <Button text="Allow" kind="primary" size="sm" disabled={busy()} onPress={press("allow")} />;
  const deny = <Button text="Deny" size="sm" disabled={busy()} onPress={press("deny")} />;
  return (
    <View focusVisibleStyle={focusRing()}
      // As next-waiting does: a session with no pane open gets one (setting `active` alone left the centre on another).
      onPress={() => (openSession(tab.name), queueOpen.set(false))}
      hoverStyle={{ backgroundColor: ds.elevHover }}
      style={{ height: 48, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderRadius: 5, cursor: "pointer" }}
    >
      <Dot status={tab.status()} size={8} />
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 1 }}>
        <Text tooltip={tip(tab.name)} style={{ numberOfLines: 1, color: palette.d2 }}>
          <Text style={{ color: palette.ink, fontWeight: "500" }}>{tab.name}</Text>
          {asked() ? " needs your permission" : tab.status() === "needs-you" ? " needs you" : " is done"}
        </Text>
        <Text tooltip={tip(says())} style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{says()}</Text>
      </View>
      {/* The safe answer first, the action last, as every confirm (UX C17). */}
      {asked() ? deny : null}
      {asked() ? allow : null}
      <Text style={{ fontSize: 13, color: palette.d }}>{ago(since()[tab.id] ?? p.now(), p.now())}</Text>
      <View focusVisibleStyle={focusRing()} tooltip={tip("More")} accessibilityLabel={`More for ${tab.name}`} onPress={(e: any) => moreOf(tab, e)} hoverStyle={{ backgroundColor: palette.chip }} style={{ width: 24, height: 24, borderRadius: 5, alignItems: "center", justifyContent: "center", cursor: "pointer" }}>
        <Icon name="more" size={15} tone="d" />
      </View>
    </View>
  );
}
