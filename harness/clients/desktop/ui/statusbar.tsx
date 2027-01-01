// The bottom strip (board: the window's last row, one strip of 22): the sessions that run and need you, the folders
// and sessions, the machines, the shown session's directory, the last thing said, Send feedback, the leader's key; then the footer
// views, each a child window the host draws right of these items to the strip's end (`footerBlocks`), which ends its
// words at the right (Performance) in these items' type: 12 points, `--ink-3`, the UI font, 14 apart.
import { effect, signal, untracked, Text, View } from "nsh";
import { Icon, Kbd, cutMiddle, ds, focusRing, palette, tip } from "@getorrery/app/ui";
import { StateMark } from "app/catalog/state-mark.js";
import { ask, call, explain, params, refusal } from "app/orrery.js";
import { LOCAL, current, desktopCommands, leaderPending, machines, notice, say } from "app/state.js";
import { stoppedAway } from "app/machine.js";
import { afterStop, type StopLeft } from "app/panels.js";
import { STATUS, footerViews, narrow, statusEnd, statusRoom } from "./shell.js";
import { loadSessions, popup } from "./bits.js";
import { awayOf, canContinue, continueLast, offerUndo, start, stateOf, undoOffer, type Also } from "./lifecycle.js";
import { short } from "./raildata.js";
import { sessionsWord } from "./menus.js";
import { drawnFolders, home, loaded, sessions } from "./sessions.js";
import { openFeedback } from "./feedback-dialog.js";
import { deskTabs, shownFolder } from "./tabs.js";
import { paneKind } from "./arrange.js";
import { bootMinMs } from "./boot.js";
import { healChecked } from "./heal.js";
import { checkConfig } from "./config-sync.js";
import type { By } from "./session-acts.js";
import { endable, endedLine, leftLine, readLeft, stillOpen, type Answer } from "./left.js";
import { UNDO_MS, dirsIn, keep, stoppedByRestart, troubleLine, trustGranted, trustOffer, type Notice, type TrustState } from "./notices.js";
import { openFile, trouble, troubleHidden, useKept } from "./trouble.js";

// ── What was said (UX A5): the last 20 behind the footer's mark; a failure stays until dismissed ────────────────────
export const said = signal<Notice[]>([]);
/** The failure the footer keeps after its six seconds, until its ✕. */
const pinned = signal<string | null>(null);
/** The restart's offer (UX A19): words and an act, until pressed or dismissed. Never acts by itself. */
const offer = signal<{ text: string; label: string; act: () => void; dismiss?: string } | null>(null);

/**
 * A folder shown in front: each of its sessions' folders on this machine is asked once a run whether its own setup
 * (`.orrery`) loads (audit A8). One that has a setup and is not trusted gets the footer's lasting offer; nothing is
 * trusted without the press.
 */
export function watchTrust() {
  const asked = new Set<string>();
  effect(() => {
    const f = shownFolder();
    if (f === null || !loaded()) return;
    const dirs = untracked(() => dirsIn(sessions(), f, LOCAL)).filter((d) => !asked.has(d));
    for (const d of dirs) {
      asked.add(d);
      void call<TrustState>("orrery.trust", { op: "state", folder: d }).then((a) => {
        const text = a && trustOffer(a);
        if (!text || untracked(offer)) return;
        offer.set({
          text,
          label: "Trust",
          dismiss: "Dismiss · it stays not loaded",
          act: () => {
            offer.set(null);
            void call<TrustState>("orrery.trust", { op: "grant", folder: a.folder }).then(
              (g) => say(trustGranted(g)),
              (e) => say(`✗ ${a.folder} is not trusted: ${explain(e)}`),
            );
          },
        });
      }, () => undefined); // An older host has no trust call: nothing to offer.
    }
  });
}

/**
 * A line with a button that nobody pressed for (a view's notice with an action, a caller's rename, create or delete
 * with its Undo, a caller's Show): the Undo's line for its 8 s, and the notices list, where it is read after. While
 * the person's own offer shows (a delete's Undo) it goes to the list only and its buttons are given up; false then.
 * The same while a caller's Undo shows, unless this is a newer one (`by`: "undo"): a Show or a view's notice never
 * takes an Undo away. A caller's delete (`by`: "delete") gives way to the person's own only. `also`: a second button, before the first (a created session's Open).
 * `of`: what it is about, when only the newest line of it is kept in the list.
 */
