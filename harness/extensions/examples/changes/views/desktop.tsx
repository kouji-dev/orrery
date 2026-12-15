// The Changes dialog on the desktop (the board's `changes-dialog`; the shell draws its frame and title row). Left:
// "N changes +a −b", the Tree / Flat switch, then STAGED and UNSTAGED, each with its checkbox (on, off, some), count
// and +/−, its files in the kit's tree rows (names in git colours, each row and folder with its checkbox: pressing
// stages or unstages what it holds), and the commit box under them. Right: the picked file's change (Unified or
// Side by side), with its hunks; a binary file, a large diff and a failure each say so. Same git as the terminal's
// (`./changes`, `./controller`). Opened on a file (from Files: `props().path`), that file is picked once listed.

import { command, focused, notify, props } from "@getorrery/app";
import {
  Button,
  cleanup,
  computed,
  DiffView,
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
  Pick as Choose,
  Close,
  Row as UiRow,
  Check,
  Scroll,
  Seg,
  signal,
  Text,
  TreeRow,
  strongest,
  untracked,
  VCS_LETTER,
  View,
  type CheckState,
  type GitState,
} from "@getorrery/app/ui";
import {
  applyHunk,
  boxOf,
  branchProblem,
  commit,
  commitProblem,
  createBranch,
  deleteBranch,
  deskRows,
  discard,
  discardAll,
  fetch,
  fileBox,
  GIT,
  grouped,
  hunkPlace,
  loadBranches,
  loadPatch,
  loadSides,
  loadStashes,
  openFile,
  openOutside,
  revealFile,
  deleteFile,
  renameFile,
  badFileName,
  pendingText,
  phase,
  pull,
  renameBranch,
  moved,
  stage,
  stageAll,
  stashApply,
  stashDrop,
  stashSave,
  sums,
  switchTo,
  toggleUpstream,
  tooLarge,
  upstreamText,
  unstage,
  unstageAll,
  type Branch,
  type FileChange,
  type HunkAction,
  type Patch,
  type Sides,
  type Stash,
} from "./changes";
import {
  abortOp,
  askAgent,
  continueOp,
  continueProblem,
  defaultBase,
  hasHunks,
  KIND_TEXT,
  loadOperation,
  markResolved,
  operationText,
  parseConflicts,
  readConflict,
  resolvePrompt,
  takeHunk,
  takeSide,
  updateFrom,
  updateProblem,
  writeConflict,
  type Base,
  type Landed,
  type Operation,
  type Take,
} from "./conflicts";
import { controller, handedChange, listForm } from "./controller";
import { DiffPane } from "./diffpane";
import { openOnGitHub, prForm } from "./pr";

type Pick = { staged: boolean; path: string };
type Confirm = { title: string; text: string; yes: string; run: () => void };
type Conflict = Awaited<ReturnType<typeof readConflict>>;
const sameFile = (a: Pick | undefined, b: Pick | undefined) => !!a && !!b && a.staged === b.staged && a.path === b.path;
type DeskRow = ReturnType<typeof deskRows>[number];
type DirRow = Extract<DeskRow, { dir: true }>;
type FileRow = Extract<DeskRow, { dir: false }>;
/** What a row shows of a change: a file git does not track yet is a new file, as an added one (A, green). */
const shownAs = (k: FileChange["kind"]): GitState => (GIT[k] === "untracked" ? "added" : GIT[k]);
type DirInfo = { inside: FileChange[]; state: GitState | undefined; box: CheckState };
const NO_DIR: DirInfo = { inside: [], state: undefined, box: "off" };
/** One line of the list pane, in order, with a key that stays while it does (`s:`/`u:` for the group). */
type Entry =
  | { k: string; t: "conflicts" }
  | { k: string; t: "conflict"; c: FileChange }
  | { k: string; t: "op" }
  | { k: string; t: "group"; staged: boolean; n: number; sum: { add: number; del: number }; box: CheckState }
  | { k: string; t: "dir"; staged: boolean; r: DirRow; d: DirInfo }
  | { k: string; t: "file"; staged: boolean; r: FileRow; box: CheckState };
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

/** Every folder's files, colour and box (`src/`: each file whose path starts with it), once per change. */
function dirInfo(files: FileChange[], staged: boolean, sp: ReadonlySet<string>) {
  const m = new Map<string, FileChange[]>();
  for (const c of files)
    for (let i = c.path.indexOf("/"); i >= 0; i = c.path.indexOf("/", i + 1)) {
      const k = c.path.slice(0, i + 1);
      const inside = m.get(k);
      if (inside) inside.push(c);
      else m.set(k, [c]);
    }
  const out = new Map<string, DirInfo>();
  for (const [k, inside] of m) out.set(k, { inside, state: strongest(inside.map((c) => shownAs(c.kind))), box: boxOf(inside.map((c) => fileBox(staged, c, sp))) });
  return out;
}

