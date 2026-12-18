// Layout (the `layout` command): every pane view with its place and order, as a draft; Save writes `[layout]` as
// the terminal's layout mode does, Cancel leaves it. The desktop offers Right (a button on each session, in this
// order) and Bottom: it has no left column, so `[layout] left` is listed under Right and moves there when changed.
import { signal, Text, View } from "nsh";
import { Button, IconButton, Modal, Muted, Pick, ds, palette, fs } from "@getorrery/app/ui";
import { screen } from "app/state.js";
import { commit, loadFileLayout, rowsNow } from "../panes.js";
import { place, shift, spot, type Row, type Spot } from "../arrange.js";

const GROUPS: [Spot, string, string?][] = [
  ["right", "Right", "A button on each session it applies to, in this order; it opens beside the terminal."],
  ["below", "Bottom"],
  ["hidden", "Hidden"],
];
/** Where a row is listed: a view placed left is a session's button too, after the right ones. */
const shownAt = (r: Row): Spot => (spot(r) === "left" ? "right" : spot(r));
const OPTIONS = [
  { value: "right", label: "Right" },
  { value: "below", label: "Bottom" },
  { value: "hidden", label: "Hidden" },
];

function Line(p: { row: Row; set: (to: Spot) => void; move: (by: -1 | 1) => void }) {
  const r = p.row;
  return (
    <View style={{ height: 36, flexDirection: "row", alignItems: "center", gap: 8, opacity: r.installed ? 1 : 0.55 }}>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.ink }}>{r.title}</Text>
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: fs.badge, color: palette.d }}>
          {r.installed ? r.key : "not installed: kept in the file as it is"}
        </Text>
      </View>
      {r.installed ? (
        <>
          <Pick options={OPTIONS} value={shownAt(r)} width={15} onChange={(v) => p.set(v as Spot)} />
          <IconButton icon="arrow-up" size={24} title="Earlier in its pane" onPress={() => p.move(-1)} />
          <IconButton icon="arrow-down" size={24} title="Later in its pane" onPress={() => p.move(1)} />
        </>
      ) : null}
    </View>
  );
}

export function LayoutDialog() {
  const rows = signal<Row[]>(rowsNow());
  let touched = false;
  // The views `[layout]` names that are not installed come with the file, when the host gives it.
  void loadFileLayout().then(() => {
    if (!touched) rows.set(rowsNow());
  });
  const edit = (next: Row[]) => {
    touched = true;
    rows.set(next);
  };
  const shut = () => screen.set(null);
  const save = () => {
    commit(rows(), "Layout saved to");
    shut();
  };
  return (
    <Modal title="Layout" size="md" onClose={shut} footer={[<Button text="Cancel" onPress={shut} />, <Button text="Save" kind="primary" onPress={save} />]}>
      {rows().length === 0 ? <Muted>No view goes in a pane yet: add one on the Add-ons screen.</Muted> : null}
      {GROUPS.map(([g, label, hint]) => {
        const list = rows().filter((r) => shownAt(r) === g);
        return list.length ? (
          <View style={{ gap: 2 }}>
            <Text style={{ fontSize: 12, fontWeight: "600", color: palette.d, letterSpacing: 0.5 }}>{label.toUpperCase()}</Text>
            {hint ? <Muted style={{ fontSize: 12 }}>{hint}</Muted> : null}
            {list.map((r) => (
              <Line row={r} set={(to) => edit(place(rows(), r.key, to))} move={(by) => edit(shift(rows(), r.key, by))} />
            ))}
          </View>
        ) : null;
      })}
    </Modal>
  );
}