export function callerOffer(text: string, label: string, act: () => void, dismiss = "Dismiss", by: Exclude<By, "person"> = "caller", also?: Also, of?: string): boolean {
  said.set(keep(untracked(said), text, Date.now(), undefined, of));
  return offerUndo(text, act, label, dismiss, by, also);
}

// ── What stops left running (`terminal.close` with `tree`) ──────────────────────────────────────────────────────────
/** The line after the stops of one moment, with End them. Under an Undo while one shows: it waits, and has its 8 s after. */
const leftOffer = signal<{ text: string; end?: () => void } | null>(null);

/** One line for the stops of one moment: in the footer, and in the notices, where End them stays until it is done. */
function tellLeft(stops: StopLeft[]) {
  const named = stops.map((s) => ({ session: s.tab.name, tab: s.tab, ...readLeft(s) }));
  const text = leftLine(named);
  if (!text) return;
  let open = endable(named);
  let busy = false;
  const end = async () => {
    if (busy) return;
    busy = true;
    if (untracked(leftOffer)?.end === end) leftOffer.set(null);
    const asked = open;
    const answers = await Promise.all(
      asked.map(({ tab }) =>
        ask<{ left?: unknown; more?: unknown } | null>(tab.machine, { t: "terminal.left", terminal: tab.terminal, end: true }).then(
          // An answer without its list never reads as all ended.
          (r): Answer => (Array.isArray(r?.left) ? readLeft(r) : { failed: "Its service did not say what still runs" }),
          // `left_unknown`: the service started again since that stop (its ids are never used twice), so no press will do.
          (e): Answer => ({ failed: explain(e), gone: refusal(e).code === "left_unknown" }),
        ),
      ),
    );
    busy = false;
    // Done, or never to be: the button goes. Else it stays, to press again for the rest (a machine that is not connected).
    open = stillOpen(asked, answers);
    if (!open.length) said.update((l) => l.map((n) => (n.end === end ? { ...n, end: undefined } : n)));
    // It names the person's programs: a "mistake" is never sent in an error report.
    say(endedLine(asked, answers), "mistake");
  };
  const press = open.length ? end : undefined;
  said.set(keep(untracked(said), leftLine(named, true), Date.now(), press));
  // A delete's Undo comes just after its stop: it shows first, with no flash of this line before it.
  setTimeout(() => leftOffer.set({ text, end: press }), 300);
}

/** Keeps every notice the app says, once: `main.tsx` calls it at start. A view's notice with an action takes the Undo's line. */
export function watchNotices() {
  desktopCommands.offer = (text, label, act) => void callerOffer(text, label, act);
  afterStop.left = tellLeft;
  desktopCommands.away = (machine, names) => {
    const mine = names.filter((n) => untracked(sessions).some((s) => s.name === n && s.machine === machine));
    if (mine.length) say(stoppedAway(machine, mine));
  };
  effect(() => {
    const l = leftOffer();
    if (l && !undoOffer()) setTimeout(() => untracked(leftOffer) === l && !untracked(undoOffer) && leftOffer.set(null), UNDO_MS);
  });
  effect(() => {
    const n = notice();
    if (!n) return;
    untracked(() => {
      said.set(keep(said(), n, Date.now()));
      if (n.startsWith("✗")) pinned.set(n);
    });
  });
  // A file that does not read has the lasting line; it stays here once dismissed.
  effect(() => {
    const t = trouble();
    if (!t) return;
    untracked(() => {
      const text = `✗ ${troubleLine(t, Date.now())}`;
      if (said()[said().length - 1]?.text !== text) said.set(keep(said(), text, Date.now()));
    });
  });
}

