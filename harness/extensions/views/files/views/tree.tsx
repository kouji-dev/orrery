// The Files tree, beside the agent's tab: its folder, read a folder at a time as it is expanded. Return (or a
// double press) on a file opens it in the tab's Files pane, to edit; r reads every open folder again. A watch on the
// folder reads the folder of whatever changed, so files the agent writes appear by themselves. Each row ends with
// its git status (M, A, ?, D, R, U), and a folder holding a change with ●; git is read again on r, and after a change
// at most once a second while changes keep coming (the last one always read); a change inside a folder shown as
// ignored reads none.
// Other views open a file the same way with `run("open-file", [path, root, line])` (root defaults to the focused
// agent's folder); the command is served while this tree is shown. On the desktop each name takes its git colour
// (a folder the strongest of what it holds, with a count); one press on a changed file opens Changes on it
// (`setShared("changes", { path })`, which the shell hears), a double press opens any file in a tab (press.ts).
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
// - While changes keep coming (a build), a mark can trail its change by up to a second.
// - A name holds no / or \: one level at a time.
//
// The desktop also has, above the tree:
// - A filter (`/` gives it the keys, esc clears it then gives the keys back): the files whose path holds the typed
//   letters in order, with their folders opened and the letters marked, from the whole folder as git lists it (what
//   .gitignore names is left out); at most 500 drawn, then how many more. Not a repository: the folders read so far.
// - Drag to move: a file or a folder dragged onto a folder (or a file's row: its folder; below the rows: the root)
//   moves there, the folder marked while it is aimed at; a closed folder opens after 600 ms under it; esc cancels.
//   The move can be undone from the note it leaves for 10 s.
// Their limits:
// - The filter's list is git's, read when it is first typed and after each change the watch sees; a list over the
//   node's 4 MiB output is cut, and the tree says so. No filter in a terminal.
// - A drop never writes over an entry: a name the folder already holds is refused, with why.
// - A drag stays inside the tree: it cannot leave the view's own window, nor drop on an agent's prompt.
// - A file open in a tab keeps its old path after a move: the tab says it is gone; open it again from the tree.

import { focused, machines, notify, setShared, watch, type Unwatch } from "@getorrery/app";
import * as appApi from "@getorrery/app";
import {
  Button,
  cleanup,
  computed,
  desktop,
  ds,
  effect,
  Empty,
  Loading,
  Field,
  focusRing,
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
  radius,
  SearchField,
  Section,
  signal,
  StatusMark,
  Text,
  tone,
  Tree,
  untracked,
  View,
  type TreeEntry,
} from "@getorrery/app/ui";
import * as kit from "@getorrery/app/ui";

// An app from before file icons (0.30.15 and older) has no `FileIcon`: a named import would stop the view there.
const FileIcon: (p: { name: string; size?: number }) => any = (kit as any).FileIcon ?? (() => <Icon name="file" size={14} tone="d" />);
import {
  badName,
  baseName,
  deleteQuestion,
  copyText,
  createFile,
  createFolder,
  inside,
  isDir,
  join,
  samePath,
  listedFolder,
  loadDir,
  loadStatus,
  markOf,
  namesIn,
  NO_STATUS,
  gather,
  openInPane,
  parentOf,
  relative,
  deletePath,
  renamePath,
  revealPath,
  serialByKey,
  dropFolder,
  moveTarget,
  movePath,
  type Spot,
  serveOpenFile,
  targetDir,
  gitPath,
  reachable,
  rowGit,
  toItems,
  type GitStatus,
  type Mark,
  type RowGit,
  type Listing,
  type Problem,
} from "./files";
import { serveActions } from "./actions";
import { pressDo, pressGate } from "./press";
import { filterPaths, listAll, listedPaths, matchTree, segments, type FileList } from "./filter";
import { inIgnoredFolder, paced } from "./treewatch";

type Ask = { kind: "file" | "folder" | "rename"; dir: string; path?: string };
/** git marks the file (changed, added, untracked…): the mark its row shows. */
const changedFile = (path: string, cwd: string, s: GitStatus) => !!markOf({ id: path, folder: false }, cwd, s);

