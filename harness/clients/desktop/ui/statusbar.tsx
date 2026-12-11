// The bottom strip (board: the window's last row, one strip of 22): the sessions that run and need you, the folders
// and sessions, the machines, the shown session's directory, the last thing said, Send feedback, the leader's key; then the footer
// views, each a child window the host draws right of these items to the strip's end (`footerBlocks`), which ends its
// words at the right (Performance) in these items' type: 12 points, `--ink-3`, the UI font, 14 apart.
import { Text, View } from "nsh";
import { Icon, Kbd, ds, palette, tip } from "@getorrery/app/ui";
import { params } from "app/orrery.js";
import { current, leaderPending, machines, notice, statusColor } from "app/state.js";
import { STATUS, footerViews, narrow, statusEnd, statusRoom } from "./shell.js";
import { loadSessions } from "./bits.js";
import { stateOf } from "./lifecycle.js";
import { short } from "./raildata.js";
import { sessionsWord } from "./menus.js";
import { folders, home, sessions } from "./sessions.js";
import { openFeedback } from "./feedback-dialog.js";

const Sep = () => <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.dd }}>·</Text>;

/** A count with its state's dot: the dot keeps the colour, the words stay readable. */
function Count(p: { n: number; word: string; colour?: string; strong?: boolean }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexShrink: 0 }}>
      <View style={{ width: 8, height: 8, borderRadius: 4, backgroundColor: p.colour ?? palette.d }} />
      <Text style={{ fontSize: 12, color: p.strong ? p.colour : palette.d }}>{`${p.n} ${p.word}`}</Text>
    </View>
  );
}

export function StatusBar(p: { run: (command: string) => void }) {
  loadSessions();
  // Each session's state: it runs (working too), or it needs you.
  const states = () => sessions().map((s) => stateOf(s.name));
  const running = () => states().filter((r) => r === "running" || r === "working").length;
  const waiting = () => states().filter((r) => r === "needs-you").length;
  const connected = () => machines().filter((m) => m.state === "connected").length;
  const folder = () => short(current()?.cwd ?? params.cwd, home());
  // With footer views the items keep to their room and the last thing said stops growing: the rest is the views'.
  const shared = () => footerViews().length > 0;
  return (
    <View style={{ height: STATUS, flexDirection: "row", alignItems: "center", paddingHorizontal: 14, backgroundColor: ds.panel, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0, overflow: "hidden" }}>
      <View
        onLayout={(e: any) => statusEnd.set(Math.round((e?.bounds?.origin?.x ?? 0) + (e?.bounds?.size?.width ?? 0)))}
        style={{ flexDirection: "row", alignItems: "center", gap: 14, height: STATUS - 1, minWidth: 0, maxWidth: statusRoom() - 14, flexShrink: 1, flexGrow: shared() ? 0 : 1, overflow: "hidden" }}
      >
        <Count n={running()} word="running" colour={statusColor("running")} />
        <Count n={waiting()} word="need attention" colour={waiting() ? statusColor("needs-you") : palette.d} strong={waiting() > 0} />
        {narrow() ? null : (
          <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d, flexShrink: 1, minWidth: 0 }}>{`${folders().length} ${folders().length === 1 ? "folder" : "folders"} · ${sessionsWord(sessions().length)}`}</Text>
        )}
        <View tooltip={tip("Machines")} onPress={() => p.run("machines")} style={{ flexDirection: "row", alignItems: "center", gap: 6, cursor: "pointer", flexShrink: 0 }}>
          <Icon name="machines" size={13} tone="d" />
          <View style={{ width: 7, height: 7, borderRadius: 4, backgroundColor: connected() === machines().length ? palette.ok : palette.at }} />
          <Text style={{ fontSize: 12, color: palette.d }}>{`${connected()}/${machines().length} ${machines().length === 1 ? "machine" : "machines"}`}</Text>
        </View>
        {/* The directory gives way to the last thing said (a few seconds): a refusal's fix was cut at "or the…". */}
        {notice() ? null : (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 5, flexShrink: shared() ? 1000 : 1, minWidth: 0, maxWidth: 420, overflow: "hidden" }}>
            <Icon name="folder" size={11} tone="d" />
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>
              {folder()}
            </Text>
          </View>
        )}
        {notice() ? <Sep /> : null}
        {notice() ? (
          <Text style={{ numberOfLines: 1, ...(shared() ? {} : { flexGrow: 1, flexBasis: 0 }), flexShrink: 1, minWidth: 0, color: notice()!.startsWith("✗") ? palette.er : palette.d2, fontSize: 12 }}>
            {notice()!}
          </Text>
        ) : (
          <View style={{ flexGrow: shared() ? 0 : 1 }} />
        )}
        {leaderPending() ? <Text style={{ fontSize: 12, color: palette.ac, flexShrink: 0 }}>leader…</Text> : null}
        {/* Send feedback (board `#feedback`): the send arrow then its words; a narrow window keeps the arrow, and so
            does a strip shared with footer views (the items have 55% of it: the words pushed the keys hint out). */}
        <View
          tooltip={tip(narrow() || shared() ? "Send feedback" : "Send feedback to the Orrery team")}
          accessibilityLabel="Send feedback"
          onPress={openFeedback}
          hoverStyle={{ backgroundColor: palette.chip }}
          focusVisibleStyle={{ boxShadow: `0 0 0 3px ${ds.ring}` }}
          style={{ flexDirection: "row", alignItems: "center", gap: 6, height: 18, paddingHorizontal: 4, borderRadius: 4, cursor: "pointer", flexShrink: 0 }}
        >
          <Icon name="send" size={13} tone="d" />
          {narrow() || shared() ? null : <Text style={{ fontSize: 12, color: palette.d }}>Send feedback</Text>}
        </View>
        <View tooltip={tip("Keys")} onPress={() => p.run("keys")} style={{ flexDirection: "row", alignItems: "center", gap: 6, cursor: "pointer", flexShrink: 0 }}>
          <Kbd k={params.leader} />
          <Text style={{ fontSize: 12, color: palette.d }}>keys</Text>
        </View>
      </View>
    </View>
  );
}