/** After a cold start with nothing running (a reboot), the open agent sessions it stopped: offered, never started here. */
export function offerContinue(running: number, tabsRead: Promise<void>) {
  const cold = untracked(bootMinMs) > 0;
  let asked = false;
  // The open tabs read first: an agent session not open in a tab is not offered.
  void Promise.all([healChecked, tabsRead]).then(([healed]) => {
    // The heal continues its own sessions; it said so.
    if (healed) return;
    effect(() => {
      if (asked || !loaded()) return;
      asked = true;
      untracked(() => {
        const open = deskTabs().flatMap((t) => t.panes.filter((p) => paneKind(p) === "terminal").map((p) => p.session));
        const names = stoppedByRestart(cold, running, sessions(), open, (n) => stateOf(n) === "stopped");
        if (!names.length) return;
        const n = names.length;
        offer.set({
          text: `${n} agent ${n === 1 ? "session was" : "sessions were"} stopped when the computer restarted`,
          label: n === 1 ? "Continue it" : "Continue all",
          act: () => {
            offer.set(null);
            const left = names.filter((x) => sessions().some((s) => s.name === x));
            left.forEach((x) => void (canContinue(x) ? continueLast(x) : start(x)));
            say(`✓ Continuing ${left.length} agent ${left.length === 1 ? "session" : "sessions"}.`);
          },
        });
      });
    });
  });
}

/** The notices, newest first; a pick shows that one in the footer again, until dismissed. End them is under its own line. */
function noticeList(e: any) {
  const list = untracked(said).slice().reverse();
  popup(
    list.length
      ? [...list.flatMap((n, i) => [{ id: String(i), label: n.text, icon: n.error ? "alert" : "info" }, ...(n.end ? [{ id: `end:${i}`, label: "End them", icon: "stop", danger: true }] : [])]), "sep" as const, { id: "clear", label: "Clear the list", icon: "trash" }]
      : [{ id: "none", label: "Nothing said yet", icon: "info", disabled: true }],
    (id) => {
      if (id === "clear") return (said.set([]), pinned.set(null));
      if (id.startsWith("end:")) return list[Number(id.slice(4))]?.end?.();
      const n = list[Number(id)];
      if (n) pinned.set(n.text);
    },
    e,
  );
}

const Sep = () => <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d }}>·</Text>;

/** A count with its state's mark (the window's one, UX C7): the mark keeps the colour, the words stay readable. */
function Count(p: { n: number; word: string; state: string | null; colour?: string; strong?: boolean }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexShrink: 0 }}>
      <StateMark state={p.state} />
      <Text style={{ fontSize: 12, color: p.strong ? p.colour : palette.d }}>{`${p.n} ${p.word}`}</Text>
    </View>
  );
}

/** A small pressable of the strip, with the window's focus ring. */
const press = { focusVisibleStyle: focusRing(), hoverStyle: { backgroundColor: palette.chip } };

/** The lasting line: words, its buttons and its ✕. */
interface Line {
  text: string;
  error?: boolean;
  /** `short`: its word in a narrow window. */
  buttons: { label: string; short?: string; act: () => void }[];
  dismissTip: string;
  dismiss: () => void;
}
/** config-ade.toml does not read (decision 0200): it goes by itself once the file does. */
function troubleOffer(): Line | null {
  const t = trouble();
  if (!t || troubleHidden()) return null;
  return {
    text: troubleLine(t, Date.now()),
    error: true,
    buttons: [{ label: "Open the file", short: "Open", act: openFile }, ...(t.yours && t.kept !== null ? [{ label: "Use that setup", act: () => useKept(checkConfig) }] : [])],
    dismissTip: "Dismiss · it stays in the notices",
    dismiss: () => troubleHidden.set(true),
  };
}

