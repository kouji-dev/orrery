// The status bar (board: the window's last row): what runs, what needs you, the projects and agents, the
// machines, the session's folder, the last thing said, and the leader's key.
import { Text, View } from "nsh";
import { Icon, Kbd, ds, palette } from "@getorrery/app/ui";
import { params } from "app/orrery.js";
import { alive, current, home, leaderPending, machines, notice, statusColor, tabs } from "app/state.js";
import { STATUS, narrow } from "./shell.js";
import { projects, saved, sameFolder } from "./bits.js";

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
  const agents = () => tabs().filter((t) => t.kind !== "view");
  const running = () => agents().filter((t) => alive(t.status()) && t.status() !== "needs-you").length;
  const waiting = () => agents().filter((t) => t.status() === "needs-you").length;
  const closed = () => saved().filter((a) => !agents().some((t) => sameFolder(t.cwd, a.folder))).length;
  const connected = () => machines().filter((m) => m.state === "connected").length;
  const folder = () => home(current()?.cwd ?? params.cwd);
  return (
    <View style={{ height: STATUS, flexDirection: "row", alignItems: "center", gap: 14, paddingHorizontal: 14, backgroundColor: ds.panel, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0, overflow: "hidden" }}>
      <Count n={running()} word="running" colour={statusColor("running")} />
      <Count n={waiting()} word="need attention" colour={waiting() ? statusColor("needs-you") : palette.d} strong={waiting() > 0} />
      {narrow() ? null : (
        <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d, flexShrink: 0 }}>{`${projects().length} projects · ${agents().length + closed()} agents`}</Text>
      )}
      <View tooltip="Machines" onPress={() => p.run("machines")} style={{ flexDirection: "row", alignItems: "center", gap: 6, cursor: "pointer", flexShrink: 0 }}>
        <Icon name="machines" size={13} tone="d" />
        <View style={{ width: 7, height: 7, borderRadius: 4, backgroundColor: connected() === machines().length ? palette.ok : palette.at }} />
        <Text style={{ fontSize: 12, color: palette.d }}>{`${connected()}/${machines().length} ${machines().length === 1 ? "machine" : "machines"}`}</Text>
      </View>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 5, flexShrink: 1, minWidth: 0, maxWidth: notice() ? 220 : 420, overflow: "hidden" }}>
        <Icon name="folder" size={11} tone="d" />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>
          {folder()}
        </Text>
      </View>
      {notice() ? <Sep /> : null}
      <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, color: notice()?.startsWith("✗") ? palette.er : palette.d2, fontSize: 12 }}>
        {notice() ?? ""}
      </Text>
      {leaderPending() ? <Text style={{ fontSize: 12, color: palette.ac }}>leader…</Text> : null}
      <View tooltip="Keys" onPress={() => p.run("keys")} style={{ flexDirection: "row", alignItems: "center", gap: 6, cursor: "pointer", flexShrink: 0 }}>
        <Kbd k={params.leader} />
        <Text style={{ fontSize: 12, color: palette.d }}>keys</Text>
      </View>
    </View>
  );
}
