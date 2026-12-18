// No session open (the way to start one) and what a start found running. A pane's own parts are `pane.tsx`'s: what
// others import from here is re-exported from there.
import { Text, View } from "nsh";
import { Button, Icon, Kbd, ds, palette, fs, radius } from "@getorrery/app/ui";
import { params } from "app/orrery.js";
import { say, screen, views } from "app/state.js";
import { centre, paneRect, shownDesk, shownPanes } from "./shell.js";
import { isExt, paneKind, viewKeyOf } from "./arrange.js";
import { ExtPane } from "./ext-pane.js";
import { Note } from "./panes.js";
import type { Pane } from "./tabs.js";
import { SwitcherHost } from "./switcher.js";
import { DropZones } from "./groups.js";
import { draft } from "./sessions.js";
import { SessionPane } from "./pane.js";
import { healChecked } from "./heal.js";

export { SessionPane, changesFor, fileChanges, openChanges, whereOf } from "./pane.js";

/** The shown tab's panes over the centre, each in the box the layout gives it (`paneRect`). */
export function Panes(_p: { close: (i: number) => void }) {
  return (
    <>
    <Each of={shownPanes().filter((x) => paneKind(x) === "terminal")} key={(x: Pane) => x.id}>
      {(x: () => Pane) => (
        <View style={{ position: "absolute", left: paneRect(x().id).x, top: paneRect(x().id).y, width: paneRect(x().id).w, height: paneRect(x().id).h }}>
          <SessionPane pane={x} tab={() => shownDesk()!} />
        </View>
      )}
    </Each>
    {/* An extension's pane (decision 0184), a web page among them (§9): the shell's frame; the host draws its copy inside (`viewBlocks`). */}
    <Each of={shownPanes().filter(isExt)} key={(x: Pane) => x.id}>
      {(x: () => Pane) => (
        <View style={{ position: "absolute", left: paneRect(x().id).x, top: paneRect(x().id).y, width: paneRect(x().id).w, height: paneRect(x().id).h }}>
          <ExtPane pane={x} tab={() => shownDesk()!} />
        </View>
      )}
    </Each>
    {/* A view's tab whose view does not run (stopped, refused, asking for more): its window is hidden, so
        the centre says why, with Reload, instead of staying empty. */}
    {offView() ? (
      <View style={{ position: "absolute", left: centre().x, top: centre().y, width: centre().w }}>
        <Note view={offView} />
      </View>
    ) : null}
    </>
  );
}
/** The shown tab's own view while it does not run. */
const offView = () => {
  const k = viewKeyOf(shownDesk());
  const v = k ? views().find((x) => x.key === k) : undefined;
  return v && !["ready", "stale", "building"].includes(v.state ?? "ready") ? v : undefined;
};

/** The pane's layers over everything, the terminals included: the open switcher and the drop zones. Mount after them. */
export const PaneLayers = () => (
  <>
    <SwitcherHost />
    <DropZones />
  </>
);

/** No session open: the way to start one (always the dialog). */
export function Empty() {
  const start = () => {
    draft.set({});
    screen.set("new-agent");
  };
  return (
    <View style={{ flexGrow: 1, alignItems: "center", justifyContent: "center", gap: 8, width: centre().w, paddingHorizontal: 24 }}>
      <View style={{ width: 40, height: 40, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
        <Icon name="terminal" size={18} tone="d2" />
      </View>
      <Text style={{ fontSize: fs.body, fontWeight: "600", color: palette.ink }}>No session open</Text>
      <Text style={{ color: palette.d, textAlign: "center", maxWidth: 360 }}>A session is a shell, in any directory. An agent is a program that runs in one.</Text>
      <View style={{ marginTop: 6 }}>
        <Button text="New session…" icon="plus" kind="primary" onPress={start} />
      </View>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
        <Kbd k={`${params.leader} t`} />
        <Text style={{ fontSize: 12, color: palette.d }}>Pick a shell or an agent, and where it starts</Text>
      </View>
    </View>
  );
}

/** A start that finds sessions already running says how many (the node kept them while the window was closed); not when
 *  the heal speaks at this start (an older node replaced, a cut-short restart finished): its line says what ran. */
export function sayRestored(n: number) {
  if (n > 0) void healChecked.then((healed) => healed || say(`restored · ${n} ${n === 1 ? "session was" : "sessions were"} running`));
}
