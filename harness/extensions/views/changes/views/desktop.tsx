// The Changes dialog on the desktop (the board's `changes-dialog`; the shell draws its frame and title row). It only
// shows what changed, nothing of git's machinery. Left: "N changes +a −b", the Tree / Flat switch, then every changed
// file once (staged and unstaged edits of a file are one row) in the kit's tree rows: names in git colours, a folder's
// count, the file's `+a −b`. Right: the picked file against the last commit (Unified or Side by side) with Open in a
// tab; a binary file, a large diff and a failure each say so, and a file over 4 MB shows git's patch or opens in Files. A comment goes on a line or several (the + beside it, a
// press on its number, a drag over the numbers): the app's threads (decision 0217), drawn between the lines, their circle on
// the file's row. A row's menu (a right click, or shift+F10 on the picked file; the arrows walk it) discards a file's changes (asked first; the file as it was goes to the trash). No
// staging, commit or conflict handling: those are the terminal's or the agent's. Opened on a file (from Files: `props().path`), that file is picked once listed.

import { notify, props, setStored, stored, type Mark } from "@getorrery/app";
// By namespace: an app before decision 0217 has no `threads`, and naming it would stop Changes from loading there.
import * as app from "@getorrery/app";
import * as kit from "@getorrery/app/ui";
import {
  batch,
  Button,
  cleanup,
  Close,
  computed,
  cutMiddle,
  ds,
  effect,
  Empty,
  Field,
  Icon,
  IconButton,
  keymap,
  List,
  Loading,
  MenuList,
  MenuRow,
  MenuRule,
  Modal,
  Notice,
  palette,
  Seg,
  signal,
  Splitter,
  strongest,
  Text,
  TreeRow,
  untracked,
  VCS_LETTER,
  tip,
  View,
  ViewBar,
  type GitState,
} from "@getorrery/app/ui";
import {
  badFileName,
  deleteAsk,
  deleteFile,
  deskRows,
  discard,
  discardAsk,
  GIT,
  grouped,
  headState,
  LIST_MIN,
  listWidth,
  loadHeadSides,
  mergedChanges,
  nextItem,
  openFile,
  openOutside,
  phase,
  renameFile,
  revealFile,
  rowMark,
  spotsOf,
  stagedApart,
  sums,
  tooLarge,
  type FileChange,
  type Question,
  type Sides,
} from "./changes";
import { controller, diffLayout, handedChange, listForm } from "./controller";
import { DiffPane, type Notes } from "./diffpane";

/** The app's comments; none in an older app: no + and no circle there. */
const threads = (app as { threads?: typeof app.threads }).threads;
type Side = "old" | "new";
type Point = { x: number; y: number };

type Confirm = Question & { run: () => void };
/** An older app's kit has no `Kept`: the same there. */
const Kept = (kit as { Kept?: typeof kit.Kept }).Kept ?? ((p: { on: boolean; style?: any; children?: any }) => <View style={{ ...(p.style ?? {}), display: p.on ? "flex" : "none" }}>{p.children}</View>);
type MenuItem = { text: string; icon: string; danger?: boolean; disabled?: boolean; run: () => void };
type DeskRow = ReturnType<typeof deskRows>[number];
type DirRow = Extract<DeskRow, { dir: true }>;
type FileRow = Extract<DeskRow, { dir: false }>;
/** What a row shows of a change: a file git does not track yet is a new file, as an added one (A, green). */
const shownAs = (k: FileChange["kind"]): GitState => (GIT[k] === "untracked" ? "added" : GIT[k]);
type DirInfo = { inside: FileChange[]; state: GitState | undefined };
/** The same change read twice: every field is a word or a text. */
const sameSides = (a: Sides, b: Sides) => (Object.keys({ ...a, ...b }) as (keyof Sides)[]).every((k) => a[k] === b[k]);
const NO_DIR: DirInfo = { inside: [], state: undefined };
/** One line of the list pane, in order, with a key that stays while it does. */
type Entry = { k: string; t: "dir"; r: DirRow; d: DirInfo } | { k: string; t: "file"; r: FileRow };
type Of<T extends Entry["t"]> = Extract<Entry, { t: T }>;
/** A recycled cell's entry as one kind: while the cell turns into another kind it keeps the last, so a row being
 * replaced never reads a field its new entry lacks. */
