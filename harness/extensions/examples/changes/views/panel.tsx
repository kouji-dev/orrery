// The Changes panel: the focused agent's folder, staged and unstaged, with +/- per file, as a tree of folders
// or a flat list of paths (t, or a click on ` Tree  Flat `). The header names the branch and the file count.
// ↑/↓ moves through the unstaged rows, s stages the selected file, enter opens the selected file (or folds the
// selected folder), a click folds a folder or picks a file and a second click opens it, r reads again. Opening
// goes through the shell's `open-file`, answered by the Files extension. It reads again by itself when something
// in the folder changes (a watch on the node, so it works on another machine too).

import { focused, notify, watch, type Unwatch } from "@getorrery/app";
import { cleanup, effect, keymap, Muted, Row as UiRow, Scroll, signal, Text, Toggle, View } from "@getorrery/app/ui";
import { headText, HINTS, loadChanges, openFile, rowProps, rows, stage, type Load, type Row } from "./changes";

export default function Changes() {
  const state = signal<Load | undefined>(undefined);
  const selected = signal(0);
  // Per view, never saved: a new panel opens as a tree, every folder open.
  const flat = signal(false);
  const foldedStaged = signal<ReadonlySet<string>>(new Set());
  const foldedUnstaged = signal<ReadonlySet<string>>(new Set());
  // The row pressed last (`s:path`, `u:path`): a press on it again opens the file.
  let last: string | undefined;
  let busy = false;
  let again = false;

  // One git read at a time; changes that arrive meanwhile ask for one more read, not one each.
  async function refresh(cwd: string) {
    if (busy) {
      again = true;
      return;
    }
    busy = true;
    try {
      do {
        again = false;
        state.set(await loadChanges(cwd));
      } while (again);
    } finally {
      busy = false;
    }
    clamp();
  }

  const clamp = () => {
    const n = unstagedRows().length;
    if (selected() >= n) selected.set(Math.max(0, n - 1));
  };

  const changes = () => {
    const s = state();
    return s?.ok ? s.changes : { staged: [], unstaged: [], branch: "" };
  };
  const stagedRows = () => rows(changes().staged, !flat(), foldedStaged());
  const unstagedRows = () => rows(changes().unstaged, !flat(), foldedUnstaged());

  const fold = (folded: typeof foldedStaged, key: string) => {
    const next = new Set(folded());
    if (!next.delete(key)) next.add(key);
    folded.set(next);
    clamp();
  };
  const setFlat = (v: boolean) => {
    flat.set(v);
    clamp();
  };
  const open = async (row: Row) => {
    const cwd = focused()?.cwd;
    if (!cwd || row.dir) return;
    const why = await openFile(cwd, row.change);
    if (why) notify(why);
  };
  // A file row: the first press picks it (an unstaged one is selected), the second opens it.
  const press = (section: "s" | "u", row: Row, i: number) => {
    if (row.dir) {
      last = undefined;
      return fold(section === "s" ? foldedStaged : foldedUnstaged, row.key);
    }
    const id = `${section}:${row.change.path}`;
    if (last === id) {
      // Opened: the next press on it picks it again, as the first did.
      last = undefined;
      return void open(row);
    }
    last = id;
    if (section === "u") selected.set(i);
  };

  effect(() => {
    const cwd = focused()?.cwd;
    if (!cwd) return;
    let unwatch: Unwatch | undefined;
    let gone = false;
    void refresh(cwd);
    void watch(cwd, () => void refresh(cwd)).then((r) => {
      if (!r.ok) return; // the panel still reads on r; the refusal shows on the next read if it is git's
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      gone = true;
      unwatch?.();
    });
  });

  const unbind = keymap.bind(
    {
      up: () => selected.update((i) => Math.max(0, i - 1)),
      down: () => selected.update((i) => Math.min(unstagedRows().length - 1, i + 1)),
      t: () => setFlat(!flat()),
      enter: () => {
        const row = unstagedRows()[selected()];
        if (row?.dir) fold(foldedUnstaged, row.key);
        else if (row) void open(row);
      },
      r: () => {
        const cwd = focused()?.cwd;
        if (cwd) void refresh(cwd);
      },
      s: async () => {
        const cwd = focused()?.cwd;
        const row = unstagedRows()[selected()];
        if (!cwd || !row || row.dir) return;
        const path = row.change.path;
        const r = await stage(cwd, path);
        if (!r.ok) return state.set(r); // keep the reason on screen until r
        notify(`Staged ${path}`);
        void refresh(cwd);
      },
    },
    { when: "notEditing" },
  );
  cleanup(unbind);

  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      {focused() ? header() : null}
      <Scroll style={{ flexGrow: 1 }}>{focused() ? body() : <Text>Open an agent to see the changes in its folder.</Text>}</Scroll>
      <Muted>{` ${HINTS[0]}`}</Muted>
      <Muted>{` ${HINTS[1]}`}</Muted>
    </View>
  );

  // Pinned above the scroll: the toggle and `branch · n files`, once there is something to count.
  function header() {
    const s = state();
    if (!s?.ok) return null;
    const { staged, unstaged, branch } = s.changes;
    if (staged.length === 0 && unstaged.length === 0) return null;
    return (
      <View style={{ flexDirection: "row" }}>
        <Text>{" "}</Text>
        <Toggle options={["Tree", "Flat"]} value={flat() ? "Flat" : "Tree"} onChange={(v) => setFlat(v === "Flat")} />
        <View style={{ flexGrow: 1 }} />
        <Muted>{headText(branch, staged.length + unstaged.length)}</Muted>
      </View>
    );
  }

  // A JSX expression redraws when the signals it reads change; a function child of <If> would run once.
  function body() {
    const s = state();
    if (!s) return <Text>Reading git…</Text>;
    if (!s.ok)
      return (
        <View>
          <Text>{s.why}</Text>
          <Text>{s.fix}</Text>
        </View>
      );
    const { staged, unstaged } = s.changes;
    if (staged.length === 0 && unstaged.length === 0) return <Text>No changes.</Text>;
    const key = (r: Row) => (r.dir ? `d:${r.key}` : r.change.path);
    return (
      <View>
        {staged.length ? <Muted>{" Staged"}</Muted> : null}
        <Each of={stagedRows()} key={key}>
          {(r, i) => <UiRow {...rowProps(r(), false)} onPress={() => press("s", r(), i())} />}
        </Each>
        {unstaged.length ? <Muted>{" Unstaged"}</Muted> : null}
        <Each of={unstagedRows()} key={key}>
          {(r, i) => <UiRow {...rowProps(r(), i() === selected())} onPress={() => press("u", r(), i())} />}
        </Each>
      </View>
    );
  }
}
