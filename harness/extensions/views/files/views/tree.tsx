// The Files tree, beside the agent's tab: its folder, read a folder at a time as it is expanded. Return (or a
// double press) on a file opens it in the File tab, to edit; r reads every open folder again. A watch on the
// folder reads the folder of whatever changed, so files the agent writes appear by themselves. Each row ends with
// its git status (M, A, ?, D, R, U), and a folder holding a change with ●; git is read again on every change and r.
// Other views open a file the same way with `run("open-file", [path, root])` (root defaults to the focused
// agent's folder); the command is served while this tree is shown.

import { focused, watch, type Unwatch } from "@getorrery/app";
import { cleanup, computed, effect, keymap, Muted, Section, signal, Text, Tree, View } from "@getorrery/app/ui";
import {
  baseName,
  isDir,
  loadDir,
  loadStatus,
  markOf,
  NO_STATUS,
  openInTab,
  parentOf,
  serialByKey,
  serveOpenFile,
  toItems,
  type GitStatus,
  type Listing,
} from "./files";

export default function Files() {
  const listings = signal(new Map<string, Listing>(), { equals: false });
  const expanded = signal<string[]>([]);
  const selected = signal<string | null>(null);
  const status = signal<GitStatus>(NO_STATUS);
  // A string, so the tree starts again only when the folder changes, not on every change of the tab.
  const root = computed(() => focused()?.cwd);

  const read = serialByKey(async (dir) => {
    const l = await loadDir(dir);
    listings.update((m) => m.set(dir, l));
  });
  const readStatus = serialByKey(async (cwd) => status.set(await loadStatus(cwd)));

  effect(() => {
    const cwd = root();
    if (!cwd) return;
    listings.set(new Map());
    expanded.set([]);
    status.set(NO_STATUS);
    void read(cwd);
    void readStatus(cwd);
    let unwatch: Unwatch | undefined;
    let gone = false;
    void watch(cwd, (path) => {
      const dir = parentOf(path);
      if (listings().has(dir)) void read(dir);
      void readStatus(cwd);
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
    if (!cwd || isDir(path, listings())) return;
    openInTab(path, cwd);
  };

  cleanup(serveOpenFile(root));

  cleanup(
    keymap.bind(
      {
        r: () => {
          for (const dir of listings().keys()) void read(dir);
          const cwd = root();
          if (cwd) void readStatus(cwd);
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
        {/* The header alone: Section takes no style, so a Tree inside it could not grow. */}
        <Section title={baseName(cwd)} />
        <Tree
          style={{ flexGrow: 1 }}
          accessibilityLabel="Files"
          items={toItems(cwd, listings())}
          expanded={expanded()}
          selected={selected()}
          onExpandedChange={({ expanded: e }: { expanded: string[] }) => expanded.set(e)}
          onExpand={({ id }: { id: string }) => {
            if (!listings().has(id)) void read(id);
          }}
          onSelectedChange={({ selected: s }: { selected: string }) => selected.set(s)}
          onAction={({ id }: { id: string }) => open(id)}
          mark={(e) => markOf(e, cwd, status())}
        />
        <Muted>enter open · r refresh</Muted>
      </View>
    );
  }
}