/** A row's name in its git colour (the board's `--vcs-*`); none keeps the plain one. */
export function gitColour(state: RowGit["state"]): string | undefined {
  const t = ({ A: "ok", M: "ch", R: "ch", D: "d", U: "at", "?": "d", "!": "dd" } as const)[state as Exclude<RowGit["state"], "">];
  return t ? tone(t) : undefined;
}

export default function Files() {
  // The row menu, published as `files.file` (decision 0190 §5): other extensions add items to it with
  // `[[menu]] on = "files.file"`; each is given the row's path, whether it is a folder, and the session's folder.
  // An app from before named menus has no `publishMenu`: the menu is the tree's own items alone there.
  const fileMenu = typeof appApi.publishMenu === "function" ? appApi.publishMenu("file", { path: "string", folder: "boolean", root: "string" }) : null;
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
  /** Why the trash failed for the path being deleted: the question then asks to delete it for good. */
  const trashFailed = signal<Problem | null>(null);
  /** The row menu, where it was asked (the desktop's right click). */
  const menu = signal<{ x: number; y: number } | null>(null);
  /** Why the last change failed. */
  const failure = signal<Problem | null>(null);
  /** The filter's text, and every file of the folder (git's list) it searches; null until it is first typed. */
  const query = signal("");
  const everything = signal<FileList | null>(null);
  /** A move done a moment ago, which Undo takes back. */
  const moved = signal<{ from: string; to: string } | null>(null);

  const read = serialByKey(async (dir) => {
    const l = await loadDir(dir);
    // A file written, not added or removed: the same listing draws nothing again.
    if (JSON.stringify(l) !== JSON.stringify(untracked(listings).get(dir))) listings.update((m) => m.set(dir, l));
  });
  /** False once git said the folder is no repository: a change there reads no status (`r` asks again). */
  let repo = true;
  const readStatus = serialByKey(async (cwd) => {
    const s = await loadStatus(cwd);
    repo = s !== NO_STATUS;
    status.set(s);
  });

  effect(() => {
    const cwd = root();
    if (!cwd) return;
    listings.set(new Map());
    expanded.set([]);
    status.set(NO_STATUS);
    everything.set(null);
    void read(cwd);
    void readStatus(cwd);
    let unwatch: Unwatch | undefined;
    let gone = false;
    repo = true;
    // git status at most once a second while changes keep coming (a build), the last change always read.
    const statusAgain = paced(() => void readStatus(cwd));
    /** A change since the last flush may move a mark: one outside every folder shown as ignored. */
    let marks = false;
    // One read a window, not one an event: the tree runs while it is not shown, and follows any session's folder.
    const changed = gather(300, (dirs) => {
      for (const d of dirs) if (d) void read(d);
      if (repo && marks) statusAgain.poke();
      marks = false;
      // The filter's list is read again when it is next looked at.
      if (untracked(everything)) everything.set(null);
    });
    void watch(cwd, (path) => {
      // The watched folder itself: the node lost changes (a build outran the watch), so every open folder is read.
      if (samePath(path.replace(/\/+$/, ""), cwd.replace(/[\\/]+$/, ""))) {
        marks = true;
        for (const k of untracked(listings).keys()) changed.add(k);
      } else {
        marks ||= !inIgnoredFolder(path, cwd, untracked(status));
        changed.add(listedFolder(path, untracked(listings)) ?? "");
      }
    }).then((r) => {
      if (!r.ok) return; // r still reads; a refusal shows on the read itself
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      gone = true;
      changed.stop();
      statusAgain.stop();
      unwatch?.();
    });
  });

  /** Return, a double press, or Open: the file in a tab of its own. */
  const open = (path: string) => {
    const cwd = untracked(root);
    if (!cwd || isDir(path, untracked(listings))) return;
    void openInPane(path, cwd);
  };
  /** A changed file shown in Changes (the shell opens the Changes view that takes a path; none: nothing opens). */
  const changes = (path: string) => {
    const cwd = untracked(root);
    if (cwd && changedFile(path, cwd, untracked(status))) setShared("changes", { path, at: Date.now() });
  };

  // The desktop's press: one on a changed file opens Changes once no second press came; two open the file.
  const gate = pressGate();
  cleanup(gate.cancel);
  let tree: { focus?: () => void } | undefined;
  const pressRow = (e: TreeEntry, clicks: number) => {
    const cwd = untracked(root);
    if (e.disabled || !cwd) return;
    selected.set(e.id);
    // The row takes the press from the Tree: the keys go on from here, as after the Tree's own press.
    tree?.focus?.();
    const did = pressDo(e.folder, changedFile(e.id, cwd, untracked(status)), clicks);
    if (did === "toggle") {
      gate.cancel();
      // Filtered, every folder shown is open.
      if (filtered()) return;
      const was = untracked(expanded);
      expanded.set(was.includes(e.id) ? was.filter((x) => x !== e.id) : [...was, e.id]);
      if (!untracked(listings).has(e.id)) void read(e.id);
      return;
    }
    gate.press(e.id, clicks, did === "changes" ? () => changes(e.id) : undefined, () => open(e.id));
  };

  const refresh = () => {
    everything.set(null);
    const cwd = root();
    if (!cwd) return;
    // Only folders still reached from the root are read: a deleted one is dropped here, and listed no more.
    const live = reachable(cwd, untracked(listings));
    listings.update((m) => {
      for (const k of [...m.keys()]) if (!live.has(k)) m.delete(k);
      return m;
    });
    expanded.update((e) => e.filter((x) => live.has(x)));
    for (const dir of untracked(listings).keys()) void read(dir);
    void readStatus(cwd);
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
    if (a.kind === "file") void openInPane(made, cwd);
  };

  const askDelete = () => {
    menu.set(null);
    const s = picked();
    if (!s) return notify("Select a file or folder to delete.");
    trashFailed.set(null);
    deleting.set(s);
  };
  const remove = async () => {
    const p = untracked(deleting);
    const cwd = untracked(root);
    const forGood = untracked(trashFailed);
    deleting.set(null);
    trashFailed.set(null);
    if (!p || !cwd) return;
    const r = await deletePath(cwd, p, !!forGood);
    // The trash failed and nothing was deleted: the same question asks again, to delete for good.
    if (!r.ok && "retry" in r) {
      trashFailed.set(r);
      return deleting.set(p);
    }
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
    if (untracked(machine) !== "local") return notify(`Show in the file manager works on this computer only: this session runs on ${untracked(machine)}.`);
    const r = await revealPath(p);
    if (!r.ok) failure.set(r);
  };

  const collapse = () => {
    menu.set(null);
    expanded.set([]);
  };

  // ── The filter ────────────────────────────────────────────────────────────

  let listing = false;
  effect(() => {
    const cwd = root();
    if (!desktop || !cwd || !query().trim() || everything() || listing) return;
    listing = true;
    void listAll(cwd).then((r) => {
      listing = false;
      if (untracked(root) === cwd) everything.set(r);
    });
  });
  const filtered = computed(() => {
    const q = query().trim();
    const cwd = root();
    if (!desktop || !q || !cwd) return null;
    const all = everything();
    const { matches, more } = filterPaths(all?.ok ? all.paths : listedPaths(cwd, listings()), q);
    return { ...matchTree(cwd, matches), more, capped: !!all?.ok && all.capped, note: all ? (all.ok ? "" : all.why) : "Searching the folder…" };
  });
  let filterField: { focus?: () => void; blur?: () => void } | undefined;
  let filterFocused = false;

  // ── Drag to move (pointer-based: HTML5 drag never fires here) ────────────

  const dragged = signal<{ path: string; folder: boolean } | null>(null);
  const pointer = signal({ x: 0, y: 0 });
  /** The folder a drop lands in now. */
  const aimed = signal<string | null>(null);
  /** Each row drawn, measured when a drag starts and after a folder opens under it. */
  const rows = new Map<string, { ref: any; folder: boolean }>();
  let spots: Spot[] = [];
  let measuring: Promise<void> = Promise.resolve();
  const measure = () =>
    (measuring = Promise.all(
      [...rows.entries()].map(([id, r]) =>
        Promise.resolve(r.ref?.measure?.()).then(
          (m: any) => (m?.pagePosition ? { id, folder: r.folder, y: m.pagePosition.y, h: m.bounds?.size?.height ?? 0 } : null),
          () => null,
        ),
      ),
    ).then((l) => void (spots = l.filter((x): x is Spot => !!x && x.h > 0))));
  const placeOf = (e: any) => ({ x: Number(e?.pageX ?? e?.nativeEvent?.pageX ?? 0), y: Number(e?.pageY ?? e?.nativeEvent?.pageY ?? 0) });
  let hover: { id: string; timer: ReturnType<typeof setTimeout> } | undefined;
  const stopHover = () => {
    if (hover) clearTimeout(hover.timer);
    hover = undefined;
  };
  cleanup(stopHover);
  const aim = () => {
    const cwd = untracked(root);
    if (!cwd || !untracked(dragged)) return;
    const y = untracked(pointer).y;
    aimed.set(dropFolder(spots, y, cwd));
    // A closed folder under the pointer opens after 600 ms, and the rows below it move: measured again.
    const s = spots.find((r) => r.folder && y >= r.y && y < r.y + r.h);
    if (s?.id === hover?.id) return;
    stopHover();
    if (!s || untracked(expanded).includes(s.id)) return;
    hover = {
      id: s.id,
      timer: setTimeout(() => {
        hover = undefined;
        expanded.update((e) => (e.includes(s.id) ? e : [...e, s.id]));
        if (!untracked(listings).has(s.id)) void read(s.id);
        setTimeout(() => void measure().then(aim), 100);
      }, 600),
    };
  };
  const endDrag = (drop: boolean) => {
    const d = untracked(dragged);
    const at = untracked(pointer);
    dragged.set(null);
    aimed.set(null);
    stopHover();
    if (!drop || !d) return;
    // Where it lands is read once the rows are measured (a short drag can end before).
    void measuring.then(() => {
      const cwd = untracked(root);
      if (cwd) void moveInto(d.path, dropFolder(spots, at.y, cwd));
    });
  };
  let undoTimer: ReturnType<typeof setTimeout> | undefined;
  cleanup(() => undoTimer && clearTimeout(undoTimer));
  const moveInto = async (from: string, into: string) => {
    const cwd = untracked(root);
    if (!cwd) return;
    const t = moveTarget(cwd, from, into, untracked(listings));
    if (!t) return;
    if ("why" in t) return failure.set({ why: t.why, fix: "" });
    const r = await movePath(cwd, from, t.to);
    if (!r.ok) return failure.set(r);
    failure.set(null);
    void read(parentOf(from));
    void read(into);
    if (into !== cwd) expanded.update((e) => (e.includes(into) ? e : [...e, into]));
    selected.set(t.to);
    moved.set({ from, to: t.to });
    if (undoTimer) clearTimeout(undoTimer);
    undoTimer = setTimeout(() => moved.set(null), 10_000);
  };
  const undo = async () => {
    const m = untracked(moved);
    const cwd = untracked(root);
    moved.set(null);
    if (!m || !cwd) return;
    const r = await movePath(cwd, m.to, m.from);
    if (!r.ok) return failure.set(r);
    void read(parentOf(m.to));
    void read(parentOf(m.from));
    selected.set(m.from);
  };

  cleanup(serveOpenFile(root));
  // The described actions an agent runs (`orrery command run files.<id>`, views/actions.ts): here because this surface is always loaded.
  cleanup(
    serveActions({
      shown: () => untracked(root),
      reveal: (path) => {
        const cwd = untracked(root);
        if (!cwd) return;
        const dirs: string[] = [];
        for (let d = parentOf(path); !samePath(d, cwd) && inside(cwd, d); d = parentOf(d)) dirs.push(d);
        expanded.update((e) => [...e, ...dirs.filter((d) => !e.includes(d))]);
        for (const d of dirs) if (!untracked(listings).has(d)) void read(d);
        query.set("");
        selected.set(path);
      },
      changed: (dir) => void read(dir),
    }),
  );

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
        // The desktop: space shows the selected changed file in Changes (return opens it, the Tree's action).
        ...(desktop ? { space: () => void (picked() && changes(picked()!)), "/": () => filterField?.focus?.() } : {}),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(
    keymap.bind(
      "escape",
      () => {
        if (untracked(dragged)) endDrag(false);
        else if (untracked(menu)) menu.set(null);
        else if (untracked(deleting)) deleting.set(null);
        else if (filterFocused) {
          // Esc clears the filter, then gives the keys back to the tree.
          if (untracked(query)) query.set("");
          else tree?.focus?.();
        } else if (untracked(asking)) asking.set(null);
        else if (untracked(query)) query.set("");
      },
      { when: "always" },
    ),
  );
  // The question's key, only while it is asked: enter opens a file otherwise.
  effect(() => {
    if (!deleting()) return;
    cleanup(keymap.bind("enter", () => void remove(), { when: "always" }));
  });

  const ready = computed(deskReady);
  /** The agent's folder as read, as a word: "" not yet, "empty", "full", or "✗why\0fix". */
  const topState = computed(() => {
    const cwd = root();
    const l = cwd ? listings().get(cwd) : undefined;
    return !l ? "" : l.ok ? (l.entries.length ? "full" : "empty") : `✗${l.why}\0${l.fix}`;
  });
  const hasGit = computed(() => status() !== NO_STATUS);

  // Made once, outside the expressions that redraw: typing in it never makes it again (it would lose the keys).
  const filterRow = desktop ? (
    <View style={{ display: ready() ? "flex" : "none", flexShrink: 0, paddingHorizontal: 8, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
      <SearchField
        ref={(r: any) => (filterField = r ?? undefined)}
        value={query()}
        onChange={({ value }: { value: string }) => query.set(value)}
        onFocus={() => (filterFocused = true)}
        onBlur={() => (filterFocused = false)}
        placeholder="Filter files (/)"
        accessibilityLabel="Filter files"
      />
    </View>
  ) : null;
  // Always there, off screen until a drag: made again, a drag's row would be made again too and the drag end.
  const ghost = desktop ? (
    <View
      style={{
        position: "absolute",
        left: dragged() ? pointer().x + 12 : -8192,
        top: pointer().y + 8,
        height: 26,
        flexDirection: "row",
        alignItems: "center",
        gap: 7,
        paddingHorizontal: 9,
        borderRadius: radius.sm,
        borderWidth: 1,
        borderColor: ds.hair2,
        backgroundColor: ds.elev,
        boxShadow: ds.shadow,
      }}
    >
      <Icon name={dragged()?.folder ? "folder" : "file"} size={12} tone="d" />
      <Text style={{ numberOfLines: 1, fontSize: 13, fontWeight: "500", color: palette.ink }}>{baseName(dragged()?.path ?? "")}</Text>
      <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.ac }}>{aimed() ? `into ${baseName(aimed()!)}` : ""}</Text>
    </View>
  ) : null;

  return (
    // Held to the pane (`flexBasis: 0`, `minHeight: 0`): sized by its rows instead, the tree never ran out of room,
    // so it never scrolled and the rows below the pane were out of reach.
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column", ...(desktop ? { backgroundColor: ds.panel } : {}) }}>
      {desktop ? deskHead() : null}
      {filterRow}
      {body()}
      {deleting() ? confirmDelete() : null}
      {menu() ? rowMenu() : null}
      {ghost}
    </View>
  );

  /** The desktop's tree is there to show (an agent's folder, connected and read): the header and the filter show. */
  function deskReady() {
    const cwd = root();
    return !!cwd && !offline() && listings().get(cwd)?.ok === true;
  }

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
    const q = deleteQuestion(baseName(p), isDir(p, listings()), trashFailed() ?? undefined);
    return (
      <Modal
        title={q.title}
        size="sm"
        width={40}
        onClose={() => deleting.set(null)}
        footer={[<Button text="Cancel" kind="ghost" onPress={() => deleting.set(null)} />, <Button text={q.go} kind="danger" onPress={() => void remove()} />]}
      >
        <Text style={desktop ? { color: palette.d2 } : undefined}>{q.text}</Text>
        {desktop ? null : <Muted>enter delete · esc cancel</Muted>}
      </Modal>
    );
  }

  /** What other extensions add to `files.file` for the row `path`: one rule, then their items, icon then text. */
  function addedRows(path: string | null | undefined, folder: boolean, cwd: string) {
    if (!fileMenu || !path) return null;
    const subject = { path, folder, root: cwd };
    const list = fileMenu.items(subject);
    if (!list.length) return null;
    const choose = (i: (typeof list)[number]) => {
      menu.set(null);
      void fileMenu.run(i, subject).then((r) => {
        if (!r.ok) notify("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);
      });
    };
    return [<MenuRule />, ...list.map((i) => <MenuRow text={i.title} icon={i.icon || "puzzle"} keys={i.stopped ? "stopped" : undefined} onPress={() => choose(i)} />)];
  }

  function rowMenu() {
    const m = menu()!;
    const s = picked();
    const local = machine() === "local";
    const cwd = root() ?? "";
    const file = !!s && !isDir(s, listings());
    const changed = file && changedFile(s!, cwd, status());
    return (
      // A press anywhere else closes it.
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={() => menu.set(null)}>
        <MenuList width={200} style={{ position: "absolute", left: Math.max(0, m.x - 4), top: m.y }}>
          {desktop ? <MenuRow text="Open" icon="file" keys="enter" disabled={!file} onPress={() => (menu.set(null), open(s!))} /> : null}
          {desktop ? <MenuRow text="Open changes" icon="git" keys="space" disabled={!changed} onPress={() => (menu.set(null), changes(s!))} /> : null}
          {desktop ? <MenuRule /> : null}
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
          {addedRows(s, !file, cwd)}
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
    if (!cwd) return <Text>Open a session to see its folder.</Text>;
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
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        {/* The header alone: Section takes no style, so a Tree inside it could not grow. */}
        <Section title={baseName(cwd)} />
        {nameRow()}
        {problems()}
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
          mark={(e) => markOf(e, cwd, status())}
        />
        <Muted numberOfLines={1}>enter open · n file · N folder · f2 rename · del delete · y copy path · o reveal · c collapse · r refresh</Muted>
      </View>
    );
  }

  /** The desktop's header: the folder's name and its tools, once the folder is read. */
  function deskHead() {
    if (!ready()) return null;
    const tools = (
      <View style={{ flexDirection: "row", gap: 2 }}>
        <IconButton icon="file" size={24} title="New file (n)" onPress={() => ask("file")} />
        <IconButton icon="folder" size={24} title="New folder (shift+n)" onPress={() => ask("folder")} />
        <IconButton icon="chevron-up" size={24} title="Collapse all (c)" onPress={collapse} />
        <IconButton icon="refresh" size={24} title="Refresh (r)" onPress={refresh} />
      </View>
    );
    return <Section title={baseName(root() ?? "")} right={tools} />;
  }

  /** The Move note: what moved where, and Undo for 10 s. */
  function undoBar() {
    const m = moved()!;
    const cwd = root() ?? "";
    const into = parentOf(m.to);
    return (
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexShrink: 0, paddingHorizontal: 10, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d2 }}>{`Moved ${baseName(m.to)} to ${into === cwd ? baseName(cwd) : relative(cwd, into)}`}</Text>
        <Button text="Undo" size="sm" onPress={() => void undo()} />
      </View>
    );
  }

  /** The desktop's tree (the board's file tree): rows in points, a folder or file icon, the git mark at the end. */
  function deskBody() {
    const cwd = root();
    // The kit's states, centred in the pane.
    const quiet = (icon: string | undefined, text: string, body?: string, action?: any, tone?: "error") => (
      <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
        <Empty icon={icon} text={text} body={body} action={action} tone={tone} />
      </View>
    );
    const again = <Button text="Try again" size="sm" onPress={refresh} />;
    if (!cwd) return quiet("folder", "Open a session to see its folder.");
    if (offline()) return quiet(undefined, `${machine()} is not connected.`, "Connect it in Machines, then try again.", again, "error");
    // The folder's state as a word: what it holds redraws the Tree's items alone, never this body (a drag's row stays).
    const state = topState();
    if (!state)
      return (
        <View style={{ padding: 12 }}>
          <Loading text="Reading the folder…" rows={6} />
        </View>
      );
    if (state.startsWith("✗")) {
      const [why, fix] = state.slice(1).split("\0");
      return quiet(undefined, why, fix, again, "error");
    }
    const f = filtered();
    // shortcut: the row is drawn here until the kit's Tree row takes a per-entry git state (plan 61 T4); then
    // `git={(e) => rowGit(...)}` replaces `row` and the colours below.
    const pad = (depth: number) => 10 + 14 * depth;
    /** A placeholder under a folder: the note and bars of one being read, the reason one failed, an empty one. */
    const placeholder = (e: TreeEntry) => {
      const [dir, kind] = e.id.split("\0");
      const left = pad(e.depth) + 16;
      if (kind.startsWith("skel"))
        return (
          <View style={{ height: 22, justifyContent: "center", paddingLeft: left + 18 }}>
            <View style={{ height: 6, borderRadius: radius.pill, width: [0, 96, 74, 112][Number(kind.slice(4))], backgroundColor: palette.chip }} />
          </View>
        );
      if (kind === "✗")
        return (
          <View style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: left, paddingRight: 8 }}>
            <Icon name="alert" size={13} color={palette.at} />
            <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d2 }}>{`Could not read ${baseName(dir)}/: ${e.label.replace(/^✗ /, "")}`}</Text>
            <Button text="Try again" size="sm" onPress={() => void read(dir)} />
          </View>
        );
      return (
        <View style={{ height: 22, justifyContent: "center", paddingLeft: left }}>
          <Text style={{ numberOfLines: 1, fontSize: 12, fontStyle: "italic", color: palette.d }}>{kind === "empty" ? "Empty folder" : "Loading…"}</Text>
        </View>
      );
    };
    const row = (e: TreeEntry) => {
      if (e.disabled) return placeholder(e);
      const name = e.label.replace(/\/$/, "");
      const git = () => rowGit(gitPath(cwd, e.id), e.folder, status());
      const on = () => selected() === e.id;
      const target = () => e.folder && aimed() === e.id;
      const marked = f?.marks.get(e.id);
      return (
        // A press stays a press; past 6 points the row is dragged (pointer-based: HTML5 drag never fires here).
        <View
          ref={(r: any) => (r ? rows.set(e.id, { ref: r, folder: e.folder }) : rows.delete(e.id))}
          onMoveShouldSetResponder={(_ev: any, g: any) => Math.hypot(g?.dx ?? 0, g?.dy ?? 0) > 6}
          onResponderTerminationRequest={() => false}
          onResponderGrant={(ev: any) => {
            gate.cancel();
            pointer.set(placeOf(ev));
            dragged.set({ path: e.id, folder: e.folder });
            void measure().then(aim);
            // True: the Tree's scroll keeps out of the drag.
            return true;
          }}
          onResponderMove={(ev: any) => {
            pointer.set(placeOf(ev));
            aim();
          }}
          onResponderRelease={() => endDrag(true)}
          onResponderTerminate={() => endDrag(false)}
          style={{ flexShrink: 0, opacity: dragged()?.path === e.id ? 0.45 : 1 }}
        >
          <View
            accessibilityLabel={name}
            onPress={(ev: any) => pressRow(e, ev?.clicks ?? 1)}
            onContextMenu={(ev: any) => {
              selected.set(e.id);
              menu.set({ x: ev?.pagePosition?.x ?? 0, y: ev?.pagePosition?.y ?? 0 });
            }}
            focusVisibleStyle={focusRing()}
            hoverStyle={{ backgroundColor: on() || target() ? palette.sel : palette.chip }}
            style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: pad(e.depth), paddingRight: 10, borderRadius: 4, borderWidth: 1, borderColor: target() ? palette.pri : "transparent", backgroundColor: on() || target() ? palette.sel : "transparent", cursor: "pointer" }}
          >
            {e.folder ? <Icon name={f || expanded().includes(e.id) ? "chevron-down" : "chevron-right"} size={12} color={palette.dd} /> : <View style={{ width: 12, flexShrink: 0 }} />}
            {e.folder ? <Icon name={f || expanded().includes(e.id) ? "folder-open" : "folder"} size={14} tone="d" /> : <FileIcon name={name} size={16} />}
            <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontSize: 13, color: gitColour(git().state) ?? (e.folder || on() ? palette.ink : palette.d2), textDecorationLine: git().state === "D" ? "line-through" : "none" }}>
              {marked?.length ? segments(name, marked).map((s) => (s.on ? <Text style={{ color: palette.ac, fontWeight: "700" }}>{s.text}</Text> : <Text>{s.text}</Text>)) : name}
            </Text>
            {git().add ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.ok }}>{`+${git().add}`}</Text> : null}
            {git().del ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.er }}>{`-${git().del}`}</Text> : null}
            {git().count ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{`${git().count}`}</Text> : null}
            {!e.folder && git().state && git().state !== "!" ? <StatusMark mark={git().state as Mark} /> : null}
          </View>
        </View>
      );
    };
    const common = {
      ref: (r: any) => (tree = r ?? undefined),
      style: { flexGrow: 1, flexBasis: 0 },
      accessibilityLabel: "Files",
      onSelectedChange: ({ selected: s }: { selected: string }) => selected.set(s),
      onAction: ({ id }: { id: string }) => open(id),
      renderItem: row,
    };
    /** What the filter shows: the matches, or why none, and how many it left out. */
    const found = () => {
      const q = query().trim();
      if (!f!.items.length)
        return (
          <Empty
            text="No file matches"
            icon="search"
            body={`Nothing in ${baseName(cwd)} has the letters of "${q}" in order in its path.${f!.note ? ` ${f!.note}` : ""}`}
            action={<Button text="Clear filter" onPress={() => query.set("")} />}
          />
        );
      const said = [f!.more ? `${f!.more} more: type more to narrow` : "", f!.capped ? "The folder's list was cut: not every file was searched." : "", f!.note].filter(Boolean).join(" · ");
      return (
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
          <Tree {...common} items={f!.items} expanded={f!.folders} selected={selected()} />
          {said ? <Text style={{ numberOfLines: 2, flexShrink: 0, paddingHorizontal: 10, paddingVertical: 6, fontSize: 12, color: palette.d }}>{said}</Text> : null}
        </View>
      );
    };
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        {nameRow()}
        {failure() ? <View style={{ padding: 8 }}>{problems()}</View> : null}
        {moved() ? undoBar() : null}
        {f ? (
          found()
        ) : state === "empty" ? (
          <Empty text="This folder is empty" icon="folder" body="Files written in it appear here." action={<Button text="New file" icon="plus" onPress={() => ask("file")} />} />
        ) : (
          // Outlined while a drag aims at the folder itself (below the rows).
          <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, borderWidth: 1, borderColor: dragged() && aimed() === cwd ? palette.pri : "transparent" }}>
            <Tree
              {...common}
              items={toItems(cwd, listings(), true)}
              expanded={expanded()}
              selected={selected()}
              onExpandedChange={({ expanded: e }: { expanded: string[] }) => expanded.set(e)}
              onExpand={({ id }: { id: string }) => {
                if (!untracked(listings).has(id)) void read(id);
              }}
            />
          </View>
        )}
        <View style={{ height: 26, flexShrink: 0, alignItems: "center", justifyContent: "center", borderTopWidth: 1, borderColor: ds.hair }}>
          <Text style={{ numberOfLines: 1, fontSize: 11, color: palette.d2 }}>{hasGit() ? "click: changes · double-click: open" : "click: select · double-click: open"}</Text>
        </View>
      </View>
    );
  }
}
