// The Files tree, beside the agent's tab: its folder, read a folder at a time as it is expanded. Return (or a
// double press) on a file opens it in the File tab, to edit; r reads every open folder again. A watch on the
// folder reads the folder of whatever changed, so files the agent writes appear by themselves. Each row ends with
// its git status (M, A, ?, D, R, U), and a folder holding a change with ●; git is read again on every change and r.
// Other views open a file the same way with `run("open-file", [path, root, line])` (root defaults to the focused
// agent's folder); the command is served while this tree is shown.
//
// On the selected row (a right click on the desktop opens the same as a menu): n a new file, shift+n a new folder
// (in the selected folder, or beside the selected file), f2 rename, delete (asks first), y copy its path, o show it
// in the system's file manager, c collapse every folder.
//
// Limits:
// - Only inside the agent's folder: a path outside it is refused before anything runs.
// - A new folder, a rename, a delete, a copy and a reveal are the app's commands: an Orrery without them says so.
// - Reveal opens this computer's file manager: refused for an agent on another machine.
// - A delete is not undone: a folder goes with all it holds (no recycle bin).
// - A name holds no / or \: one level at a time.

import { focused, machines, notify, watch, type Unwatch } from "@getorrery/app";
import {
  Button,
  cleanup,
  computed,
  desktop,
  ds,
  effect,
  Empty,
  Field,
  Icon,
  IconButton,
  keymap,
  MenuList,
  MenuRow,
  MenuRule,
  Modal,
  Muted,
  Notice,
  palette,
  Section,
  signal,
  StatusMark,
  Text,
  Tree,
  untracked,
  View,
  type TreeEntry,
} from "@getorrery/app/ui";
import {
  badName,
  baseName,
  copyText,
  createFile,
  createFolder,
  isDir,
  join,
  loadDir,
  loadStatus,
  markOf,
  namesIn,
  NO_STATUS,
  openInTab,
  parentOf,
  relative,
  removePath,
  renamePath,
  revealPath,
  serialByKey,
  serveOpenFile,
  targetDir,
  toItems,
  type GitStatus,
  type Listing,
  type Problem,
} from "./files";

type Ask = { kind: "file" | "folder" | "rename"; dir: string; path?: string };