const keep = <T extends Entry["t"]>(e: () => Entry, t: T) => computed<Of<T>>((prev) => (e().t === t ? (e() as Of<T>) : prev!));
/** Scrolls a `List` so item `i` is in the middle, only when it is out of view (`scrollToIndex` always moves). */
// shortcut: rows counted at `size` each (the list's estimate), so a row at the very edge may count as out; measure rows if that shows.
async function reveal(list: any, i: number, size: number) {
  const [m, at] = await Promise.all([list.measure(), list.measureScrollPosition()]);
  const rows = Math.floor((m?.bounds?.size?.height ?? 0) / size);
  if (at && i > at.index && i < at.index + rows - 1) return;
  list.scrollToIndex({ index: i, viewPosition: 0.5 });
}

/** Every folder's files and colour (`src/`: each file whose path starts with it), once per change. */
function dirInfo(files: FileChange[]) {
  const m = new Map<string, FileChange[]>();
  for (const c of files)
    for (let i = c.path.indexOf("/"); i >= 0; i = c.path.indexOf("/", i + 1)) {
      const k = c.path.slice(0, i + 1);
      const inside = m.get(k);
      if (inside) inside.push(c);
      else m.set(k, [c]);
    }
  const out = new Map<string, DirInfo>();
  for (const [k, inside] of m) out.set(k, { inside, state: strongest(inside.map((c) => shownAs(c.kind))) });
  return out;
}