export function StatusBar(p: { run: (command: string) => void }) {
  loadSessions();
  // Each session's state: it runs (working too), which nobody knows while its machine is away, or it needs you.
  const inState = (...of: string[]) => sessions().filter((s) => of.includes(stateOf(s.name)));
  const running = () => inState("running", "working").filter((s) => !awayOf(s.name)).length;
  const waiting = () => inState("needs-you").length;
  const connected = () => machines().filter((m) => m.state === "connected").length;
  const folder = () => short(current()?.cwd ?? params.cwd, home());
  const counts = () => `${drawnFolders().length} ${drawnFolders().length === 1 ? "folder" : "folders"} · ${sessionsWord(sessions().length)}`;
  const machinesText = () => `${connected()}/${machines().length} ${machines().length === 1 ? "machine" : "machines"}`;
  // With footer views the items keep to their room and the last thing said stops growing: the rest is the views'.
  const shared = () => footerViews().length > 0;
  // The last thing said (its six seconds), else the failure kept until dismissed.
  const shown = () => notice() ?? pinned();
  const kept = () => !notice() && !!pinned();
  // A delete's Undo (UX A17) while it lasts, then what stops left running, then a file that does not read, then the restart's offer.
  const shownOffer = (): Line | null => {
    const u = undoOffer();
    if (u) return { text: u.text, buttons: [...(u.also ? [u.also] : []), u], dismissTip: u.dismiss, dismiss: () => undoOffer.set(null) };
    const l = leftOffer();
    if (l) return { text: l.text, buttons: l.end ? [{ label: "End them", act: l.end }] : [], dismissTip: "Dismiss · it stays in the notices", dismiss: () => leftOffer.set(null) };
    const o = offer();
    return troubleOffer() ?? (o && { text: o.text, buttons: [o], dismissTip: o.dismiss ?? "Dismiss · nothing starts", dismiss: () => offer.set(null) });
  };
  // Its two buttons and its reason need the room of the counts and the directory.
  const wide = () => !!shownOffer()?.error;
  return (
    <View style={{ height: STATUS, flexDirection: "row", alignItems: "center", paddingHorizontal: 14, backgroundColor: ds.panel, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0, overflow: "hidden" }}>
      <View
        onLayout={(e: any) => statusEnd.set(Math.round((e?.bounds?.origin?.x ?? 0) + (e?.bounds?.size?.width ?? 0)))}
        style={{ flexDirection: "row", alignItems: "center", gap: 14, height: STATUS - 1, minWidth: 0, maxWidth: statusRoom() - 14, flexShrink: 1, flexGrow: shared() ? 0 : 1, overflow: "hidden" }}
      >
        <Count n={running()} word="running" state="running" />
        <Count n={waiting()} word="needs you" state={waiting() ? "needs-you" : null} colour={palette.at} strong={waiting() > 0} />
        {narrow() || wide() ? null : (
          <Text tooltip={tip(counts())} style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d, flexShrink: 1, minWidth: 0 }}>{counts()}</Text>
        )}
        <View tooltip={tip(`Machines: ${machinesText()}`)} accessibilityLabel={`${connected()} of ${machines().length} machines connected`} onPress={() => p.run("machines")} {...press} style={{ flexDirection: "row", alignItems: "center", gap: 6, borderRadius: 4, cursor: "pointer", flexShrink: 0.001, minWidth: 0, overflow: "hidden" }}>
          {/* Cut last (shrink weighs by size): with the notices' mark, the fixed items outgrew a shared strip's 55% at 1024 wide. */}
          <Icon name="machines" size={13} tone="d" />
          <View style={{ width: 7, height: 7, borderRadius: 4, flexShrink: 0, backgroundColor: connected() === machines().length ? palette.ok : palette.at }} />
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>{machinesText()}</Text>
        </View>
        {/* The notices' mark (UX A5): the last 20 said, newest first; a failure in the error colour. */}
        <View tooltip={tip(said().length ? `The last ${said().length} notices` : "Notices: nothing said yet")} accessibilityLabel="Notices" onPress={noticeList} {...press} style={{ flexDirection: "row", alignItems: "center", gap: 4, height: 18, paddingHorizontal: 4, borderRadius: 4, cursor: "pointer", flexShrink: 0 }}>
          <Icon name="history" size={13} tone={said().some((n) => n.error) ? "er" : "d"} />
          {said().length ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{String(said().length)}</Text> : null}
        </View>
        {/* A delete's Undo (UX A17), a file that does not read (decision 0200) or the restart's offer (UX A19): words and
            buttons, until pressed or dismissed. */}
        {shownOffer() ? (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexShrink: 1, minWidth: 0 }}>
            {wide() ? <Icon name="alert" size={13} tone="er" /> : null}
            <Text tooltip={tip(shownOffer()!.text)} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: wide() ? palette.er : palette.d2 }}>{shownOffer()!.text}</Text>
            {shownOffer()!.buttons.map((b) => (
              <View accessibilityLabel={b.label} onPress={() => b.act()} {...press} style={{ height: 18, justifyContent: "center", paddingHorizontal: 6, borderRadius: 4, borderWidth: 1, borderColor: ds.hair2, cursor: "pointer", flexShrink: 0 }}>
                <Text style={{ fontSize: 12, fontWeight: "500", color: palette.ac }}>{narrow() && b.short ? b.short : b.label}</Text>
              </View>
            ))}
            <View tooltip={tip(shownOffer()!.dismissTip)} accessibilityLabel="Dismiss" onPress={() => shownOffer()?.dismiss()} {...press} style={{ width: 18, height: 18, borderRadius: 4, alignItems: "center", justifyContent: "center", cursor: "pointer", flexShrink: 0 }}>
              <Icon name="close" size={10} tone="d" />
            </View>
          </View>
        ) : null}
        {/* The directory gives way to what was said: a refusal's fix was cut at "or the…". */}
        {shown() || wide() ? null : (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 5, flexShrink: shared() ? 1000 : 1, minWidth: 0, maxWidth: 420, overflow: "hidden" }}>
            <Icon name="folder" size={11} tone="d" />
            {/* Cut in the middle (UX C21): the folder's own name, at the end, stays; the whole path is the tooltip. */}
            <Text tooltip={tip(folder())} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>
              {cutMiddle(folder(), 56)}
            </Text>
          </View>
        )}
        {shown() ? <Sep /> : null}
        {shown() ? (
          <Text tooltip={tip(shown()!)} style={{ numberOfLines: 1, ...(shared() ? {} : { flexGrow: 1, flexBasis: 0 }), flexShrink: 1, minWidth: 0, color: shown()!.startsWith("✗") ? palette.er : palette.d2, fontSize: 12 }}>
            {shown()!}
          </Text>
        ) : (
          <View style={{ flexGrow: shared() ? 0 : 1 }} />
        )}
        {kept() ? (
          <View tooltip={tip("Dismiss · it stays in the notices")} accessibilityLabel="Dismiss the failure" onPress={() => pinned.set(null)} {...press} style={{ width: 18, height: 18, borderRadius: 4, alignItems: "center", justifyContent: "center", cursor: "pointer", flexShrink: 0 }}>
            <Icon name="close" size={10} tone="d" />
          </View>
        ) : null}
        {leaderPending() ? <Text style={{ fontSize: 12, color: palette.ac, flexShrink: 0 }}>leader…</Text> : null}
        {/* Send feedback (board `#feedback`): the send arrow then its words; a narrow window keeps the arrow, and so
            does a strip shared with footer views (the items have 55% of it: the words pushed the keys hint out). */}
        <View
          tooltip={tip(narrow() || shared() ? "Send feedback" : "Send feedback to the Orrery team")}
          accessibilityLabel="Send feedback"
          onPress={openFeedback}
          {...press}
          style={{ flexDirection: "row", alignItems: "center", gap: 6, height: 18, paddingHorizontal: 4, borderRadius: 4, cursor: "pointer", flexShrink: 0 }}
        >
          <Icon name="send" size={13} tone="d" />
          {narrow() || shared() ? null : <Text style={{ fontSize: 12, color: palette.d }}>Send feedback</Text>}
        </View>
        <View tooltip={tip("Keys")} accessibilityLabel="Keys" onPress={() => p.run("keys")} {...press} style={{ flexDirection: "row", alignItems: "center", gap: 6, borderRadius: 4, cursor: "pointer", flexShrink: 0 }}>
          <Kbd k={params.leader} />
          <Text style={{ fontSize: 12, color: palette.d }}>keys</Text>
        </View>
      </View>
    </View>
  );
}
