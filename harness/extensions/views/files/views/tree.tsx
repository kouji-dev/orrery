// The Files tree, beside the agent's tab: its folder, read a folder at a time as it is expanded. Return (or a
// double press) on a file opens it read-only in the File tab; r reads every open folder again. A watch on the
// folder reads the folder of whatever changed, so files the agent writes appear by themselves.

import { focused, openTab, setShared, watch, type Unwatch } from "@getorrery/app";
import { cleanup, computed, effect, keymap, signal, Text, Tree, View } from "@getorrery/app/ui";
import { isDir, loadDir, parentOf, serialByKey, toItems, type Listing, type Open } from "./files";

export default function Files() {
  const listings = signal(new Map<string, Listing>(), { equals: false });
  const expanded = signal<string[]>([]);
  const selected = signal<string | null>(null);
  // A string, so the tree starts again only when the folder changes, not on every change of the tab.
  const root = computed(() => focused()?.cwd);

  const read = serialByKey(async (dir) => {
    const l = await loadDir(dir);
    listings.update((m) => m.set(dir, l));
  });

  effect(() => {
    const cwd = root();
    if (!cwd) return;
    listings.set(new Map());
    expanded.set([]);
    void read(cwd);
    let unwatch: Unwatch | undefined;
    let gone = false;
    void watch(cwd, (path) => {
      const dir = parentOf(path);
      if (listings().has(dir)) void read(dir);
    }).then((r) => {
      if (!r.ok) return; // r still reads; a refusal shows on the read itself
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      gone = true;
      unwatch?.();
    });
  });

  const open = (path: string) => {
    const cwd = root();
    if (!cwd || path.includes("\0") || isDir(path, listings())) return;
    setShared("open", { path, root: cwd } satisfies Open);
    void openTab("file");
  };

  cleanup(
    keymap.bind(
      {
        r: () => {
          for (const dir of listings().keys()) void read(dir);
        },
      },
      { when: "notEditing" },
    ),
  );

  return <View style={{ flexGrow: 1, flexDirection: "column" }}>{body()}</View>;

  // A JSX expression redraws when the signals it reads change.
  function body() {
    const cwd = root();
    if (!cwd) return <Text>Open an agent to see its folder.</Text>;
    const top = listings().get(cwd);
    if (!top) return <Text>Reading the folder…</Text>;
    if (!top.ok)
      return (
        <View>
          <Text>{top.why}</Text>
          <Text>{top.fix}</Text>
        </View>
      );
    return (
      <View style={{ flexGrow: 1, flexDirection: "column" }}>
        <Tree
          style={{ flexGrow: 1 }}
          accessibilityLabel="Files"
          items={toItems(cwd, listings(), new Set(expanded()))}
          expanded={expanded()}
          selected={selected()}
          onExpandedChange={({ expanded: e }: { expanded: string[] }) => expanded.set(e)}
          onExpand={({ id }: { id: string }) => {
            if (!listings().has(id)) void read(id);
          }}
          onSelectedChange={({ selected: s }: { selected: string }) => selected.set(s)}
          onAction={({ id }: { id: string }) => open(id)}
        />
        <Text>enter open · r refresh</Text>
      </View>
    );
  }
}