export default function DesktopChanges() {
  /** The picked file's path. */
  const pick = signal<string | undefined>(undefined);
  const sides = signal<Sides | "reading" | undefined>(undefined);
  /** Large diffs the person asked to see anyway (paths). */
  const shown = signal<ReadonlySet<string>>(new Set());
  const g = controller((dir) => readSides(dir));
  const { state, busy, problem, cwd, changes, refresh, reading, run } = g;
  const list = listForm();
  const folded = signal<ReadonlySet<string>>(new Set());
  const layout = diffLayout();
  const confirm = signal<Confirm | undefined>(undefined);

  /** Every changed file once, against the last commit. */
  const all = computed(() => mergedChanges(changes().staged, changes().unstaged));
  const picked = (): FileChange | undefined => {
    const p = pick();
    return p === undefined ? undefined : all().find((c) => c.path === p);
  };
  /** A large change not asked for yet: drawn folded, its sides never read. */
  const isFolded = (p: string) => {
    const c = picked();
    return !!c && tooLarge(c) && !shown().has(p);
  };
  /** The read under way: one that another read, or another folder, overtook writes nothing. */
  let turn = 0;
  /** What the change shown was read from (`headState`). */
  let readFrom: string | undefined;
  async function readSides(dir: string) {
    const mine = ++turn;
    const c = picked();
    const p = pick();
    if (!c || !p || isFolded(p)) return sides.set(undefined);
    if (!sides()) sides.set("reading");
    const at = await headState(dir, c);
    if (mine !== turn) return;
    // Another file changed: this one's two texts, up to 4 MB each, are not read again.
    if (at.key && at.key === readFrom && typeof sides() === "object") return;
    const s = await loadHeadSides(dir, c, at);
    if (mine !== turn) return;
    readFrom = s.ok ? at.key : undefined;
    // The same texts again (a read after a change elsewhere) keep the drawn diff: a new one is highlighted anew.
    const was = sides();
    if (!(typeof was === "object" && sameSides(was, s))) sides.set(s);
  }
  /** Asked for by hand: everything is read, whatever the file's time says. */
  const reread = () => {
    readFrom = undefined;
    void refresh();
  };
  function choose(p: string) {
    // In one: the file before never meets this one's comments, nor this one the file before's texts.
    batch(() => {
      pick.set(p);
      sides.set(undefined);
    });
    const dir = cwd();
    if (dir) void readSides(dir);
  }
  /** The session's threads on files, by the file. */
  const marks = computed(() => {
    const m = new Map<string, Mark[]>();
    for (const t of threads?.of() ?? [])
      if ("file" in t.place) {
        const path = String(t.place.file);
        m.set(path, [...(m.get(path) ?? []), t]);
      }
    return m;
  });
  const here = () => marks().get(pick() ?? "") ?? [];
  /** The picked file's two texts; none while they are read, when they cannot be, and for a patch alone (it takes no comment). */
  const whole = () => {
    const s = sides();
    return typeof s === "object" && s.ok && s.patch === undefined ? s : undefined;
  };
  /** The picked file's threads where they stand now; one that cannot be found is counted over the diff. */
  const spots = computed(() => {
    const s = whole();
    return threads && s ? spotsOf(here(), s, threads.find) : [];
  });
  /** Where the pointer is: a press on a line's number does not say. */
  let pointer: Point | undefined;
  /** Opens the app's box for lines `start` to `end` (from 0) of the picked file, at the press. */
  const comment = async (side: Side, start: number, end: number, at?: Point) => {
    const p = pick();
    const s = whole();
    if (!threads || !p || !s) return;
    const r = await threads.write(threads.place(p, side === "old" ? s.old : s.new, [Math.min(start, end) + 1, Math.max(start, end) + 1], side), at ?? pointer);
    if (!r.ok) notify("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : `The comment box did not open: ${r.error}`);
  };
  // A press only picks, however many times: the file opens from the button over its change (`openPicked`).
  const press = (file: FileChange) => {
    if (pick() === file.path) return;
    pressed = file.path;
    choose(file.path);
  };
  // The row's menu (a right click, or shift+F10 on the picked file); `at` is the item the arrows are on.
  const menu = signal<{ x: number; y: number; file: FileChange; at: number } | undefined>(undefined);
  const naming = signal<FileChange | undefined>(undefined);
  const newName = signal("");
  const nameWhy = signal("");
  // A pick is a git path in the folder it was made in: a folder change drops it, what was drawn for it and what was
  // asked about it (the handed-file effect below picks the new folder's first file once its list is read).
  effect(() => {
    cwd();
    turn++;
    pick.set(undefined);
    sides.set(undefined);
    menu.set(undefined);
    naming.set(undefined);
    confirm.set(undefined);
  });
  const openMenu = (ev: any, file: FileChange) => {
    press(file);
    menu.set({ x: ev?.pagePosition?.x ?? 0, y: ev?.pagePosition?.y ?? 0, file, at: -1 });
  };
  /** shift+F10: the picked file's menu beside its row, the first item ready for the arrows. */
  // shortcut: the row's place is counted at the list's 22-point estimate; measure the row if a menu lands off it.
  const menuByKey = async () => {
    const c = picked();
    if (!c || !lst) return;
    const i = entries().findIndex((e) => e.k === `f:${c.path}`);
    const [m, top] = await Promise.all([lst.measure(), lst.measureScrollPosition()]);
    const h = m?.bounds?.size?.height ?? 0;
    const y = (m?.pagePosition?.y ?? 0) + Math.min(Math.max(0, (i - (top?.index ?? 0)) * 22 + 22), Math.max(0, h - 22));
    menu.set({ x: (m?.pagePosition?.x ?? 0) + 40, y, file: c, at: 0 });
  };
  /** up / down: the next file in the list, folders passed over. */
  const step = (by: 1 | -1) => {
    const fs = entries().filter((e): e is Of<"file"> => e.t === "file");
    const i = fs.findIndex((e) => e.r.change.path === pick());
    const next = fs[Math.min(fs.length - 1, Math.max(0, i < 0 ? 0 : i + by))];
    if (next) choose(next.r.change.path);
  };
  const arrow = (by: 1 | -1) => {
    const m = menu();
    if (m) return menu.set({ ...m, at: nextItem(menuItems(m.file).map((it) => (it === "rule" ? null : !!it.disabled)), m.at, by) });
    if (!naming() && !confirm()) step(by);
  };
  /** A file command that changes nothing git lists: said only when it fails. */
  const outside = (file: FileChange, what: (dir: string, c: FileChange) => Promise<{ ok: true } | { ok: false; why: string; fix: string }>) => {
    const dir = cwd();
    if (dir) void what(dir, file).then((r) => !r.ok && notify(`${r.why} ${r.fix}`.trim()));
  };
  const deleteOne = (c: FileChange) =>
    void g.ask(
      c,
      {
        question: (_there, failed) => deleteAsk(c, failed),
        act: (d, forGood) => deleteFile(d, c, forGood),
        label: "Deleting…",
        done: (trashed) => (trashed ? `Moved ${c.path} to the trash` : `Deleted ${c.path}`),
      },
      confirm.set,
    );
  const discardOne = (c: FileChange) =>
    void g.ask(
      c,
      {
        look: { discard: true, head: true },
        question: (there, failed) => discardAsk(c, { there, staged: stagedApart(changes(), c.path), failed }),
        act: (d, forGood) => discard(d, c, { head: true, forGood }),
        label: "Discarding…",
        done: (trashed) => `Discarded the changes to ${c.path}${trashed ? ": the file as it was is in the trash" : ""}`,
      },
      confirm.set,
    );
  const rename = () => {
    const c = naming();
    if (!c) return;
    const why = badFileName(newName());
    if (why) return nameWhy.set(why);
    naming.set(undefined);
    if (newName().trim() !== c.path.slice(c.path.lastIndexOf("/") + 1)) void run("Renaming…", (d) => renameFile(d, c, newName()), `Renamed to ${newName().trim()}`);
  };
  const openPicked = (file: FileChange) => {
    const dir = cwd();
    if (dir) void openFile(dir, file).then((why) => why && notify(why));
  };
  const fold = (key: string) => {
    const next = new Set(folded());
    if (!next.delete(key)) next.add(key);
    folded.set(next);
  };
  // A file handed over (`{ path, at }`: the shell opened this dialog on it, from Files) is picked once its change is
  // listed, each hand-over once; with none, the first file is, so the right side is never empty.
  let handed = 0;
  effect(() => {
    const h = props() as { path?: unknown; at?: unknown };
    const files = all();
    const at = Number(h.at) || 0;
    let next: string | undefined;
    if (typeof h.path === "string" && h.path && at !== handed) {
      next = handedChange(changes(), h.path)?.path;
      if (next) handed = at;
    }
    if (!next && !untracked(picked)) next = files[0]?.path;
    if (next) untracked(() => choose(next!));
  });

  // Each opening of the dialog (the shell stamps `at`) reads git again: a change the watch missed shows. Not the
  // opening this view started on: its first read is that one.
  let opened = Number((untracked(props) as { at?: unknown }).at) || 0;
  effect(() => {
    const at = Number((props() as { at?: unknown }).at) || 0;
    if (at && at !== opened) {
      opened = at;
      void refresh();
    }
  });

  cleanup(
    keymap.bind(
      {
        r: reread,
        t: () => list.pick(list.form() === "tree" ? "flat" : "tree"),
        escape: () => (menu() ? menu.set(undefined) : naming() ? naming.set(undefined) : confirm() ? confirm.set(undefined) : undefined),
        // The arrows walk the open menu's items, else the files; nothing while a question is up.
        up: () => arrow(-1),
        down: () => arrow(1),
        enter: () => {
          const m = menu();
          const it = m && menuItems(m.file)[m.at];
          if (!m || !it || it === "rule" || it.disabled) return;
          menu.set(undefined);
          it.run();
        },
        "shift+f10": () => (menu() || naming() || confirm() ? undefined : void menuByKey()),
      },
      { when: "notEditing" },
    ),
  );

  // Nothing but the kit's Loading at the full size until the folder's first answer: no list drawn small, then
  // jumping when it arrives. A computed: a new status (same phase) keeps the list and its scroll.
  const now = computed(() => phase(cwd(), state()));
  // What fills the dialog, as one word: the list below is built again only when it changes, keeping its scroll.
  const fill = computed(() => (now() !== "ready" ? now() : !state()?.ok ? "failed" : all().length ? "list" : "clean"));
  // What the right side shows, as one word: with the picked file, all that makes it anew. New texts of the same file
  // reach the diff drawn, which keeps its place (`DiffStay`), its marked lines and its unfolded threads.
  const shows = computed(() => {
    const p = pick();
    const s = sides();
    if (!p || !picked()) return "none";
    if (isFolded(p)) return "folded";
    if (!s || s === "reading") return "reading";
    return !s.ok ? "failed" : s.patch === undefined ? "texts" : "patch";
  });
  /** The last change read that can be drawn: another file's is never drawn, its pane is gone by then. */
  const drawn = computed<Extract<Sides, { ok: true }> | undefined>((prev) => {
    const s = sides();
    return typeof s === "object" && s.ok ? s : prev;
  });
  const notes: Notes | undefined = threads ? { at: spots, add: comment, draw: note, over: (at) => void (pointer = at) } : undefined;
  const content = computed(() => right(shows(), pick() ?? ""));
  // The whole pane as one flat list (folders and files), built once per change of the files, the form or a fold. Each
  // entry carries what its row draws (a folder's files and colour), so a row does O(1) work and never walks the files.
  const entries = computed(() => {
    const files = all();
    const dirs = list.form() === "tree" ? dirInfo(files) : undefined;
    return deskRows(files, list.form(), folded()).map((r): Entry => (r.dir ? { k: `d:${r.key}`, t: "dir", r, d: dirs?.get(r.key) ?? NO_DIR } : { k: `f:${r.change.path}`, t: "file", r }));
  });
  // A file picked other than by a press on its row (handed over, or the first after a read) is scrolled
  // into view, its folders unfolded first. `lst` is set once the List answers: nsh's other copies never do.
  let lst: any;
  let pressed: string | undefined;
  const showPick = () => {
    const p = pick();
    if (!p) return;
    if (list.form() === "tree" && [...folded()].some((k) => p.startsWith(k))) folded.set(new Set([...folded()].filter((k) => !p.startsWith(k))));
    const i = entries().findIndex((e) => e.k === `f:${p}`);
    if (lst && i >= 0) reveal(lst, i, 22).catch(() => {});
  };
  effect(() => {
    const own = pick() === pressed;
    pressed = undefined;
    if (!own) untracked(showPick);
  });
  // The list's width: what this drawing dragged it to, else the one kept across restarts (`stored("listWidth")`), fitted
  // to the room there is now. Only the list's style reads it, so a move lays the panes out and makes no row again.
  const room = signal(0);
  const dragged = signal<number | undefined>(undefined);
  const width = () => listWidth(dragged() ?? stored("listWidth"), room());
  // shortcut: a drag the system cancels sends no end, so the next one starts from its width; reset it here if the kit's Splitter gains a start.
  let from: number | undefined;
  const resize = (dx: number) => {
    from ??= width();
    const w = Math.round(listWidth(Math.max(LIST_MIN, from + dx), room()));
    if (w !== width()) dragged.set(w);
  };
  const resized = () => {
    const moved = from !== undefined && width() !== from;
    from = undefined;
    if (moved)
      void setStored("listWidth", width()).then((r) => {
        if (!r.ok) notify(`The list keeps this width until Changes closes, but it was not saved: ${"refused" in r ? `${r.refused.why}. ${r.refused.fix}` : r.error}`);
      });
  };
  // Made once, the list included: nsh runs a child expression again whenever a signal it reads changes, and a list
  // made there is made anew. The `List` makes only the rows near the viewport and recycles them as it scrolls: a cell
  // is built again only when its entry's kind changes; otherwise its row reads the new entry through getters.
  const listPane = (
    <Kept on={fill() === "list"} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "row" }}>
      {/* `.ss-clist`: the list beside the diff, as wide as the border between them was dragged (`listWidth`). */}
      <View style={{ width: width(), flexShrink: 0, flexDirection: "column" }}>
        {head()}
        <List
          ref={(r: any) => void r?.measure?.().then(() => ((lst = r), untracked(showPick)), () => {})}
          style={{ flexGrow: 1, flexBasis: 0 }}
          contentStyle={{ paddingTop: 2, paddingBottom: 6 }} each={entries()} keyExtractor={(e: Entry) => e.k} estimatedItemSize={22}>
          {(e: () => Entry) => {
            const t = computed(() => e().t);
            return <View style={{ flexDirection: "column" }}>{t() === "file" ? fileRow(keep(e, "file")) : dirRow(keep(e, "dir"))}</View>;
          }}
        </List>
      </View>
      <Splitter vertical onDrag={resize} onEnd={resized} />
      {/* `.ss-cdiff` */}
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", backgroundColor: ds.well }}>
        {bar()}
        {content()}
      </View>
    </Kept>
  );
  return (
    <View
      onLayout={(e: { bounds?: { size?: { width: number } } }) => room.set(e?.bounds?.size?.width ?? room())}
      style={{ flexGrow: 1, flexDirection: "column", backgroundColor: ds.panel }}
    >
      {notices()}
      {fill() === "loading" ? (
        <View style={{ flexGrow: 1, flexBasis: 0, paddingHorizontal: 12, paddingVertical: 8 }}>
          <Loading text="Reading git…" rows={6} />
        </View>
      ) : fill() === "none" ? (
        <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
          <Empty icon="branch" text="No session open" />
        </View>
      ) : fill() === "failed" ? (
        failed()
      ) : fill() === "clean" ? (
        <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
          <Empty
            icon="check-circle"
            text="No changes"
            action={<Button size="sm" text="Refresh" onPress={() => void refresh()} />}
          />
        </View>
      ) : null}
      {listPane}
      {confirmSheet()}
      {rowMenu()}
      {nameSheet()}
    </View>
  );

  function failed() {
    const s = state();
    if (!s || s.ok) return null;
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
        <Empty tone="error" text={s.why} body={s.fix} action={<Button size="sm" text="Try again" onPress={() => void refresh()} />} />
      </View>
    );
  }

  /** What runs now (a rename, a delete) and the last failure (the words and the fix). */
  function notices() {
    const p = problem();
    if (!busy() && !p) return null;
    return (
      <View style={{ flexDirection: "column", gap: 6, padding: 8, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair }}>
        {busy() ? <Notice kind="info" text={busy()} /> : null}
        {p ? (
          <View style={{ flexDirection: "row", alignItems: "flex-start", gap: 4 }}>
            <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, gap: 4 }}>
              <Notice kind="er" text={p.why} />
              <Text style={{ fontSize: 12, color: palette.d2 }}>{p.fix}</Text>
            </View>
            <Close onPress={() => problem.set(undefined)} />
          </View>
        ) : null}
      </View>
    );
  }

  /** `+a −b` in the add and delete colours, mono. */
  function addDel(t: { add: number; del: number }, size = 12) {
    return (
      <Text style={{ fontFamily: ds.mono, fontSize: size }}>
        <Text style={{ color: palette.ok }}>{`+${t.add} `}</Text>
        <Text style={{ color: palette.er }}>{`−${t.del}`}</Text>
      </Text>
    );
  }

  /** `.ss-clhead`: 34 high, "N changes +a −b", Refresh (as the Files tree's; its ring while git reads), the Tree / Flat switch. */
  function head() {
    const n = all().length;
    return (
      <ViewBar style={{ gap: 8, paddingRight: 8 }}>
        <Text style={{ fontSize: 12, color: palette.d2 }}>{`${n} ${n === 1 ? "change" : "changes"}`}</Text>
        {addDel(sums(all()))}
        <View style={{ flexGrow: 1 }} />
        <IconButton icon="refresh" size="sm" title={reading() ? "Reading the changes…" : "Refresh (r)"} label="Refresh" busy={reading()} onPress={reread} />
        <Seg
          label="List layout"
          options={[
            { value: "tree", icon: "branch", label: "Tree" },
            { value: "flat", icon: "menu", label: "Flat" },
          ]}
          value={list.form()}
          onChange={(v) => list.pick(v === "flat" ? "flat" : "tree")}
        />
      </ViewBar>
    );
  }

  /** A folder: its colour and count come with its entry; a press folds it. */
  function dirRow(e: () => Of<"dir">) {
    const r = () => e().r;
    const d = () => e().d;
    return (
      <TreeRow
        label={r().name.replace(/\/$/, "")}
        depth={r().depth}
        folder
        open={r().open}
        git={{ state: d().state, count: d().inside.length }}
        plainName
        onPress={() => fold(r().key)}
      />
    );
  }

  /** A file: name, hint (Flat), git colour and counts; a press picks it, a right click opens its menu. */
  function fileRow(e: () => Of<"file">) {
    const c = () => e().r.change;
    const mark = () => rowMark(marks().get(c().path));
    return (
      <View onContextMenu={(ev: any) => openMenu(ev, c())} style={{ flexDirection: "row", alignItems: "center", backgroundColor: pick() === c().path ? palette.sel : "transparent" }}>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <TreeRow
            label={e().r.name}
            hint={e().r.hint}
            depth={e().r.depth}
            git={{ state: shownAs(c().kind), add: c().added ?? 0, del: c().deleted ?? 0 }}
            plainName
            selected={pick() === c().path}
            onPress={() => void press(c())}
          />
        </View>
        {mark() ? (
          <View style={{ flexShrink: 0, paddingRight: 6 }}>
            <kit.ThreadMark of={mark()!} size={17} onPress={() => void press(c())} />
          </View>
        ) : null}
      </View>
    );
  }

  /** Over the diff: the file's path, letter and counts, Open in a tab, Unified / Side by side. */
  function bar() {
    const c = picked();
    if (!c) return null;
    const name = c.path.replace(/\/$/, "");
    // UX C21: the path cut in its middle, the whole as its tooltip.
    const full = c.from ? `${c.from} → ${name}` : name;
    const cut = c.from ? `${cutMiddle(c.from, 40)} → ${cutMiddle(name, 40)}` : cutMiddle(name, 60);
    const st = shownAs(c.kind);
    const ink = st === "added" ? palette.ok : st === "conflicted" ? palette.at : st === "deleted" || st === "untracked" ? palette.d : palette.ch;
    return (
      <ViewBar style={{ gap: 8, paddingRight: 10, backgroundColor: ds.panel }}>
        <Icon name="file" size={14} />
        <Text tooltip={tip(cut === full ? undefined : full)} style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, fontFamily: ds.mono, fontSize: 13, color: ink, textDecorationLine: st === "deleted" ? "line-through" : "none" }}>
          {cut}
        </Text>
        <Text style={{ fontFamily: ds.mono, fontSize: 11, fontWeight: "600", color: ink }}>{VCS_LETTER[st]}</Text>
        {addDel({ add: c.added ?? 0, del: c.deleted ?? 0 }, 11)}
        <View style={{ flexGrow: 1 }} />
        {st === "deleted" ? null : <IconButton icon="external" size="sm" title="Open in a tab" label={`Open ${name} in a tab`} onPress={() => openPicked(c)} />}
        <Seg
          label="Diff layout"
          options={[
            { value: "unified", icon: "file", label: "Unified" },
            { value: "split", icon: "split", label: "Side by side" },
          ]}
          value={layout.form()}
          onChange={(v) => layout.pick(v === "split" ? "split" : "unified")}
        />
      </ViewBar>
    );
  }

  /** The change of file `p` against the last commit, or what stands for it. Reads its signals in props and child expressions only: it is made once per file and per `shows()`. */
  function right(what: ReturnType<typeof shows>, p: string) {
    if (what === "none")
      return (
        <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
          <Empty icon="diff" text="No file picked" />
        </View>
      );
    if (what === "folded")
      return (
        <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
          <Empty
            icon="alert"
            text={`Large diff: ${grouped((picked()?.added ?? 0) + (picked()?.deleted ?? 0))} lines changed`}
            action={
              <Button
                size="sm"
                kind="primary"
                text="Show anyway"
                onPress={() => {
                  shown.set(new Set([...shown(), p]));
                  choose(p);
                }}
              />
            }
          />
        </View>
      );
    if (what === "reading")
      return (
        <View style={{ padding: 12 }}>
          <Loading text="Reading the change…" rows={4} />
        </View>
      );
    if (what === "failed") return <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>{refusal(p)}</View>;
    const of = () => drawn() as { old?: string; new?: string; patch?: string; note?: string };
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        {of().note ? <Text style={{ flexShrink: 0, paddingHorizontal: 12, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair, fontSize: 12, color: palette.d2 }}>{of().note}</Text> : null}
        {/* A patch alone takes no thread: none is lost there, and its note says so. */}
        {threads && what === "texts" ? <kit.ThreadsLost of={here()} found={spots().map((x) => x.id)} onPress={(e) => void threads.open(undefined, e)} /> : null}
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
          <DiffPane old={of().old} new={of().new} patch={of().patch} name={p} split={layout.form() === "split"} notes={what === "texts" ? notes : undefined} />
        </View>
      </View>
    );
  }

  /** Why the change is not drawn, and what to do: a file too big to draw opens in Files. */
  function refusal(p: string) {
    const s = sides();
    const c = picked();
    if (typeof s !== "object" || s.ok || !c) return null;
    if (/binary/.test(s.why)) return <Empty icon="file" text="Binary file: no preview" body={p} />;
    // Too big to draw, or nothing in it to draw.
    if (s.big) return <Empty icon="file" text={s.why} body={s.fix} action={c.kind === "deleted" ? undefined : <Button size="sm" text="Open in Files" onPress={() => openPicked(c)} />} />;
    return <Empty tone="error" text={s.why} body={s.fix} action={<Button size="sm" text="Try again" onPress={() => choose(p)} />} />;
  }

  /** A thread under its line. Drawn once and untracked: what changes is looked up inside the props. */
  function note(id: string) {
    const m = here().find((x) => x.thread === id);
    return m ? <kit.ThreadNote of={here().find((x) => x.thread === id) ?? m} at={spots().find((s) => s.id === id)?.at} onOpen={(at) => void threads?.open(m.thread, at)} /> : <View />;
  }

  /** The row menu's items for `file`, in order; `"rule"` between groups. */
  function menuItems(file: FileChange): (MenuItem | "rule")[] {
    const gone = file.kind === "deleted";
    return [
      { text: "Open diff", icon: "git", run: () => press(file) },
      { text: "Open file", icon: "file", disabled: gone, run: () => openPicked(file) },
      "rule",
      { text: "Rename…", icon: "rename", disabled: gone || !!busy(), run: () => (newName.set(file.path.slice(file.path.lastIndexOf("/") + 1)), nameWhy.set(""), naming.set(file)) },
      "rule",
      { text: "Open in default app", icon: "external", disabled: gone, run: () => outside(file, openOutside) },
      { text: "Show in file manager", icon: "folder-open", disabled: gone, run: () => outside(file, revealFile) },
      "rule",
      { text: "Discard changes", icon: "discard", danger: true, disabled: file.kind === "conflict" || !!busy(), run: () => discardOne(file) },
      { text: "Delete", icon: "trash", danger: true, disabled: gone || !!busy(), run: () => deleteOne(file) },
    ];
  }

  function rowMenu() {
    const m = menu();
    if (!m) return null;
    const items = menuItems(m.file);
    return (
      // A press anywhere else closes it.
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={() => menu.set(undefined)}>
        <MenuList width={220} style={{ position: "absolute", left: Math.max(0, m.x - 4), top: m.y }}>
          {items.map((it, i) =>
            it === "rule" ? (
              <MenuRule />
            ) : (
              // The item the arrows are on: the hover's fill (the kit's MenuRow has no focus of its own).
              <View style={{ borderRadius: 4, backgroundColor: i === m.at ? ds.hover : "transparent" }}>
                <MenuRow text={it.text} icon={it.icon} danger={it.danger} disabled={it.disabled} onPress={() => (menu.set(undefined), it.run())} />
              </View>
            ),
          )}
        </MenuList>
      </View>
    );
  }

  function nameSheet() {
    const c = naming();
    if (!c) return null;
    const close = () => naming.set(undefined);
    return (
      <Modal title={`Rename ${c.path}`} size="sm" onClose={close} footer={[<Button kind="ghost" text="Cancel" onPress={close} />, <Button kind="primary" text="Rename" onPress={rename} />]}>
        <Field value={newName()} onChange={({ value }: { value: string }) => (nameWhy.set(""), newName.set(value))} onSubmit={rename} accessibilityLabel={`New name for ${c.path}`} />
        {nameWhy() ? <Text style={{ fontSize: 12, color: palette.er }}>{nameWhy()}</Text> : null}
      </Modal>
    );
  }

  function confirmSheet() {
    const c = confirm();
    if (!c) return null;
    const close = () => confirm.set(undefined);
    return (
      <Modal
        title={c.title}
        size="sm"
        onClose={close}
        footer={[
          <Button kind="ghost" text="Cancel" onPress={close} />,
          <Button
            kind="danger"
            text={c.yes}
            onPress={() => {
              close();
              c.run();
            }}
          />,
        ]}
      >
        <Text style={{ color: palette.d2 }}>{c.text}</Text>
      </Modal>
    );
  }
}