export default function Files() {
  const listings = signal(new Map<string, Listing>(), { equals: false });
  const expanded = signal<string[]>([]);
  const selected = signal<string | null>(null);
  const status = signal<GitStatus>(NO_STATUS);
  // A string, so the tree starts again only when the folder changes, not on every change of the tab.
  const root = computed(() => focused()?.cwd);
  const machine = computed(() => focused()?.machine ?? "local");
  /** The agent's machine is known and not connected. */
  const offline = computed(() => machines().some((m) => m.name === machine() && !m.connected));
  /** The name being typed: a new file or folder, or a rename. */
  const asking = signal<Ask | null>(null);
  const typed = signal("");
  const typedWhy = signal("");
  /** The path a delete asks about. */
  const deleting = signal<string | null>(null);
  /** The row menu, where it was asked (the desktop's right click). */
  const menu = signal<{ x: number; y: number } | null>(null);
  /** Why the last change failed. */
  const failure = signal<Problem | null>(null);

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

  const refresh = () => {
    for (const dir of listings().keys()) void read(dir);
    const cwd = root();
    if (cwd) void readStatus(cwd);
  };

  /** The selected row's path; none for a placeholder row. */
  const picked = () => {
    const s = untracked(selected);
    return s && !s.includes("\0") ? s : undefined;
  };

  const ask = (kind: Ask["kind"]) => {
    const cwd = untracked(root);
    menu.set(null);
    if (!cwd) return;
    const s = picked();
    if (kind === "rename" && !s) return notify("Select a file or folder to rename.");
    asking.set(kind === "rename" ? { kind, dir: parentOf(s!), path: s } : { kind, dir: targetDir(cwd, s, untracked(listings)) });
    typed.set(kind === "rename" ? baseName(s!) : "");
    typedWhy.set("");
    failure.set(null);
  };

  const submit = async () => {
    const a = untracked(asking);
    const cwd = untracked(root);
    if (!a || !cwd) return;
    const name = untracked(typed).trim();
    if (a.kind === "rename" && name === baseName(a.path!)) return asking.set(null);
    const why = badName(name, namesIn(a.dir, untracked(listings)).filter((n) => n !== (a.path ? baseName(a.path) : "")));
    if (why) return typedWhy.set(why);
    const r = a.kind === "file" ? await createFile(cwd, a.dir, name) : a.kind === "folder" ? await createFolder(cwd, a.dir, name) : await renamePath(cwd, a.path!, name);
    if (!r.ok) return typedWhy.set(`${r.why} ${r.fix}`);
    asking.set(null);
    const made = join(a.dir, name);
    // The folder it is in shows it: read again, and opened.
    void read(a.dir);
    if (a.dir !== cwd) expanded.update((e) => (e.includes(a.dir) ? e : [...e, a.dir]));
    selected.set(made);
    if (a.kind === "file") openInTab(made, cwd);
  };

  const askDelete = () => {
    menu.set(null);
    const s = picked();
    if (!s) return notify("Select a file or folder to delete.");
    deleting.set(s);
  };
  const remove = async () => {
    const p = untracked(deleting);
    const cwd = untracked(root);
    deleting.set(null);
    if (!p || !cwd) return;
    const r = await removePath(cwd, p);
    if (!r.ok) return failure.set(r);
    selected.set(null);
    void read(parentOf(p));
  };

  const copy = async () => {
    menu.set(null);
    const p = picked() ?? untracked(root);
    if (!p) return;
    const r = await copyText(p);
    // The path is said either way: it can be typed from the notice.
    notify(r.ok ? `Copied ${p}` : `${r.why} The path: ${p}`);
  };

  const reveal = async () => {
    menu.set(null);
    const p = picked() ?? untracked(root);
    if (!p) return;
    if (untracked(machine) !== "local") return notify(`Show in the file manager works on this computer only: this agent runs on ${untracked(machine)}.`);
    const r = await revealPath(p);
    if (!r.ok) failure.set(r);
  };

  const collapse = () => {
    menu.set(null);
    expanded.set([]);
  };

  cleanup(serveOpenFile(root));

  cleanup(
    keymap.bind(
      {
        r: () => refresh(),
        n: () => ask("file"),
        "shift+n": () => ask("folder"),
        f2: () => ask("rename"),
        delete: () => askDelete(),
        y: () => void copy(),
        o: () => void reveal(),
        c: () => collapse(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(
    keymap.bind(
      "escape",
      () => {
        if (untracked(menu)) menu.set(null);
        else if (untracked(deleting)) deleting.set(null);
        else asking.set(null);
      },
      { when: "always" },
    ),
  );
  // The question's key, only while it is asked: enter opens a file otherwise.
  effect(() => {
    if (!deleting()) return;
    cleanup(keymap.bind("enter", () => void remove(), { when: "always" }));
  });

  return (
    <View style={{ flexGrow: 1, flexDirection: "column" }}>
      {body()}
      {deleting() ? confirmDelete() : null}
      {menu() ? rowMenu() : null}
    </View>
  );

  // ── Pieces both drawings share ────────────────────────────────────────────

  /** The row where a name is typed, and why it cannot be. */
  function nameRow() {
    const a = asking();
    if (!a) return null;
    const label = a.kind === "file" ? "New file" : a.kind === "folder" ? "New folder" : `Rename ${baseName(a.path!)}`;
    const where = relative(untracked(root) ?? "", a.dir);
    return (
      <View style={{ flexDirection: "column", flexShrink: 0, gap: desktop ? 4 : 0, padding: desktop ? 8 : 0, ...(desktop ? { borderBottomWidth: 1, borderColor: ds.hair } : {}) }}>
        <Field
          label={a.kind === "rename" || a.dir === untracked(root) ? label : `${label} in ${where}`}
          autoFocus
          value={typed()}
          onChange={({ value }: { value: string }) => {
            typed.set(value);
            typedWhy.set("");
          }}
          onSubmit={() => void submit()}
          submitBehavior="submit"
          accessibilityLabel={label}
        />
        {typedWhy() ? <Text style={{ color: palette.er, fontSize: desktop ? 12 : undefined }}>{typedWhy()}</Text> : null}
        <Muted>enter save · esc cancel</Muted>
      </View>
    );
  }

  function confirmDelete() {
    const p = deleting()!;
    const folder = isDir(p, listings());
    return (
      <Modal
        title={`Delete ${baseName(p)}?`}
        width={desktop ? 400 : 40}
        onClose={() => deleting.set(null)}
        footer={[<Button text="Cancel" onPress={() => deleting.set(null)} />, <Button text="Delete" kind="danger" onPress={() => void remove()} />]}
      >
        <Text style={desktop ? { color: palette.d2 } : undefined}>
          {folder ? "The folder and everything in it are deleted. This cannot be undone." : "The file is deleted. This cannot be undone."}
        </Text>
        {desktop ? null : <Muted>enter delete · esc cancel</Muted>}
      </Modal>
    );
  }

  function rowMenu() {
    const m = menu()!;
    const s = picked();
    const local = machine() === "local";
    return (
      // A press anywhere else closes it.
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={() => menu.set(null)}>
        <MenuList width={200} style={{ position: "absolute", left: Math.max(0, m.x - 4), top: m.y }}>
          <MenuRow text="New file" icon="file" keys="n" onPress={() => ask("file")} />
          <MenuRow text="New folder" icon="folder" keys="⇧n" onPress={() => ask("folder")} />
          <MenuRule />
          <MenuRow text="Rename" icon="rename" keys="f2" disabled={!s} onPress={() => ask("rename")} />
          <MenuRow text="Delete" icon="trash" keys="del" danger disabled={!s} onPress={askDelete} />
          <MenuRule />
          <MenuRow text="Copy path" icon="copy" keys="y" onPress={() => void copy()} />
          <MenuRow text="Show in file manager" icon="folder-open" keys="o" disabled={!local} onPress={() => void reveal()} />
          <MenuRule />
          <MenuRow text="Refresh" icon="refresh" keys="r" onPress={() => (menu.set(null), refresh())} />
          <MenuRow text="Collapse all" icon="chevron-up" keys="c" onPress={collapse} />
        </MenuList>
      </View>
    );
  }

  function problems() {
    const f = failure();
    return f ? <Notice kind="er" text={`${f.why} ${f.fix}`} /> : null;
  }

  // A JSX expression redraws when the signals it reads change.
  function body() {
    if (desktop) return deskBody();
    const cwd = root();
    if (!cwd) return <Text>Open an agent to see its folder.</Text>;
    if (offline()) return <Text>{`${machine()} is not connected. Connect it in Machines, then press r.`}</Text>;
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
        {nameRow()}
        {problems()}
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
        <Muted numberOfLines={1}>enter open · n file · N folder · f2 rename · del delete · y copy path · o reveal · c collapse · r refresh</Muted>
      </View>
    );
  }

  /** The desktop's tree (the board's file tree): rows in points, a folder or file icon, the git mark at the end. */
  function deskBody() {
    const cwd = root();
    const quiet = (text: string, action?: any) => (
      <View style={{ padding: 16, gap: 10, alignItems: "flex-start" }}>
        <Text style={{ color: palette.d }}>{text}</Text>
        {action ?? null}
      </View>
    );
    if (!cwd) return quiet("Open an agent to see its folder.");
    if (offline())
      return (
        <View style={{ padding: 10, gap: 8, alignItems: "flex-start" }}>
          <Notice kind="at" text={`${machine()} is not connected.`} />
          <Text style={{ color: palette.d2 }}>Connect it in Machines, then try again.</Text>
          <Button text="Try again" onPress={refresh} />
        </View>
      );
    const top = listings().get(cwd);
    if (!top) return quiet("Reading the folder…");
    if (!top.ok)
      return (
        <View style={{ padding: 10, gap: 8, alignItems: "flex-start" }}>
          <Notice kind="er" text={top.why} />
          <Text style={{ color: palette.d2 }}>{top.fix}</Text>
          <Button text="Try again" onPress={refresh} />
        </View>
      );
    const row = (e: TreeEntry) => {
      const name = e.label.replace(/\/$/, "");
      const open = expanded().includes(e.id);
      const on = selected() === e.id;
      const bad = e.disabled && name.startsWith("✗");
      return (
        <View
          onContextMenu={(ev: any) => {
            if (!e.disabled) selected.set(e.id);
            menu.set({ x: ev?.pagePosition?.x ?? 0, y: ev?.pagePosition?.y ?? 0 });
          }}
          hoverStyle={{ backgroundColor: on ? palette.sel : palette.chip }}
          style={{ height: 26, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 8 + 14 * e.depth, paddingRight: 10, backgroundColor: on ? palette.sel : "transparent", cursor: e.disabled ? "default" : "pointer" }}
        >
          <Text style={{ width: 10, fontSize: 10, color: palette.dd }}>{e.folder ? (open ? "▾" : "▸") : ""}</Text>
          {e.disabled ? null : <Icon name={e.folder ? "folder" : "file"} size={14} tone={e.folder ? "d" : "dd"} />}
          <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, color: bad ? palette.er : e.disabled ? palette.dd : on ? palette.ink : e.folder ? palette.ink : palette.d2 }}>{name}</Text>
          <StatusMark mark={markOf(e, cwd, status())} />
        </View>
      );
    };
    const tools = (
      <View style={{ flexDirection: "row", gap: 2 }}>
        <IconButton icon="file" size={24} title="New file (n)" onPress={() => ask("file")} />
        <IconButton icon="folder" size={24} title="New folder (shift+n)" onPress={() => ask("folder")} />
        <IconButton icon="chevron-up" size={24} title="Collapse all (c)" onPress={collapse} />
        <IconButton icon="refresh" size={24} title="Refresh (r)" onPress={refresh} />
      </View>
    );
    return (
      <View style={{ flexGrow: 1, flexDirection: "column", backgroundColor: ds.panel }}>
        <Section title={baseName(cwd)} right={tools} />
        {nameRow()}
        {failure() ? <View style={{ padding: 8 }}>{problems()}</View> : null}
        {top.entries.length === 0 ? (
          <Empty text="This folder is empty" icon="folder" body="Files the agent writes appear here." action={<Button text="New file" icon="plus" onPress={() => ask("file")} />} />
        ) : (
          <Tree
            style={{ flexGrow: 1, flexBasis: 0 }}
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
            renderItem={row}
          />
        )}
      </View>
    );
  }
}
