// The Changes panel: the focused agent's folder, staged and unstaged, with +/- per file.
// ↑/↓ moves through the unstaged files, s stages the selected one, r reads again. It reads again by itself
// when something in the folder changes (a watch on the node, so it works on another machine too).

import { focused, notify, watch, type Unwatch } from "@getorrery/app";
import { cleanup, effect, keymap, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { countsText, loadChanges, stage, type FileChange, type Load } from "./changes";

const MARK: Record<FileChange["kind"], string> = {
  modified: "M",
  added: "A",
  deleted: "D",
  renamed: "R",
  copied: "C",
  type: "T",
  untracked: "?",
  conflict: "U",
};

function Row(props: { change: FileChange; selected: boolean }) {
  const c = props.change;
  const name = c.from ? `${c.path} ← ${c.from}` : c.path;
  return (
    <View style={{ flexDirection: "row", gap: 1 }}>
      <Text>{props.selected ? "›" : " "}</Text>
      <Text>{MARK[c.kind]}</Text>
      <Text style={{ flex: 1 }}>{name}</Text>
      <Text>{countsText(c)}</Text>
    </View>
  );
}

export default function Changes() {
  const state = signal<Load | undefined>(undefined);
  const selected = signal(0);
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
    const n = unstaged().length;
    if (selected() >= n) selected.set(Math.max(0, n - 1));
  }

  const unstaged = () => {
    const s = state();
    return s?.ok ? s.changes.unstaged : [];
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
      down: () => selected.update((i) => Math.min(unstaged().length - 1, i + 1)),
      r: () => {
        const cwd = focused()?.cwd;
        if (cwd) void refresh(cwd);
      },
      s: async () => {
        const cwd = focused()?.cwd;
        const file = unstaged()[selected()];
        if (!cwd || !file) return;
        const r = await stage(cwd, file.path);
        if (!r.ok) return state.set(r); // keep the reason on screen until r
        notify(`Staged ${file.path}`);
        void refresh(cwd);
      },
    },
    { when: "notEditing" },
  );
  cleanup(unbind);

  return (
    <Scroll style={{ flex: 1 }}>
      {focused() ? body() : <Text>Open an agent to see the changes in its folder.</Text>}
    </Scroll>
  );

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
          const { staged } = s.changes;
          if (staged.length === 0 && unstaged().length === 0) return <Text>No changes.</Text>;
          return (
            <View style={{ gap: 1 }}>
              <Text>Staged ({staged.length})</Text>
              <Each of={staged} key={(c) => c.path}>
                {(c) => <Row change={c()} selected={false} />}
              </Each>
              <Text>Unstaged ({unstaged().length})</Text>
              <Each of={unstaged()} key={(c) => c.path}>
                {(c, i) => <Row change={c()} selected={i() === selected()} />}
              </Each>
              <Text>s stage · ↑↓ move · r refresh</Text>
            </View>
          );
  }
}