export default function DesktopChanges() {
  const pick = signal<Pick | undefined>(undefined);
  const sides = signal<Sides | "reading" | undefined>(undefined);
  const patch = signal<Patch | undefined>(undefined);
  /** Large diffs the person asked to see anyway (`staged:path`). */
  const shown = signal<ReadonlySet<string>>(new Set());
  /** The operation stopped on conflicts; a conflicted file's text as read. */
  const op = signal<Operation | undefined>(undefined);
  const conf = signal<Conflict | undefined>(undefined);
  const mergeMsg = signal("");
  /** The default branch, read when ⋯ opens. */
  const base = signal<Base | undefined>(undefined);
  const renaming = signal("");
  const renameTo = signal("");
  const g = controller(async (dir) => {
    await readOp(dir);
    await readSides(dir);
  });
  const { state, sync, busy, problem, cwd, changes, refresh, run, pending, show } = g;
  const list = listForm();
  const folded = { s: signal<ReadonlySet<string>>(new Set()), u: signal<ReadonlySet<string>>(new Set()) };
  const split = signal(false);
  const message = signal("");
  const amend = signal(false);
  const confirm = signal<Confirm | undefined>(undefined);
  const sheet = signal<"" | "branches" | "stashes" | "upstream" | "more">("");
  const branches = signal<Branch[] | undefined>(undefined);
  const stashes = signal<Stash[] | undefined>(undefined);
  const newBranch = signal("");
  const stashNote = signal("");
  const sheetProblem = signal("");
  const pr = prForm(cwd);

  const picked = (): FileChange | undefined => {
    const p = pick();
    return p && (p.staged ? changes().staged : changes().unstaged).find((c) => c.path === p.path);
  };
  /** A large change not asked for yet: drawn folded, its sides never read. */
  const isFolded = (p: Pick) => {
    const c = picked();
    return !!c && tooLarge(c) && !shown().has(`${p.staged}:${p.path}`);
  };
  const conflicts = () => changes().unstaged.filter((c) => c.kind === "conflict");
  /** Read only while something is half done or in conflict: a quiet folder costs no extra git. */
  async function readOp(dir: string) {
    const p = pending();
    if (!p && !conflicts().length) return op() && op.set(undefined);
    const { branch } = changes();
    const o = (await loadOperation(dir, branch)) ?? (p ? { kind: p, into: branch, from: "" } : undefined);
    if (JSON.stringify(o) !== JSON.stringify(op())) op.set(o);
  }
  async function readSides(dir: string) {
    const c = picked();
    const p = pick();
    if (c && p && c.kind === "conflict") {
      const r = await readConflict(dir, c.path);
      if (pick() === p && JSON.stringify(r) !== JSON.stringify(conf())) conf.set(r);
      return;
    }
    if (!c || !p || isFolded(p)) return sides.set(undefined);
    if (!sides()) sides.set("reading");
    const s = await loadSides(dir, c, p.staged);
    const h = s.ok ? await loadPatch(dir, c, p.staged) : undefined;
    if (pick() !== p) return;
    // The same texts again (a read after a change elsewhere) keep the drawn diff: a new one is highlighted anew.
    const was = sides();
    if (!(typeof was === "object" && JSON.stringify(was) === JSON.stringify(s))) sides.set(s);
    const hp = h?.ok ? h.patch : undefined;
    if (JSON.stringify(hp) !== JSON.stringify(patch())) patch.set(hp);
  }
  function choose(p: Pick) {
    pick.set(p);
    sides.set(undefined);
    patch.set(undefined);
    conf.set(undefined);
    const dir = cwd();
    if (dir) void readSides(dir);
  }
  // A pick is a git path in the folder it was made in: a folder change drops it and what was drawn for it (the
  // handed-file effect below picks the new folder's first file once its list is read).
  effect(() => {
    cwd();
    pick.set(undefined);
    sides.set(undefined);
    patch.set(undefined);
    conf.set(undefined);
  });

  // A press only picks, however many times: the file opens from the button over its change (`openPicked`).
  const press = (staged: boolean, file: FileChange) => {
    const p = { staged, path: file.path };
    if (sameFile(pick(), p)) return;
    pressed = p;
    choose(p);
  };
  // The row's menu (a right click): the old ADE's actions, grouped.
  const menu = signal<{ x: number; y: number; staged: boolean; file: FileChange } | undefined>(undefined);
  const naming = signal<FileChange | undefined>(undefined);
  const newName = signal("");
  const nameWhy = signal("");
  const openMenu = (ev: any, staged: boolean, file: FileChange) => {
    press(staged, file);
    menu.set({ x: ev?.pagePosition?.x ?? 0, y: ev?.pagePosition?.y ?? 0, staged, file });
  };
  /** A file command that changes nothing git lists: said only when it fails. */
  const outside = (file: FileChange, what: (dir: string, c: FileChange) => Promise<{ ok: true } | { ok: false; why: string; fix: string }>) => {
    const dir = cwd();
    if (dir) void what(dir, file).then((r) => !r.ok && notify(`${r.why} ${r.fix}`.trim()));
  };
  const deleteOne = (c: FileChange) =>
    ask({ title: "Delete this file?", text: `${c.path} is deleted from disk. This cannot be undone here; git still holds the last committed version, when there is one.`, yes: "Delete", run: () => void run("Deleting…", (d) => deleteFile(d, c), `Deleted ${c.path}`) });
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
  const fold = (staged: boolean, key: string) => {
    const f = staged ? folded.s : folded.u;
    const next = new Set(f());
    if (!next.delete(key)) next.add(key);
    f.set(next);
  };
  // A file handed over (`{ path, at }`: the shell opened this dialog on it, from Files) is picked once its change is
  // listed, each hand-over once; with none, the first file is, so the right side is never empty.
  let handed = 0;
  effect(() => {
    const h = props() as { path?: unknown; at?: unknown };
    const all = changes();
    const at = Number(h.at) || 0;
    let next: Pick | undefined;
    if (typeof h.path === "string" && h.path && at !== handed) {
      next = handedChange(all, h.path);
      if (next) handed = at;
    }
    if (!next && !untracked(picked)) {
      const clash = all.unstaged.find((c) => c.kind === "conflict");
      const first = clash ?? all.staged[0] ?? all.unstaged[0];
      next = first && { staged: !clash && !!all.staged[0], path: first.path };
    }
    if (next) untracked(() => choose(next!));
  });
  /** A box pressed: the files it holds staged (from Unstaged) or unstaged (from Staged); the pick follows its file. */
  const check = (staged: boolean, files: FileChange[]) => {
    const paths = files.map((c) => c.path);
    if (!paths.length) return;
    // The files move at once; git's answer, read after the action, puts right anything it did otherwise.
    if (!busy() && cwd()) show(moved(changes(), paths, !staged));
    void run(staged ? "Unstaging…" : "Staging…", (d) => (staged ? unstage(d, paths) : stage(d, paths))).then((ok) => {
      const p = pick();
      if (ok && p && p.staged === staged && paths.includes(p.path)) choose({ staged: !staged, path: p.path });
    });
  };
  /** A destructive action is off while a merge or rebase is half done: the reason shows instead. */
  const blocked = () => {
    const p = pendingText(pending());
    if (p) problem.set(p);
    return !!p;
  };
  const ask = (c: Confirm) => !blocked() && confirm.set(c);
  const discardOne = (c: FileChange) =>
    ask({
      title: c.kind === "untracked" ? "Delete this file?" : "Discard these changes?",
      text: c.kind === "untracked" ? `${c.path} is not in git: deleting it cannot be undone.` : `The changes to ${c.path} that are not staged go back to the last staged state. This cannot be undone.`,
      yes: c.kind === "untracked" ? "Delete" : "Discard",
      run: () => void run("Discarding…", (d) => discard(d, c), `Discarded ${c.path}`),
    });
  const hunk = (i: number, how: HunkAction) => {
    const p = patch();
    if (!p) return;
    const go = () => void run(how === "discard" ? "Discarding the hunk…" : how === "stage" ? "Staging the hunk…" : "Unstaging the hunk…", (d) => applyHunk(d, p, i, how));
    if (how !== "discard") return go();
    ask({ title: "Discard this hunk?", text: `The change at ${hunkPlace(p.hunks[i][0])} goes back to the staged state. This cannot be undone.`, yes: "Discard", run: go });
  };

  /** Run an action that may stop on conflicts: said so, and they show under Conflicts. */
  const landing = (label: string, fn: (d: string) => Promise<Landed>, done: string) => {
    let landed: Landed | undefined;
    void run(label, async (d) => (landed = await fn(d))).then((ok) => {
      if (ok) notify(landed?.conflicted ? "It stopped on conflicts: resolve them under Conflicts, then Continue." : done);
    });
  };
  const takeOne = (i: number, how: Take) => {
    const r = conf();
    const c = picked();
    if (!r?.ok || !c) return;
    const parsed = parseConflicts(r.text);
    if (!parsed.ok) return problem.set({ why: parsed.why, fix: parsed.fix });
    const text = takeHunk(parsed, i, how);
    void run(`Taking ${how}…`, (d) => writeConflict(d, c.path, text)).then((ok) => ok && conf.set({ ok: true, text, binary: false }));
  };
  const goOn = () => {
    const o = op();
    if (!o) return;
    const why = continueProblem(conflicts().length);
    if (why) return problem.set(why);
    landing("Continuing…", (d) => continueOp(d, o.kind, mergeMsg()), o.kind === "merge" ? "Merged." : o.kind === "rebase" ? "Rebased." : "Cherry-picked.");
    mergeMsg.set("");
  };
  const abort = () => {
    const o = op();
    if (!o) return;
    confirm.set({
      title: `Abort the ${o.kind}?`,
      text: `${operationText(o)} stops, and the branch goes back to where it was before it began: what you resolved is lost.`,
      yes: `Abort ${o.kind}`,
      run: () => void run("Aborting…", (d) => abortOp(d, o.kind), `Aborted the ${o.kind}.`),
    });
  };
  const update = (how: "merge" | "rebase") => {
    const b = base();
    if (!b) return problem.set({ why: "No default branch was found.", fix: "Fetch, or add a remote with a main or master branch, then try again." });
    const { branch, detached, staged, unstaged } = changes();
    const dirty = staged.length > 0 || unstaged.some((c) => c.kind !== "untracked");
    const why = updateProblem(how, b, { branch, detached, dirty, pending: pending() });
    if (why) return problem.set(why);
    landing(how === "merge" ? `Merging ${b.ref}…` : `Rebasing onto ${b.ref}…`, (d) => updateFrom(d, how, b), how === "merge" ? `Merged ${b.ref} into ${branch}.` : `Rebased ${branch} onto ${b.ref}.`);
  };
  function openMore() {
    sheet.set("more");
    const dir = cwd();
    if (dir) void defaultBase(dir).then((b) => base.set(b));
  }

  function doCommit() {
    const { staged, branch } = changes();
    const why = commitProblem(message(), staged.length, amend(), pending());
    if (why) return problem.set(why);
    const a = amend();
    void run(a ? "Amending…" : "Committing…", (d) => commit(d, message(), a), a ? "Amended the last commit." : `Committed on ${branch}.`).then((ok) => {
      if (!ok) return;
      message.set("");
      amend.set(false);
    });
  }
  function doPush() {
    if (g.needsUpstream()) return sheet.set("upstream");
    void g.pushNow();
  }
  async function openSheet(which: "branches" | "stashes") {
    const dir = cwd();
    if (!dir) return;
    sheetProblem.set("");
    sheet.set(which);
    if (which === "branches") {
      branches.set(undefined);
      const r = await loadBranches(dir);
      if (r.ok) branches.set(r.branches);
      else sheetProblem.set(`${r.why} ${r.fix}`);
    } else {
      stashes.set(undefined);
      const r = await loadStashes(dir);
      if (r.ok) stashes.set(r.stashes);
      else sheetProblem.set(`${r.why} ${r.fix}`);
    }
  }

  cleanup(
    keymap.bind(
      {
        r: () => void refresh(),
        t: () => list.pick(list.form() === "tree" ? "flat" : "tree"),
        escape: () => (menu() ? menu.set(undefined) : naming() ? naming.set(undefined) : confirm() ? confirm.set(undefined) : pr.open() ? pr.close() : renaming() ? renaming.set("") : sheet() ? sheet.set("") : undefined),
      },
      { when: "notEditing" },
    ),
  );

  // Nothing but the kit's Loading at the full size until the folder's first answer: no list or commit box drawn
  // small, then jumping when it arrives. A computed: a new status (same phase) keeps the list and its scroll.
  const now = computed(() => phase(cwd(), state()));
  // What fills the dialog, as one word: the list below is built again only when it changes, keeping its scroll.
  const fill = computed(() => (now() !== "ready" ? now() : !state()?.ok ? "failed" : changes().staged.length + changes().unstaged.length ? "list" : "clean"));
  // Made once: the commit message field beside parts that come and go would be built again and lose its focus.
  const stagedPaths = computed(() => new Set(changes().staged.map((c) => c.path)));
  const unstagedFiles = computed(() => changes().unstaged.filter((c) => c.kind !== "conflict"));
  // The whole pane as one flat list (Conflicts, Staged, Unstaged: each header, then its rows), built once per change
  // of the files, the form or a fold. Each entry carries what its row draws (a folder's files, colour and box), so a
  // row does O(1) work and never walks the files.
  const entries = computed(() => {
    const out: Entry[] = [];
    const sp = stagedPaths();
    const form = list.form();
    const cs = conflicts();
    if (cs.length || op()) {
      out.push({ k: "h:c", t: "conflicts" });
      for (const c of cs) out.push({ k: `c:${c.path}`, t: "conflict", c });
      if (op()) out.push({ k: "op", t: "op" });
    }
    for (const staged of [true, false]) {
      const files = staged ? changes().staged : unstagedFiles();
      if (!files.length) continue;
      const g = staged ? "s" : "u";
      out.push({ k: `h:${g}`, t: "group", staged, n: files.length, sum: sums(files), box: boxOf(files.map((c) => fileBox(staged, c, sp))) });
      const dirs = form === "tree" ? dirInfo(files, staged, sp) : undefined;
      for (const r of deskRows(files, form, staged ? folded.s() : folded.u()))
        out.push(r.dir ? { k: `${g}:d:${r.key}`, t: "dir", staged, r, d: dirs?.get(r.key) ?? NO_DIR } : { k: `${g}:f:${r.change.path}`, t: "file", staged, r, box: fileBox(staged, r.change, sp) });
    }
    return out;
  });
  // A file picked other than by a press on its row (handed over, the first after a read, moved by its box) is scrolled
  // into view, its folders unfolded first. `lst` is set once the List answers: nsh's other copies never do.
  let lst: any;
  let pressed: Pick | undefined;
  const showPick = () => {
    const p = pick();
    if (!p) return;
    const f = p.staged ? folded.s : folded.u;
    if (list.form() === "tree" && [...f()].some((k) => p.path.startsWith(k))) f.set(new Set([...f()].filter((k) => !p.path.startsWith(k))));
    const i = entries().findIndex((e) => e.k === `${p.staged ? "s" : "u"}:f:${p.path}` || (!p.staged && e.k === `c:${p.path}`));
    if (lst && i >= 0) reveal(lst, i, 22).catch(() => {});
  };
  effect(() => {
    const own = sameFile(pick(), pressed);
    pressed = undefined;
    if (!own) untracked(showPick);
  });
  // Made once, the list included: nsh runs a child expression again whenever a signal it reads changes, and a list
  // made there is made anew. The `List` makes only the rows near the viewport and recycles them as it scrolls: a cell
  // is built again only when its entry's kind changes; otherwise its row reads the new entry through getters.
  const listPane = (
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "row" }}>
      {/* `.ss-clist`: 360 wide, the list over the commit box. */}
      <View style={{ width: 360, flexShrink: 0, flexDirection: "column", borderRightWidth: 1, borderColor: ds.hair }}>
        {head()}
        <List
          ref={(r: any) => void r?.measure?.().then(() => ((lst = r), untracked(showPick)), () => {})}
          style={{ flexGrow: 1, flexBasis: 0 }}
          contentStyle={{ paddingTop: 2, paddingBottom: 6 }} each={entries()} keyExtractor={(e: Entry) => e.k} estimatedItemSize={22}>
          {(e: () => Entry) => {
            const t = computed(() => e().t);
            return (
              <View style={{ flexDirection: "column" }}>
                {t() === "file"
                  ? fileRow(keep(e, "file"))
                  : t() === "dir"
                    ? dirRow(keep(e, "dir"))
                    : t() === "conflict"
                      ? conflictRow(keep(e, "conflict"))
                      : t() === "group"
                        ? groupHead(keep(e, "group"))
                        : t() === "conflicts"
                          ? conflictHead()
                          : opBox()}
              </View>
            );
          }}
        </List>
      </View>
      {diff()}
    </View>
  );
  return (
    <View style={{ flexGrow: 1, flexDirection: "column", backgroundColor: ds.panel }}>
      {notices()}
      {fill() === "loading" ? (
        <View style={{ flexGrow: 1, flexBasis: 0, paddingHorizontal: 12, paddingVertical: 8 }}>
          <Loading text="Reading git…" rows={6} />
        </View>
      ) : fill() === "none" ? (
        <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
          <Empty icon="branch" text="Open a session to see the changes in its folder." />
        </View>
      ) : fill() === "failed" ? (
        failed()
      ) : fill() === "clean" ? (
        <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
          <Empty icon="check-circle" text="No changes" body={`The working tree in ${cwd()} is clean.`} />
        </View>
      ) : (
        listPane
      )}
      {sheets()}
      {prSheet()}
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
        <Empty icon="alert" text={s.why} body={s.fix} action={<Button size="sm" text="Try again" onPress={() => void refresh()} />} />
      </View>
    );
  }

  /** What runs now, the last failure (git's words and the fix) and a half-done merge or rebase. */
  function notices() {
    const p = problem();
    const pend = pendingText(pending());
    if (!busy() && !p && !pend) return null;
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
        {pend && !p ? <Notice kind="at" text={pend.why} /> : null}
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

  /** `.ss-clhead`: 34 high, "N changes +a −b", the Tree / Flat switch, then the rest of git (fetch, stashes, PR…). */
  function head() {
    const all = [...changes().staged, ...changes().unstaged];
    const n = new Set(all.map((c) => c.path)).size;
    return (
      <View style={{ flexDirection: "row", alignItems: "center", height: 34, gap: 8, paddingLeft: 12, paddingRight: 8, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Text style={{ fontSize: 12, color: palette.d2 }}>{`${n} ${n === 1 ? "change" : "changes"}`}</Text>
        {addDel(sums(all))}
        <View style={{ flexGrow: 1 }} />
        <Seg
          label="List layout"
          options={[
            { value: "tree", icon: "branch", label: "Tree" },
            { value: "flat", icon: "menu", label: "Flat" },
          ]}
          value={list.form()}
          onChange={(v) => list.pick(v === "flat" ? "flat" : "tree")}
        />
      </View>
    );
  }

  /** CONFLICTS above Staged: its count, the agent's help and the operation (its files and Continue / Abort follow). */
  function conflictHead() {
    const askHelp = () => {
      const agent = focused();
      if (agent) void run("Asking the agent…", () => askAgent(agent.id, resolvePrompt(op(), conflicts().map((c) => c.path))), `Sent to ${agent.name}.`);
    };
    return (
      <View style={{ flexDirection: "column", flexShrink: 0 }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 28, gap: 6, marginTop: 8, marginBottom: 0, paddingLeft: 8, paddingRight: 6 }}>
          <Icon name="alert" size={12} tone="at" />
          <Text style={{ fontSize: 11, fontWeight: "500", letterSpacing: 1, color: palette.at }}>CONFLICTS</Text>
          <View style={{ height: 16, minWidth: 16, paddingHorizontal: 5, borderRadius: 8, alignItems: "center", justifyContent: "center", backgroundColor: palette.chip }}>
            <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{`${conflicts().length}`}</Text>
          </View>
          <View style={{ flexGrow: 1 }} />
          {focused()?.run && conflicts().length ? <Button size="sm" kind="ghost" text="Resolve with the agent" disabled={!!busy()} onPress={askHelp} /> : null}
        </View>
        {op() ? <Text style={{ numberOfLines: 1, paddingLeft: 12, paddingRight: 8, paddingBottom: 4, fontSize: 12, color: palette.d2 }}>{operationText(op()!)}</Text> : null}
      </View>
    );
  }

  /** A conflicted file and its kind. */
  function conflictRow(e: () => Of<"conflict">) {
    const c = () => e().c;
    const at = () => c().path.lastIndexOf("/");
    const kind = () => (c().conflict ? KIND_TEXT[c().conflict!] : "conflict");
    return (
      <TreeRow
        label={c().path.slice(at() + 1)}
        hint={at() < 0 ? kind() : `${c().path.slice(0, at())} · ${kind()}`}
        depth={0}
        git={{ state: "conflicted" }}
        selected={sameFile(pick(), { staged: false, path: c().path })}
        onPress={() => void press(false, c())}
      />
    );
  }

  /** Under the conflicted files while an operation is half done: the merge message, Continue and Abort. */
  function opBox() {
    return (
      <View style={{ flexDirection: "column", gap: 6, paddingHorizontal: 12, paddingVertical: 6 }}>
        {op()?.kind === "merge" ? (
          <Field value={mergeMsg()} onChange={({ value }: { value: string }) => mergeMsg.set(value)} accessibilityLabel="Merge commit message" placeholder="Merge message (empty keeps git's)" />
        ) : null}
        <View style={{ flexDirection: "row", gap: 6 }}>
          <Button size="sm" kind="primary" text="Continue" disabled={!!busy() || conflicts().length > 0} onPress={goOn} />
          <Button size="sm" kind="danger" text="Abort" disabled={!!busy()} onPress={abort} />
        </View>
      </View>
    );
  }

  /** A conflicted file on the right: whole-file actions, then each hunk with Ours / Theirs / Both. */
  function conflictPane(c: FileChange) {
    const r = conf();
    const name = c.path;
    const parsed = r?.ok && !r.binary && hasHunks(c.conflict) ? parseConflicts(r.text) : undefined;
    const center = (body: any) => <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>{body}</View>;
    const openTab = () => {
      const dir = cwd();
      if (dir) void openFile(dir, c).then((why) => why && notify(why));
    };
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", backgroundColor: ds.well }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 36, gap: 8, paddingLeft: 12, paddingRight: 10, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          <Icon name="file" size={14} />
          <Text style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, fontFamily: ds.mono, fontSize: 13, color: palette.at }}>{name}</Text>
          <Text style={{ fontFamily: ds.mono, fontSize: 11, fontWeight: "600", color: palette.at }}>U</Text>
          <Text style={{ fontSize: 12, color: palette.d }}>{c.conflict ? KIND_TEXT[c.conflict] : ""}</Text>
          <View style={{ flexGrow: 1 }} />
        </View>
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6, paddingHorizontal: 12, paddingVertical: 6, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          <Button size="sm" text="Take ours" disabled={!!busy()} onPress={() => void run("Taking ours…", (d) => takeSide(d, c, "ours"))} />
          <Button size="sm" text="Take theirs" disabled={!!busy()} onPress={() => void run("Taking theirs…", (d) => takeSide(d, c, "theirs"))} />
          <Button size="sm" kind="primary" icon="check" text="Mark resolved" disabled={!!busy()} onPress={() => void run("Marking resolved…", (d) => markResolved(d, c), `${name} is resolved.`)} />
          <Button size="sm" kind="ghost" icon="external" text="Open in a tab" onPress={openTab} />
        </View>
        {!r ? (
          <View style={{ padding: 12 }}>
            <Loading text="Reading the conflict…" rows={4} />
          </View>
        ) : !r.ok ? (
          center(<Empty icon="alert" text={r.why} body={r.fix} />)
        ) : r.binary ? (
          center(<Empty icon="file" text="Binary conflict" body="Take ours or theirs for the whole file, then mark it resolved." />)
        ) : !hasHunks(c.conflict) ? (
          center(<Empty icon="alert" text={`This file was ${KIND_TEXT[c.conflict!]}.`} body="Take ours or theirs: a side that deleted it removes it. Then mark it resolved." />)
        ) : parsed && !parsed.ok ? (
          center(<Empty icon="alert" text={parsed.why} body={parsed.fix} action={<Button size="sm" text="Open in a tab" onPress={openTab} />} />)
        ) : !parsed?.ok || !parsed.hunks.length ? (
          center(<Empty icon="check-circle" text="No conflict markers left" body="Mark it resolved to stage it." />)
        ) : (
          <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
            <View style={{ flexDirection: "column", gap: 10, padding: 12 }}>
              {parsed.hunks.map((h, i) => (
                <View style={{ flexDirection: "column", borderWidth: 1, borderColor: ds.hair, borderRadius: 6, overflow: "hidden", backgroundColor: ds.panel }}>
                  <View style={{ flexDirection: "row", alignItems: "center", height: 30, gap: 4, paddingLeft: 10, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
                    <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontFamily: ds.mono, fontSize: 12, color: palette.ch }}>{`Conflict ${i + 1} · line ${h.line}`}</Text>
                    <Button size="sm" text="Ours" disabled={!!busy()} onPress={() => takeOne(i, "ours")} />
                    <Button size="sm" text="Theirs" disabled={!!busy()} onPress={() => takeOne(i, "theirs")} />
                    <Button size="sm" text="Both" disabled={!!busy()} onPress={() => takeOne(i, "both")} />
                  </View>
                  {side(`${h.oursLabel || "HEAD"} (ours)`, h.ours, palette.ok)}
                  {h.base !== undefined ? side("base", h.base, palette.d) : null}
                  {side(`${h.theirsLabel || "incoming"} (theirs)`, h.theirs, palette.ch)}
                </View>
              ))}
            </View>
          </Scroll>
        )}
      </View>
    );
  }

  /** One side of a hunk: its name, then its lines in mono. shortcut: a side past 20,000 characters is cut; Open in a tab shows it all. */
  function side(title: string, text: string, ink: string) {
    const body = text.replace(/\r/g, "").replace(/\n$/, "");
    return (
      <View style={{ flexDirection: "column", paddingHorizontal: 10, paddingVertical: 6, gap: 2 }}>
        <Text style={{ fontSize: 11, color: palette.d }}>{title}</Text>
        <Text style={{ fontFamily: ds.mono, fontSize: 12, lineHeight: 18, color: ink }}>{body.length > 20000 ? `${body.slice(0, 20000)}\n…` : body || "(nothing)"}</Text>
      </View>
    );
  }

  /** `.ss-cgroup` (28 high: the box, STAGED, its count, +/−, Unstage all); its rows follow as entries of their own. */
  function groupHead(e: () => Of<"group">) {
    const staged = () => e().staged;
    const doAll = () => void run(staged() ? "Unstaging everything…" : "Staging everything…", staged() ? unstageAll : stageAll);
    return (
      // The box at the root rows' x (6 in, after their 2-point edge): a group and its first level align.
      <View style={{ flexDirection: "row", alignItems: "center", height: 28, gap: 6, marginTop: 8, marginBottom: 4, paddingLeft: 8, paddingRight: 6 }}>
        <Text style={{ fontSize: 11, fontWeight: "500", letterSpacing: 1, color: palette.d }}>{staged() ? "STAGED" : "UNSTAGED"}</Text>
        <View style={{ height: 16, minWidth: 16, paddingHorizontal: 5, borderRadius: 8, alignItems: "center", justifyContent: "center", backgroundColor: palette.chip }}>
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{`${e().n}`}</Text>
        </View>
        {/* Getters: the counts update in place, the element made once. */}
        {addDel({
          get add() {
            return e().sum.add;
          },
          get del() {
            return e().sum.del;
          },
        })}
        <View style={{ flexGrow: 1 }} />
      </View>
    );
  }

  /** A folder: its colour, count and box come with its entry; a press folds it. */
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
        onPress={() => fold(e().staged, r().key)}
      />
    );
  }

  /** A file: name, hint (Flat), git colour and counts, its box; a press picks it, a second opens it. */
  function fileRow(e: () => Of<"file">) {
    const c = () => e().r.change;
    return (
      <View onContextMenu={(ev: any) => openMenu(ev, e().staged, c())}>
        <TreeRow
          label={e().r.name}
          hint={e().r.hint}
          depth={e().r.depth}
          git={{ state: shownAs(c().kind), add: c().added ?? 0, del: c().deleted ?? 0 }}
          plainName
          selected={sameFile(pick(), { staged: e().staged, path: c().path })}
          onPress={() => void press(e().staged, c())}
        />
      </View>
    );
  }

  /** The right side (`.ss-cdiff`): the file's path, letter and counts, Unified / Side by side, its hunks, its change. */
  function diff() {
    const c = picked();
    const p = pick();
    if (!c || !p)
      return (
        <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center", backgroundColor: ds.well }}>
          <Empty icon="diff" text="Pick a file to see its change." />
        </View>
      );
    if (c.kind === "conflict") return conflictPane(c);
    const s = sides();
    const name = c.path.replace(/\/$/, "");
    const st = shownAs(c.kind);
    const ink = st === "added" ? palette.ok : st === "conflicted" ? palette.at : st === "deleted" || st === "untracked" ? palette.d : palette.ch;
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", backgroundColor: ds.well }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 36, gap: 8, paddingLeft: 12, paddingRight: 10, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          <Icon name="file" size={14} />
          <Text style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, fontFamily: ds.mono, fontSize: 13, color: ink, textDecorationLine: st === "deleted" ? "line-through" : "none" }}>
            {c.from ? `${c.from} → ${name}` : name}
          </Text>
          <Text style={{ fontFamily: ds.mono, fontSize: 11, fontWeight: "600", color: ink }}>{VCS_LETTER[st]}</Text>
          {addDel({ add: c.added ?? 0, del: c.deleted ?? 0 }, 11)}
          <View style={{ flexGrow: 1 }} />
          {st === "deleted" ? null : <IconButton icon="external" size={24} title="Open in a tab" label={`Open ${name} in a tab`} onPress={() => openPicked(c)} />}
          {!p.staged && !pending() ? <IconButton icon="trash" size={24} title={c.kind === "untracked" ? "Delete this file" : "Discard this file's changes"} onPress={() => discardOne(c)} /> : null}
          <Seg
            label="Diff layout"
            options={[
              { value: "unified", icon: "file", label: "Unified" },
              { value: "split", icon: "split", label: "Side by side" },
            ]}
            value={split() ? "split" : "unified"}
            onChange={(v) => split.set(v === "split")}
          />
        </View>
        {isFolded(p) ? (
          <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
            <Empty
              icon="alert"
              text={`Large diff: ${grouped((c.added ?? 0) + (c.deleted ?? 0))} lines changed`}
              body="It is folded so the dialog stays quick."
              action={
                <Button
                  size="sm"
                  kind="primary"
                  text="Show anyway"
                  onPress={() => {
                    shown.set(new Set([...shown(), `${p.staged}:${p.path}`]));
                    choose(p);
                  }}
                />
              }
            />
          </View>
        ) : !s || s === "reading" ? (
          <View style={{ padding: 12 }}>
            <Loading text="Reading the change…" rows={4} />
          </View>
        ) : !s.ok ? (
          <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
            {/binary/.test(s.why) ? (
              <Empty icon="file" text="Binary file: no preview" body={name} />
            ) : /over 1 MB/.test(s.why) ? (
              <Empty icon="alert" text={s.why} body={s.fix} />
            ) : (
              <Empty icon="alert" text={s.why} body={s.fix} action={<Button size="sm" text="Try again" onPress={() => choose(p)} />} />
            )}
          </View>
        ) : (
          <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
            <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
              <DiffPane old={s.old} new={s.new} name={name} split={split()} />
            </View>
          </View>
        )}
      </View>
    );
  }

  /** One line per hunk: where it is, then stage or unstage it, and discard it when it is not staged. */
  function hunks(staged: boolean) {
    const p = patch();
    if (!p || p.hunks.length === 0) return null;
    return (
      <Scroll style={{ maxHeight: 96, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        {p.hunks.map((h, i) => (
          <View style={{ flexDirection: "row", alignItems: "center", height: 24, gap: 4, paddingLeft: 12, paddingRight: 6 }}>
            <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontFamily: ds.mono, fontSize: 12, color: palette.ch }}>{`${i + 1} · ${hunkPlace(h[0])}`}</Text>
            {!staged && !pending() ? <Button size="sm" kind="ghost" text="Discard" onPress={() => hunk(i, "discard")} /> : null}
            <Button size="sm" text={staged ? "Unstage" : "Stage"} onPress={() => hunk(i, staged ? "unstage" : "stage")} />
          </View>
        ))}
      </Scroll>
    );
  }

  /** `.ss-commit`: the message, then the branch chip, pull and push with their counts, and Commit N staged. */
  function commitBox() {
    const n = () => changes().staged.length;
    const label = () => (amend() ? "Amend last commit" : `Commit ${n()} staged`);
    return (
      <View style={{ flexDirection: "column", gap: 6, padding: 10, flexShrink: 0, borderTopWidth: 1, borderColor: ds.hair }}>
        <Field value={message()} multiline onChange={({ value }: { value: string }) => message.set(value)} accessibilityLabel="Commit message" placeholder={amend() ? "New message (empty keeps the last one)" : "Commit message"} style={{ height: 56 }} />
        <View style={{ flexDirection: "row", alignItems: "center", gap: 4 }}>
          {/* `.ss-bchip`: the branch commits go to; a press lists the branches. */}
          <View
            onPress={() => void openSheet("branches")}
            hoverStyle={{ borderColor: ds.hair2 }}
            style={{ flexDirection: "row", alignItems: "center", gap: 4, height: 22, maxWidth: 220, minWidth: 0, flexShrink: 1, paddingHorizontal: 8, borderRadius: 11, borderWidth: 1, borderColor: ds.hair, cursor: "pointer" }}
          >
            <Icon name="branch" size={12} />
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 11.5, color: palette.d2 }}>{changes().detached ? `detached ${changes().branch}` : changes().branch || "…"}</Text>
          </View>
          <Button size="sm" kind="ghost" icon="arrow-down" text={`${sync()?.behind ?? 0}`} onPress={() => !blocked() && void run("Pulling…", pull, "Pulled.")} />
          <Button size="sm" kind="ghost" icon="arrow-up" text={`${sync()?.ahead ?? 0}`} disabled={!!busy() || !!changes().detached} onPress={doPush} />
          <View style={{ flexGrow: 1 }} />
          <Button size="sm" kind="primary" text={label()} disabled={!!busy() || (!amend() && n() === 0)} onPress={doCommit} />
        </View>
      </View>
    );
  }

  function sheets() {
    const w = sheet();
    if (!w) return null;
    const close = () => sheet.set("");
    if (w === "more") {
      const go = (f: () => void) => () => (close(), f());
      const into = base()?.name ?? "the default branch";
      return (
        // `.o-menu` under the ⋯ button (236 wide, from 30 below the pane's top row); a press anywhere else closes it.
        // shortcut: top 30 assumes no notice bar above the pane; an anchor measured from the button would not.
        <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={close}>
          <MenuList width={236} style={{ position: "absolute", left: 330, top: 30 }}>
            <MenuRow text="Fetch" icon="refresh" onPress={go(() => void run("Fetching…", fetch, "Fetched."))} />
            <MenuRow text="Stashes…" icon="layers" onPress={() => void openSheet("stashes")} />
            <MenuRow text="Amend the last commit" icon="edit" checked={amend()} disabled={!!pending()} onPress={go(() => amend.set(!amend()))} />
            <MenuRule />
            <MenuRow text={`Merge ${into} into this branch`} icon="download" disabled={!base() || !!busy()} onPress={go(() => update("merge"))} />
            <MenuRow text={`Rebase onto ${into}`} icon="branch" disabled={!base() || !!busy()} onPress={go(() => update("rebase"))} />
            <MenuRule />
            <MenuRow text="Create pull request…" icon="pr" disabled={!!changes().detached || !!busy()} onPress={go(() => void pr.start())} />
            {pending() ? null : (
              <>
                <MenuRule />
                <MenuRow
                  text="Discard every change…"
                  icon="trash"
                  danger
                  onPress={go(() =>
                    ask({
                      title: "Discard every change?",
                      text: "Every change goes back to the last commit, staged ones and new files too. This cannot be undone.",
                      yes: "Discard all",
                      run: () => void run("Discarding everything…", discardAll, "Discarded every change."),
                    }),
                  )}
                />
              </>
            )}
          </MenuList>
        </View>
      );
    }
    if (w === "upstream") {
      const b = changes().branch;
      return (
        <Modal
          title={`Push ${b}`}
          width={420}
          onClose={close}
          footer={[
            <Button kind="ghost" text="Cancel" onPress={close} />,
            <Button
              kind="primary"
              icon="push"
              text="Push and track"
              onPress={() => {
                close();
                void g.pushNow(true);
              }}
            />,
          ]}
        >
          <Text style={{ color: palette.d2 }}>{`${b} tracks no remote branch yet. It will be pushed under the same name and tracked from now on (--set-upstream).`}</Text>
        </Modal>
      );
    }
    if (w === "branches") {
      const list = branches();
      const create = () => {
        const why = branchProblem(newBranch(), list ?? []);
        if (why) return sheetProblem.set(`${why.why} ${why.fix}`);
        const name = newBranch().trim();
        close();
        newBranch.set("");
        void run(`Creating ${name}…`, (d) => createBranch(d, name), `On ${name}.`);
      };
      const rename = (b: Branch) => {
        const to = renameTo().trim();
        if (to === b.name) return renaming.set("");
        const why = branchProblem(to, list ?? []);
        if (why) return sheetProblem.set(`${why.why} ${why.fix}`);
        renaming.set("");
        void run(`Renaming ${b.name}…`, (d) => renameBranch(d, b.name, to), `${b.name} is now ${to}.`).then(() => openSheet("branches"));
      };
      // Delete asks once; a branch with commits no other branch has asks again before `-D`.
      const remove = (b: Branch) => {
        if (b.current) return sheetProblem.set(`${b.name} is checked out here: switch to another branch first, then delete it.`);
        const gone = (force: boolean) => {
          let unmerged = false;
          void run(`Deleting ${b.name}…`, async (d) => {
            const r = await deleteBranch(d, b, force);
            unmerged = !r.ok && !!r.unmerged;
            return unmerged ? { ok: true } : r;
          }).then((ok) => {
            if (ok && unmerged)
              confirm.set({ title: `${b.name} is not merged`, text: `${b.name} has commits no other branch has. Deleting it anyway loses them. This cannot be undone.`, yes: "Delete anyway", run: () => gone(true) });
            else if (ok) {
              notify(`Deleted ${b.name}.`);
              void openSheet("branches");
            }
          });
        };
        confirm.set({ title: `Delete ${b.name}?`, text: `The branch ${b.name} is deleted here; the remote keeps its copy.`, yes: "Delete", run: () => gone(false) });
      };
      return (
        <Modal title="Branches" width={440} onClose={close}>
          {pending() ? <Notice kind="at" text={pendingText(pending())!.why} /> : null}
          <View style={{ flexDirection: "row", gap: 6, alignItems: "flex-end" }}>
            <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
              <Field label="New branch from here" value={newBranch()} onChange={({ value }: { value: string }) => newBranch.set(value)} onSubmit={create} placeholder="feat/retry-webhooks" />
            </View>
            <Button kind="primary" icon="plus" text="Create" onPress={create} />
          </View>
          {sheetProblem() ? <Notice kind="er" text={sheetProblem()} /> : null}
          {!list ? (
            <Text style={{ color: palette.d }}>Reading the branches…</Text>
          ) : !list.length ? (
            <Text style={{ color: palette.d }}>No branches yet: make the first commit.</Text>
          ) : (
            <View style={{ flexDirection: "column" }}>
              {list.map((b) =>
                renaming() === b.name ? (
                  <View style={{ flexDirection: "row", gap: 6, alignItems: "center", paddingVertical: 2 }}>
                    <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
                      <Field value={renameTo()} onChange={({ value }: { value: string }) => renameTo.set(value)} onSubmit={() => rename(b)} accessibilityLabel={`New name for ${b.name}`} />
                    </View>
                    <Button size="sm" kind="primary" text="Rename" onPress={() => rename(b)} />
                    <Button size="sm" kind="ghost" text="Cancel" onPress={() => renaming.set("")} />
                  </View>
                ) : (
                  <UiRow
                    glyph={b.current ? "check" : "branch"}
                    glyphTone={b.current ? "ok" : "d"}
                    text={b.name}
                    note={b.current ? "current" : b.remote ? `on ${b.remote}` : b.upstream ? `→ ${b.upstream}` : undefined}
                    selected={b.current}
                    quiet
                    trailing={
                      b.remote ? undefined : (
                        <View style={{ flexDirection: "row", gap: 2 }}>
                          <IconButton icon="push" size={24} title={upstreamText(b)} label={`${upstreamText(b)}: ${b.name}`} onPress={() => void run("Setting the upstream…", (d) => toggleUpstream(d, b), b.upstream ? `${b.name} tracks nothing now.` : `${b.name} is tracked.`).then(() => openSheet("branches"))} />
                          <IconButton icon="rename" size={24} title="Rename" label={`Rename ${b.name}`} onPress={() => (sheetProblem.set(""), renameTo.set(b.name), renaming.set(b.name))} />
                          <IconButton icon="trash" size={24} title="Delete" label={`Delete ${b.name}`} onPress={() => remove(b)} />
                        </View>
                      )
                    }
                    onPress={() => {
                      if (b.current || blocked()) return;
                      close();
                      void run(`Switching to ${b.name}…`, (d) => switchTo(d, b.name), `On ${b.name}.`);
                    }}
                  />
                ),
              )}
            </View>
          )}
        </Modal>
      );
    }
    const list = stashes();
    const save = () => {
      if (blocked()) return;
      const note = stashNote();
      void run("Stashing…", (d) => stashSave(d, note), "Stashed the changes.").then((ok) => {
        if (ok) stashNote.set("");
        void openSheet("stashes");
      });
    };
    return (
      <Modal title="Stashes" width={460} onClose={close}>
        <View style={{ flexDirection: "row", gap: 6, alignItems: "flex-end" }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
            <Field label="Put every change away" value={stashNote()} onChange={({ value }: { value: string }) => stashNote.set(value)} onSubmit={save} placeholder="A note (optional)" />
          </View>
          <Button kind="primary" icon="archive" text="Stash" disabled={!!pending()} onPress={save} />
        </View>
        {sheetProblem() ? <Notice kind="er" text={sheetProblem()} /> : null}
        {!list ? (
          <Text style={{ color: palette.d }}>Reading the stashes…</Text>
        ) : !list.length ? (
          <Text style={{ color: palette.d }}>No stashes. A stash keeps changes aside without a commit.</Text>
        ) : (
          <View style={{ flexDirection: "column" }}>
            {list.map((s) => (
              <UiRow
                glyph="archive"
                text={s.ref}
                note={s.text}
                quiet
                trailing={
                  <View style={{ flexDirection: "row", gap: 4 }}>
                    <Button size="sm" text="Apply" disabled={!!pending()} onPress={() => !blocked() && void run("Applying the stash…", (d) => stashApply(d, s.ref), `Applied ${s.ref}.`).then(close)} />
                    <IconButton
                      icon="trash"
                      size={24}
                      title="Drop"
                      onPress={() =>
                        confirm.set({
                          title: "Drop this stash?",
                          text: `${s.ref} (${s.text}) is deleted for good. This cannot be undone.`,
                          yes: "Drop",
                          run: () => void run("Dropping…", (d) => stashDrop(d, s.ref), `Dropped ${s.ref}.`).then(() => openSheet("stashes")),
                        })
                      }
                    />
                  </View>
                }
              />
            ))}
          </View>
        )}
      </Modal>
    );
  }

  /** Create pull request: read, then the pull request the branch has, the push asked first, the form, or the one created. */
  function prSheet() {
    if (!pr.open()) return null;
    const i = pr.info();
    const made = pr.created() ?? i?.existing;
    const web = (n: number) => {
      const c = cwd();
      if (c) void openOnGitHub(c, n).then((r) => !r.ok && pr.problem.set(r));
    };
    const why = pr.problem() ? <Notice kind="er" text={`${pr.problem()!.why} ${pr.problem()!.fix}`} /> : null;
    if (made)
      return (
        <Modal
          title={pr.created() ? `Pull request #${made.number} created` : `${i!.branch} has a pull request`}
          width={460}
          onClose={pr.close}
          footer={[<Button kind="ghost" text="Close" onPress={pr.close} />, <Button kind="primary" icon="external" text={`Open #${made.number} on GitHub`} onPress={() => web(made.number)} />]}
        >
          {why}
          <Text style={{ color: palette.d2 }}>{pr.created() ? "It shows in the Pull requests tab on its next read (r)." : `#${made.number} is open for ${i!.branch}: new commits pushed to the branch go to it.`}</Text>
          <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{made.url}</Text>
        </Modal>
      );
    if (pr.asking() && i)
      return (
        <Modal
          title={`Push ${i.branch}`}
          width={420}
          onClose={() => pr.asking.set(false)}
          footer={[<Button kind="ghost" text="Not now" onPress={() => pr.asking.set(false)} />, <Button kind="primary" icon="push" text={pr.busy() ?? "Push and create"} disabled={!!pr.busy()} onPress={() => void pr.push()} />]}
        >
          <Text style={{ color: palette.d2 }}>
            {i.upstream ? `${i.branch} has ${i.unpushed} commit${i.unpushed === 1 ? "" : "s"} GitHub does not have. Push them, then create the pull request?` : `${i.branch} is not on GitHub yet. Push it to origin and track it, then create the pull request?`}
          </Text>
        </Modal>
      );
    const n = pr.ahead()?.length;
    return (
      <Modal
        title={i ? `Pull request for ${i.branch}` : "Create pull request"}
        width={560}
        onClose={pr.close}
        footer={[
          <Button kind="ghost" text="Cancel" onPress={pr.close} />,
          <Button kind="primary" icon="pr" text={pr.busy() ?? (i && (!i.upstream || i.unpushed) ? "Push and create…" : "Create pull request")} disabled={!pr.ready()} onPress={() => void pr.create()} />,
        ]}
      >
        {why}
        {!i ? (
          pr.busy() ? <Loading text="Reading the branch…" rows={3} /> : null
        ) : (
          <View style={{ flexDirection: "column", gap: 12 }}>
            <View style={{ flexDirection: "row", alignItems: "flex-end", flexWrap: "wrap", gap: 10 }}>
              <Choose label="Into" options={i.bases} value={pr.base()} onChange={(b) => void pr.pick(b)} width={22} />
              <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d, paddingBottom: 6 }}>{n === undefined ? "reading commits…" : `← ${i.branch} · ${n} commit${n === 1 ? "" : "s"}`}</Text>
            </View>
            {!i.upstream ? <Notice kind="at" text={`${i.branch} is not on GitHub yet: Create pushes it first, after you say yes.`} /> : null}
            <Field label="Title" value={pr.title()} onChange={({ value }: { value: string }) => pr.title.set(value)} placeholder="What it changes" />
            <Field label="Description" value={pr.body()} onChange={({ value }: { value: string }) => pr.body.set(value)} multiline style={{ height: 120 }} placeholder="Why, and how to check it" />
            <Check checked={pr.draft()} label="Create as a draft" onChange={(v) => pr.draft.set(v)} />
          </View>
        )}
      </Modal>
    );
  }

  function rowMenu() {
    const m = menu();
    if (!m) return null;
    const gone = m.file.kind === "deleted";
    const go = (f: () => void) => () => (menu.set(undefined), f());
    return (
      // A press anywhere else closes it.
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={() => menu.set(undefined)}>
        <MenuList width={220} style={{ position: "absolute", left: Math.max(0, m.x - 4), top: m.y }}>
          <MenuRow text="Open diff" icon="git" onPress={go(() => press(m.staged, m.file))} />
          <MenuRow text="Open file" icon="file" disabled={gone} onPress={go(() => openPicked(m.file))} />
          <MenuRule />
          <MenuRow text="Rename…" icon="rename" disabled={gone || !!busy()} onPress={go(() => (newName.set(m.file.path.slice(m.file.path.lastIndexOf("/") + 1)), nameWhy.set(""), naming.set(m.file)))} />
          <MenuRule />
          <MenuRow text="Open in default app" icon="external" disabled={gone} onPress={go(() => outside(m.file, openOutside))} />
          <MenuRow text="Show in file manager" icon="folder-open" disabled={gone} onPress={go(() => outside(m.file, revealFile))} />
          <MenuRule />
          <MenuRow text="Delete" icon="trash" danger disabled={gone || !!busy()} onPress={go(() => deleteOne(m.file))} />
        </MenuList>
      </View>
    );
  }

  function nameSheet() {
    const c = naming();
    if (!c) return null;
    const close = () => naming.set(undefined);
    return (
      <Modal title={`Rename ${c.path}`} width={400} onClose={close} footer={[<Button kind="ghost" text="Cancel" onPress={close} />, <Button kind="primary" text="Rename" onPress={rename} />]}>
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
        width={400}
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
