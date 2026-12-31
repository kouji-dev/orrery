// The Review tab on the desktop: the changed files (new ones against empty), the picked file's diff with a comment on any
// line or lines (a press on a number, the + beside it, a drag over several). The comments are the app's threads (decision
// 0217): drawn between the lines, written, answered, resolved and sent in the app's card. A file row's menu
// (a right click, or shift+F10; the arrows, enter and esc walk it) shows its diff, opens it in Files or copies its path.
// The list reads again when a file changes while the tab is shown.
// In an app with no threads, Review keeps its own: a queue per agent with an overall note (the board's Review card) and
// Feedback, every agent's queue, each sent its own as one message, as the terminal's (`./review`).

import { agents, desk, followed, live, notify, run, sessionLabel } from "@getorrery/app";
import {
  Badge,
  batch,
  Button,
  cleanup,
  Close,
  cutMiddle,
  computed,
  DiffView,
  ds,
  effect,
  Empty,
  Field,
  focusRing,
  Icon,
  IconButton,
  keymap,
  List,
  Loading,
  MenuList,
  MenuRow,
  MenuRule,
  Modal,
  Muted,
  Notice,
  palette,
  radius,
  Scroll,
  Seg,
  signal,
  Text,
  untracked,
  View,
  ViewBar,
  tip,
} from "@getorrery/app/ui";
// By namespace: `ThreadNote` is not in an older app's kit (`threads` in ./review).
import * as kit from "@getorrery/app/ui";
import {
  commentCounts,
  discardQuestion,
  filePatch,
  hasLongLine,
  lineInFile,
  lineInPatch,
  lineKey,
  lineOfComment,
  lineText,
  loadList,
  loadCommented,
  loadWhole,
  moved,
  NEW_MAX,
  nextItem,
  openInFiles,
  patchCache,
  PER_MESSAGE,
  putAgent,
  queuedCount,
  readQueue,
  saveQueue,
  sendQueue,
  setLineComment,
  sideText,
  spotsOf,
  threads,
  type Comment,
  type FilePatch,
  type Listing,
  type ListFile,
  type Problem,
  type Queued,
  type Side,
  WORKTREE_WATCH,
} from "./review";
import { diffLayout } from "./layout";

/** An older app's kit has no `DiffStay`; there a patch read again keeps the scroll, not the change that is read. */
const Diff = (kit as { DiffStay?: typeof kit.DiffStay }).DiffStay ?? DiffView;
const name = (p: string) => p.slice(p.lastIndexOf("/") + 1);
const dir = (p: string) => p.slice(0, Math.max(0, p.lastIndexOf("/") + 1));
const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
const byFile = (cs: Comment[]) => {
  const m = new Map<string, Comment[]>();
  for (const c of cs) m.set(c.path, [...(m.get(c.path) ?? []), c]);
  return m;
};
/** Scrolls a `List` so item `i` is in the middle, only when it is out of view (`scrollToIndex` always moves). */
async function reveal(list: any, i: number, size: number) {
  const [m, at] = await Promise.all([list.measure(), list.measureScrollPosition()]);
  const rows = Math.floor((m?.bounds?.size?.height ?? 0) / size);
  if (at && i > at.index && i < at.index + rows - 1) return;
  list.scrollToIndex({ index: i, viewPosition: 0.5 });
}
type MenuItem = { text: string; icon: string; disabled?: boolean; run: () => void };
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
// The shell's refusals are lower case without a stop: read as two sentences.
const said = (p: Problem) => `${cap(p.why).replace(/\.?$/, ".")} ${cap(p.fix).replace(/\.?$/, ".")}`;
const lineLabel = (c: Comment) => {
  const at = lineOfComment(c);
  return at ? `${at.side === "old" ? "−" : ""}:${at.line + 1}` : c.header.startsWith("@@") ? "hunk" : c.where || "file";
};

export default function DesktopReview() {
  // The list is git's numstat only; a file's patch is read when it is shown, and kept until the list is read again.
  const list = signal<Listing | undefined>(undefined);
  const picked = signal("");
  /** The comment being written; `of`: the patch it was begun on, whose line it quotes whatever is read since. */
  const draft = signal<{ side: Side; line: number; text: string; of: FilePatch } | undefined>(undefined);
  const layout = diffLayout();
  const problems = signal<Record<string, Problem>>({});
  const sending = signal(false);
  const feedback = signal(false);
  // Queued agents' commented files, read when Feedback opens, to say which comments' lines moved.
  const diffs = signal<Record<string, FilePatch[] | undefined>>({});
  const version = signal(0);
  const cache = patchCache(() => version.update((n) => n + 1));

  const agent = followed;
  const files = computed(() => {
    const l = list();
    return l?.ok ? l.files : [];
  });
  const file = computed(() => files().find((f) => f.path === picked()) ?? files()[0]);
  /** A string: each row reads it, and only a change of the shown file reaches them. */
  const shown = computed(() => file()?.path ?? "");
  const patchState = (path: string) => (version(), cache.get(path));
  /** The folder the list was read in: another one may hold a file of the same path. */
  const folder = signal("");
  const kept = computed<{ dir: string; file: FilePatch } | undefined>((prev) => {
    const s = patchState(shown());
    if (s?.state === "ok") return { dir: folder(), file: s.file };
    return s?.state !== "failed" && prev?.file.path === shown() && prev.dir === folder() ? prev : undefined;
  });
  /** The shown file's patch; a live read drops the patches: the one drawn stays until its new one is read. */
  const shownPatch = () => kept()?.file;
  /** A string: the same patch read again makes no new diff. */
  const patchText = computed(() => (shownPatch() ? filePatch(shownPatch()!) : ""));
  /** Empty is no language; none given is each file's own. */
  const language = computed(() => (hasLongLine(patchText()) ? "" : undefined));
  /** Between a line of the file and the diff's own count (`lineInPatch`). */
  const inPatch = <T extends { side: Side; line: number }>(a: T): T[] => {
    const line = shownPatch() && lineInPatch(shownPatch()!, a.side, a.line);
    return line === undefined ? [] : [{ ...a, line }];
  };
  const inFile = (side: Side, at: number) => (shownPatch() ? lineInFile(shownPatch()!, side, at) : at);
  const mine = () => readQueue()[agent()?.id ?? ""];
  const comments = () => mine()?.comments ?? [];
  const note = () => mine()?.note ?? "";
  /** The threads on lines of a changed file, by the file. */
  const marks = () => (threads?.of() ?? []).flatMap((m) => ("file" in m.place ? [{ path: String(m.place.file), n: m.comments, m }] : []));
  const perFile = computed(() => commentCounts(threads ? marks().filter((x) => x.m.state === "open") : comments()));
  const here = computed(() => marks().filter((x) => x.path === shown()).map((x) => x.m));
  // The shown file whole, both its sides: what its threads are looked for in. Read once for a listing, and only when the
  // file has a thread or a comment begins; the one before stays while it is read again.
  const whole = signal<FilePatch | undefined>(undefined);
  let asked: { list: Listing; path: string; file: Promise<FilePatch | undefined> } | undefined;
  const readWhole = (f: ListFile): Promise<FilePatch | undefined> => {
    const l = list();
    const dir = cwd();
    if (!l || !dir || f.binary) return Promise.resolve(undefined);
    if (asked?.list !== l || asked.path !== f.path) {
      const read = { list: l, path: f.path, file: loadWhole(dir, f) };
      asked = read;
      void read.file.then((w) => asked === read && whole.set(w));
    }
    return asked!.file;
  };
  effect(() => {
    list();
    const f = file();
    if (f && here().length) untracked(() => void readWhole(f));
  });
  /** Where each thread of the shown file stands now; one that cannot be found is counted over the diff. */
  const spots = computed(() => {
    const w = whole();
    if (!threads || !w || w.path !== shown()) return [];
    return spotsOf(here(), (side) => sideText(w, side), threads.find);
  });
  const total = computed(() => files().reduce((t, f) => ({ added: t.added + f.added, deleted: t.deleted + f.deleted }), { added: 0, deleted: 0 }));
  const phase = computed(() => {
    if (!agent()) return "none";
    const l = list();
    return !l ? "reading" : !l.ok ? "failed" : l.files.length ? "files" : "empty";
  });
  const setMine = (cs: Comment[], n = note()) => {
    const a = agent();
    if (a) saveQueue(putAgent(readQueue(), a, cs, n));
  };

  // The list for the folder followed, again when a file of it changes while the tab is shown (`live`); an answer for
  // a folder left meanwhile is dropped. Each read drops the patches: the shown one is read again (kept on screen meanwhile).
  const cwd = computed(() => agent()?.cwd);
  const follow = live(
    cwd,
    loadList,
    (l, dir) =>
      batch(() => {
        cache.drop(dir);
        if (dir !== folder()) {
          folder.set(dir);
          asked = undefined;
          whole.set(undefined);
        }
        list.set(l);
      }),
    WORKTREE_WATCH,
  );
  const load = follow.now;
  cleanup(follow.stop);
  effect(() => follow.sync(cwd(), desk.self.shown()));
  // The shown file's patch, read once per listing (a refresh drops them all).
  effect(() => {
    const f = file();
    if (f) untracked(() => void cache.want(f));
  });
  // Another file shown (picked, or the picked one gone after a refresh) drops the draft: its line was in the old one.
  effect(() => {
    shown();
    folder();
    untracked(() => draft.set(undefined));
  });

  const keep = () => {
    const d = draft();
    if (d) setMine(setLineComment(comments(), d.of, d.side, d.line, d.text));
    draft.set(undefined);
  };
  /** Where the pointer is: a press on a line's number does not say. */
  let pointer: { x: number; y: number } | undefined;
  /** Opens the app's box for the diff's lines `start` to `end` of the shown file, at the press. */
  const comment = async (t: NonNullable<typeof threads>, side: Side, start: number, end: number, e?: { pagePosition?: { x: number; y: number } }) => {
    const f = file();
    const p = shownPatch();
    if (!f || !p) return;
    const at = e?.pagePosition ?? pointer;
    const lines: [number, number] = [inFile(side, Math.min(start, end)) + 1, inFile(side, Math.max(start, end)) + 1];
    const w = await readWhole(f);
    // Not read whole: the lines' own words, without what stands around them.
    const quote = Array.from({ length: lines[1] - lines[0] + 1 }, (_, i) => lineText(p, side, lines[0] - 1 + i) ?? "").join("\n");
    const r = await t.write(w ? t.place(f.path, sideText(w, side), lines, side) : { file: f.path, lines, side, quote }, at);
    if (!r.ok) notify("refused" in r ? said(r.refused) : `The comment box did not open: ${r.error}`);
  };
  const begin = (side: Side, line: number) => {
    const f = shownPatch();
    if (!f) return;
    const had = comments().find((c) => c.path === f.path && c.header === `L:${side}:${line}`);
    draft.set({ side, line, text: had?.text ?? "", of: f });
  };
  /** The commented files of a queue, read now (new files against empty): what its comments are checked against. */
  const readCommented = (cwd: string, cs: Comment[]) => loadCommented(cwd, [...new Set(cs.map((c) => c.path))]);
  /** Whether the focused agent's comment's line moved, from the patches already read: unknown until its file is. */
  const staleHere = (c: Comment) => {
    if (!lineOfComment(c)) return false;
    if (!files().some((f) => f.path === c.path)) return true;
    const p = patchState(c.path);
    return p?.state === "ok" ? moved(c, [p.file]) : false;
  };
  const diffOf = (q: Queued) => diffs()[q.agent];
  const openFeedback = async () => {
    feedback.set(true);
    const here = agent();
    for (const q of Object.values(readQueue())) {
      // exec runs on the focused agent's machine: an agent on another one is not checked.
      if (q.machine !== here?.machine) continue;
      const fs = await readCommented(q.cwd, q.comments);
      diffs.update((m) => ({ ...m, [q.agent]: fs }));
    }
  };
  const send = async (only?: string[]) => {
    if (sending()) return;
    sending.set(true);
    const all = Object.fromEntries(Object.values(readQueue()).map((q) => [q.agent, diffOf(q)]));
    const a = agent();
    if (a && readQueue()[a.id]) all[a.id] = await readCommented(a.cwd, comments());
    const r = await sendQueue(all, only);
    sending.set(false);
    problems.update((p) => {
      const next = { ...p };
      for (const id of only ?? Object.keys(p)) delete next[id];
      return { ...next, ...r.problems };
    });
    if (r.sent) notify(`Review sent: ${plural(r.sent, "comment")}.`);
    if (!Object.keys(r.problems).length && !only && !queuedCount(readQueue())) feedback.set(false);
  };
  /** The agent whose queued comments Discard asks about. */
  const discarding = signal<string | undefined>(undefined);
  const askDiscard = (id: string) => (readQueue()[id] ? discarding.set(id) : discard(id));
  const discard = (id: string) => {
    const q = { ...readQueue() };
    delete q[id];
    saveQueue(q);
    problems.update((p) => {
      const { [id]: _, ...rest } = p;
      return rest;
    });
  };

  /** up / down: the next file in the list (none while Feedback or a question is up). */
  const step = (by: 1 | -1) => {
    if (feedback() || discarding()) return;
    const fs = files();
    const i = fs.findIndex((f) => f.path === shown());
    const next = fs[Math.min(fs.length - 1, Math.max(0, i + by))];
    if (next) picked.set(next.path);
  };
  // The row's menu (a right click, or shift+F10 on the shown file, as Changes'); `at` is the item the arrows are on.
  const menu = signal<{ x: number; y: number; file: ListFile; at: number } | undefined>(undefined);
  const enabled = (f: ListFile) => menuItems(f).map((it) => (it === "rule" ? null : !!it.disabled));
  const openMenu = (ev: any, f: ListFile) => {
    draft.set(undefined);
    pressed = f.path;
    picked.set(f.path);
    menu.set({ x: ev?.pagePosition?.x ?? 0, y: ev?.pagePosition?.y ?? 0, file: f, at: -1 });
  };
  /** shift+F10: the shown file's menu beside its row, the first item ready for the arrows. */
  // shortcut: the row's place is counted at the list's 28-point rows; measure the row if a menu lands off it.
  const menuByKey = async () => {
    const f = file();
    if (!f || !lst) return;
    const i = files().findIndex((x) => x.path === f.path);
    const [m, top] = await Promise.all([lst.measure(), lst.measureScrollPosition()]);
    const h = m?.bounds?.size?.height ?? 0;
    const y = (m?.pagePosition?.y ?? 0) + Math.min(Math.max(0, (i - (top?.index ?? 0)) * 28 + 28), Math.max(0, h - 28));
    menu.set({ x: (m?.pagePosition?.x ?? 0) + 40, y, file: f, at: nextItem(enabled(f), -1, 1) });
  };
  /** The arrows walk the open menu's items, else the files. */
  const arrow = (by: 1 | -1) => {
    const m = menu();
    if (m) return menu.set({ ...m, at: nextItem(enabled(m.file), m.at, by) });
    step(by);
  };
  const choose = () => {
    const m = menu();
    const it = m && menuItems(m.file)[m.at];
    if (!m || !it || it === "rule" || it.disabled) return;
    menu.set(undefined);
    it.run();
  };
  cleanup(
    keymap.bind(
      {
        r: () => void load(),
        enter: () => (menu() ? choose() : feedback() ? void send() : undefined),
        up: () => arrow(-1),
        down: () => arrow(1),
        "shift+f10": () => (menu() || feedback() || discarding() || phase() !== "files" ? undefined : void menuByKey()),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(keymap.bind("escape", () => (menu() ? menu.set(undefined) : discarding() ? discarding.set(undefined) : draft() ? draft.set(undefined) : feedback.set(false)), { when: "always" }));

  // A file shown other than by a press on its row (the first after a read, the picked one gone) is scrolled into view.
  // `lst` is set once the List answers: nsh's other copies never do.
  let lst: any;
  let pressed = "";
  const showFile = () => {
    const i = files().findIndex((f) => f.path === shown());
    if (lst && i >= 0) reveal(lst, i, 28).catch(() => {});
  };
  effect(() => {
    const own = shown() === pressed;
    pressed = "";
    if (!own) untracked(showFile);
  });

  // Made once, here: a list made in a child expression is made anew when a signal it reads changes. The `List` makes
  // only the rows near the viewport and recycles them as it scrolls; a recycled row reads its new file through `f`.
  const fileList = (
    <List
      ref={(r: any) => void r?.measure?.().then(() => ((lst = r), untracked(showFile)), () => {})}
      style={{ flexGrow: 1, flexBasis: 0 }} contentStyle={{ paddingVertical: 4 }} each={files()} keyExtractor={(f: ListFile) => f.path} estimatedItemSize={28}>
      {(f: () => ListFile) => fileRow(f)}
    </List>
  );

  // What the pane shows, as one word: with the shown file, all that makes it anew. A patch read again reaches the diff
  // drawn, which keeps its place (`DiffStay`), its marked lines, its unfolded threads and the comment being typed.
  const shows = computed(() => {
    const f = file();
    if (!f) return "none";
    // A new file is known to be binary only once its patch is read.
    if (f.binary || shownPatch()?.binary) return "binary";
    if (shownPatch()) return "diff";
    return patchState(f.path)?.state === "failed" ? "failed" : "reading";
  });
  // Another folder's file of the same path is another file: made anew, from its top.
  const content = computed(() => (folder(), patchPane(shows(), shown())));

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", backgroundColor: ds.bg }}>
      {header()}
      <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "row", minHeight: 0 }}>{body()}</View>
      {threads ? null : queue()}
      {rowMenu()}
      {feedback() ? dialog() : null}
      {discarding() ? confirmDiscard() : null}
    </View>
  );

  /** Discard asks first: the queued comments cannot come back. */
  function confirmDiscard() {
    const id = discarding()!;
    const q = readQueue()[id];
    const close = () => discarding.set(undefined);
    if (!q) return null;
    const ask = discardQuestion(q);
    return (
      <Modal
        title={ask.title}
        size="sm"
        onClose={close}
        footer={[
          <Button kind="ghost" text="Cancel" onPress={close} />,
          <Button kind="danger" text="Discard" onPress={() => (close(), discard(id))} />,
        ]}
      >
        <Text style={{ color: palette.d2 }}>{ask.text}</Text>
      </Modal>
    );
  }

  function header() {
    const fs = files();
    const n = queuedCount(readQueue());
    return (
      <ViewBar style={{ gap: 10, paddingRight: 12, backgroundColor: ds.panel }}>
        <Icon name="feedback" size={14} />
        <Text style={{ fontWeight: "600", color: palette.ink }}>Review</Text>
        <Muted numberOfLines={1} style={{ flexShrink: 1000, minWidth: 0, fontSize: 12 }}>{sessionLabel()}</Muted>
        {fs.length ? (
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>
            {`${plural(fs.length, "file")} · `}
            <Text style={{ color: palette.ok }}>{`+${total().added}`}</Text>
            <Text style={{ color: palette.er }}>{` −${total().deleted}`}</Text>
          </Text>
        ) : null}
        <View style={{ flexGrow: 1 }} />
        {fs.length ? (
          <Seg
            label="Diff layout"
            options={[
              { value: "unified", icon: "file", label: "Unified" },
              { value: "split", icon: "split", label: "Side by side" },
            ]}
            value={layout.form()}
            onChange={(v) => layout.pick(v === "split" ? "split" : "unified")}
          />
        ) : null}
        {threads ? null : (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 4 }}>
            <IconButton icon="feedback" size="sm" title="Feedback · queued review comments" active={feedback()} onPress={() => void openFeedback()} />
            {n ? <Badge text={String(n)} tint="ac" /> : null}
          </View>
        )}
        <IconButton icon="refresh" size="sm" title="Read the diff again (r)" onPress={() => void load()} />
      </ViewBar>
    );
  }

  /** The kit's empty state, centred in what is left; no icon and `"error"`: a failure. */
  function quiet(icon: string | undefined, text: string, body?: string, action?: any, tone?: "error") {
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
        <Empty icon={icon} text={text} body={body} action={action} tone={tone} />
      </View>
    );
  }
  /** The kit's loading bars, as tall as what replaces them. A declaration, hoisted as `quiet` is: the pane may draw
   *  before this line has run (a const here threw "reading is not initialized"). */
  function reading(text: string) {
    return (
      <View style={{ padding: 12 }}>
        <Loading text={text} rows={4} />
      </View>
    );
  }

  /** The new files past the first `NEW_MAX` (listed and reviewable), named under the list. */
  function newFiles() {
    const l = list();
    const u = l?.ok ? l.untracked : [];
    const n = u.length;
    return n ? <Notice kind="info" text={n === 1 ? `${u[0]} is new and not listed: only the first ${NEW_MAX} new files are.` : `${n} more new files are not listed: only the first ${NEW_MAX} are.`} /> : null;
  }

  function failed() {
    const l = list();
    return l && !l.ok ? l : { why: "", fix: "" };
  }

  // Reads `phase()` only: the file list is made once (`fileList`) and placed here, never per pick, comment or keystroke.
  function body() {
    const p = phase();
    if (p === "none") return quiet("feedback", "Open a session to review its changes.");
    if (p === "reading") return reading("Reading the diff…");
    if (p === "failed") return quiet(undefined, failed().why, failed().fix, <Button size="sm" text="Try again" onPress={() => void load()} />, "error");
    if (p === "empty") return quiet("check-circle", "No changes since the last commit.", undefined, <Button size="sm" text="Refresh" onPress={() => void load()} />);
    return (
      <View style={{ flexGrow: 1, flexDirection: "row", minHeight: 0 }}>
        {/* Gives way first in a narrow pane: the diff keeps the room. */}
        <View style={{ flexBasis: 240, flexShrink: 1, minWidth: 120, borderRightWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          {fileList}
          {newFiles() ? <View style={{ padding: 8 }}>{newFiles()}</View> : null}
        </View>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
          {title()}
          {content()}
        </View>
      </View>
    );
  }

  /** A file's path (a rename's both), and as shown: cut in the middle, the whole as its tooltip (UX C21). */
  function fullPath(f: ListFile) {
    return f.from ? `${f.from} → ${f.path}` : f.path;
  }
  function shownPath(f: ListFile) {
    return f.from ? `${cutMiddle(f.from, 40)} → ${cutMiddle(f.path, 40)}` : cutMiddle(f.path, 60);
  }

  /** The shown file's name, over its diff. */
  function title() {
    const f = file();
    if (!f) return null;
    return (
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, height: 30, gap: 6, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Icon name="file" size={14} />
        <Text tooltip={tip(shownPath(f) === fullPath(f) ? undefined : fullPath(f))} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>
          {shownPath(f)}
        </Text>
      </View>
    );
  }

  /** The shown file's diff, or what stands for it. Reads its signals in props and child expressions only: it is made once per file and per `shows()`. */
  function patchPane(what: ReturnType<typeof shows>, path: string) {
    if (what === "none") return null;
    if (what === "binary") return quiet("file", "Binary file: no lines to show.", path);
    if (what === "reading") return reading("Reading the file's diff…");
    if (what === "failed") return <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column" }}>{unread(path)}</View>;
    return threads ? threadDiff(threads) : queueDiff(path);
  }
  function unread(path: string) {
    const s = patchState(path);
    if (s?.state !== "failed") return null;
    return quiet(undefined, s.why, s.fix, <Button size="sm" text="Try again" onPress={() => file() && void cache.want(file()!, true)} />, "error");
  }

  /** The row menu's items for `f`, in order; `"rule"` between groups. Nothing in it changes a file. */
  function menuItems(f: ListFile): (MenuItem | "rule")[] {
    const dir = cwd();
    return [
      { text: "Show diff", icon: "git", run: () => (pressed = f.path, picked.set(f.path)) },
      { text: "Open file", icon: "file", disabled: !dir, run: () => dir && void openInFiles(dir, f.path).then((why) => why && notify(why)) },
      "rule",
      { text: "Copy path", icon: "copy", run: () => void run("clipboard", [f.path]).then((r) => notify(r.ok ? `Copied: ${f.path}` : "The path was not copied: select it and copy it by hand.")) },
    ];
  }

  function rowMenu() {
    const m = menu();
    if (!m) return null;
    return (
      // A press anywhere else closes it.
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={() => menu.set(undefined)}>
        <MenuList width={200} style={{ position: "absolute", left: Math.max(0, m.x - 4), top: m.y }}>
          {menuItems(m.file).map((it, i) =>
            it === "rule" ? (
              <MenuRule />
            ) : (
              // The item the arrows are on: the hover's fill (the kit's MenuRow has no focus of its own).
              <View style={{ borderRadius: radius.xs, backgroundColor: i === m.at ? ds.hover : "transparent" }}>
                <MenuRow text={it.text} icon={it.icon} disabled={it.disabled} onPress={() => (menu.set(undefined), it.run())} />
              </View>
            ),
          )}
        </MenuList>
      </View>
    );
  }

  /** One row, made once per path: every prop reads its signal through a getter, so a change updates it in place. */
  function fileRow(f: () => ListFile) {
    const on = () => f().path === shown();
    const n = () => perFile().get(f().path) ?? 0;
    return (
      <View
        onPress={() => {
          draft.set(undefined);
          pressed = f().path;
          picked.set(f().path);
        }}
        onContextMenu={(ev: any) => openMenu(ev, f())}
        hoverStyle={{ backgroundColor: on() ? palette.sel : palette.chip }}
        focusVisibleStyle={focusRing()}
        style={{
          flexDirection: "row",
          alignItems: "center",
          height: 28,
          gap: 6,
          paddingLeft: 10,
          paddingRight: 10,
          borderLeftWidth: 2,
          borderLeftColor: on() ? palette.pri : "transparent",
          backgroundColor: on() ? palette.sel : "transparent",
          cursor: "pointer",
        }}
      >
        <Text style={{ numberOfLines: 1, flexShrink: 0, maxWidth: 150, color: on() ? palette.ink : palette.d2 }}>{name(f().path)}</Text>
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, fontSize: 11, color: palette.d }}>{dir(f().path)}</Text>
        {f().isNew ? <Badge text="new" tint="ok" /> : null}
        {n() ? <Badge text={String(n())} tint="ac" /> : null}
        <Text style={{ fontFamily: ds.mono, fontSize: 11 }}>
          <Text style={{ color: palette.ok }}>{f().added ? `+${f().added}` : ""}</Text>
          <Text style={{ color: palette.er }}>{f().deleted ? ` −${f().deleted}` : ""}</Text>
        </Text>
      </View>
    );
  }

  /** The file's diff with its threads between the lines. */
  function threadDiff(t: NonNullable<typeof threads>) {
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        {whole()?.path === shown() ? <kit.ThreadsLost of={here()} found={spots().map((x) => x.id)} onPress={(e) => void t.open(undefined, e)} /> : null}
        <View onMouseMove={(e: { pagePosition?: { x: number; y: number } }) => void (pointer = e?.pagePosition)} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
        <Diff
          style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
          patch={patchText()}
          language={language()}
          layout={layout.form()}
          fontFamily={ds.mono}
          annotations={spots().flatMap(({ id, side, line }) => inPatch({ id, side, line }))}
          onLineNumberPress={({ line }: { line: { side: Side; line: number } }) => void comment(t, line.side, line.line, line.line)}
          renderAddAnnotation={(r: { side: Side; start: number; end: number }) => (
            <View accessibilityLabel="Comment on these lines" onPress={(e: any) => void comment(t, r.side, r.start, r.end, e)} focusVisibleStyle={focusRing()} style={{ width: 16, height: 16, borderRadius: 4, alignItems: "center", justifyContent: "center", backgroundColor: palette.pri, cursor: "pointer" }}>
              <Text style={{ fontSize: 12, fontWeight: "700", color: palette.onPri }}>+</Text>
            </View>
          )}
          // Called once and untracked: what changes is looked up inside the props.
          renderAnnotation={(a: { id: string }) => {
            const m = here().find((x) => x.thread === a.id);
            return m ? <kit.ThreadNote of={here().find((x) => x.thread === a.id) ?? m} at={spots().find((s) => s.id === a.id)?.at} onOpen={(at) => void t.open(m.thread, at)} /> : <View />;
          }}
        />
        </View>
      </View>
    );
  }

  /** The same with Review's own queue: an app with no threads. */
  function queueDiff(path: string) {
    // Where the draft is, never its words: a key typed in it makes no annotation anew.
    const drafted = computed(() => (draft() ? lineKey(draft()!.side, draft()!.line) : ""));
    const at = (id: string, header: string) => {
      const line = lineOfComment({ header });
      return line ? inPatch({ id, ...line }) : [];
    };
    const annotations = computed(() => [
      ...comments().flatMap((c) => (c.path === path && c.header !== drafted() ? at(c.header, c.header) : [])),
      ...at(`draft ${drafted()}`, drafted()),
    ]);
    /** A save took the draft's line out of the hunks: its box goes over the diff, words and all. */
    const adrift = computed(() => !!drafted() && !at("", drafted()).length);
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        {adrift() ? (
          <View style={{ flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair }}>
            <Text style={{ paddingHorizontal: 12, paddingTop: 6, fontSize: 12, color: palette.d2 }}>The file changed: this line is not in its diff now. The comment keeps the line's words.</Text>
            {editor()}
          </View>
        ) : null}
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
        <Diff
          style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
          patch={patchText()}
          language={language()}
          layout={layout.form()}
          fontFamily={ds.mono}
          annotations={annotations()}
          onLineNumberPress={({ line }: { line: { side: Side; line: number } }) => begin(line.side, inFile(line.side, line.line))}
          renderAddAnnotation={(r: { side: Side; end: number }) => (
            <View onPress={() => begin(r.side, inFile(r.side, r.end))} focusVisibleStyle={focusRing()} style={{ width: 16, height: 16, borderRadius: 4, alignItems: "center", justifyContent: "center", backgroundColor: palette.pri, cursor: "pointer" }}>
              <Text style={{ fontSize: 12, fontWeight: "700", color: palette.onPri }}>+</Text>
            </View>
          )}
          // Called once and untracked: what changes is looked up inside the props.
          renderAnnotation={(a: { id: string }) => (a.id.startsWith("draft") ? editor() : saved(path, a.id))}
        />
        </View>
      </View>
    );
  }

  /** A comment under its line, on the board's well: its text, a press edits it, ✕ removes it. */
  function saved(path: string, header: string) {
    const c = () => comments().find((x) => x.path === path && x.header === header);
    const at = lineOfComment({ header });
    if (!at) return <View />;
    return (
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8, margin: 6, padding: 8, borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <Icon name="feedback" size={14} tone="ac" />
        <Text onPress={() => begin(at.side, at.line)} focusVisibleStyle={focusRing()} style={{ flexGrow: 1, flexShrink: 1, minWidth: 0, color: palette.ink, cursor: "pointer" }}>{c()?.text ?? ""}</Text>
        <Close onPress={() => setMine(comments().filter((x) => x !== c()))} />
      </View>
    );
  }

  /** The comment box: enter or Comment keeps it, esc or Cancel drops the edit. */
  function editor() {
    return (
      <View style={{ flexDirection: "column", gap: 8, margin: 6, padding: 10, borderRadius: 8, borderWidth: 1, borderColor: palette.pri, backgroundColor: ds.panel }}>
        <Field
          value={draft()?.text ?? ""}
          onChange={({ value }: { value: string }) => draft.update((d) => d && { ...d, text: value })}
          onSubmit={keep}
          placeholder={`Comment on ${draft()?.side === "old" ? "deleted " : ""}line ${(draft()?.line ?? 0) + 1}`}
          autoFocus
        />
        <View style={{ flexDirection: "row", gap: 8, justifyContent: "flex-end" }}>
          <Button text="Cancel" kind="ghost" onPress={() => draft.set(undefined)} />
          <Button text="Comment" kind="primary" disabled={!draft()?.text.trim()} onPress={keep} />
        </View>
      </View>
    );
  }

  /** The focused agent's queue (the board's Review card): its comments by file, an overall note, Send and Discard. */
  function queue() {
    const cs = comments();
    const a = agent();
    const problem = a ? problems()[a.id] : undefined;
    if (!cs.length && !problem) return null;
    const groups = byFile(cs);
    const who = a?.name ?? "the agent";
    return (
      <View style={{ flexDirection: "column", flexShrink: 0, maxHeight: "45%", gap: 8, padding: 12, borderTopWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Icon name="feedback" size={14} />
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, color: palette.ink }}>
            {`Review · ${plural(cs.length, "comment")} in ${plural(groups.size, "file")}`}
          </Text>
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>sent as one turn</Text>
        </View>
        <Scroll style={{ flexShrink: 1 }}>
          <View style={{ flexDirection: "column", gap: 4 }}>
            {[...groups].map(([path, list]) => (
              <View style={{ flexDirection: "column", gap: 4 }}>
                <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{path}</Text>
                {list.map((c) => (
                  <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 8 }}>
                    <Text style={{ width: 44, flexShrink: 0, fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{lineLabel(c).replace(":", "L")}</Text>
                    <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", paddingVertical: 5, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
                      {c.quote ? <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{`“${c.quote}”`}</Text> : null}
                      <Text style={{ color: palette.ink }}>{c.text}</Text>
                      {staleHere(c) ? movedText() : null}
                    </View>
                    <Close dim onPress={() => setMine(comments().filter((x) => x !== c))} />
                  </View>
                ))}
              </View>
            ))}
          </View>
        </Scroll>
        {problem ? <Notice kind="er" text={said(problem)} /> : null}
        <Field value={note()} onChange={({ value }: { value: string }) => setMine(comments(), value)} placeholder="overall note (optional)" accessibilityLabel="Overall note" />
        <View style={{ flexDirection: "row", gap: 8, flexWrap: "wrap" }}>
          <Button
            text={sending() ? "Sending…" : `Send review to ${who}`}
            icon="enter"
            kind="primary"
            disabled={!cs.length || sending()}
            onPress={() => a && void send([a.id])}
          />
          <Button text="Discard" onPress={() => a && askDiscard(a.id)} />
        </View>
      </View>
    );
  }

  function movedText() {
    return <Text style={{ fontSize: 12, color: palette.at }}>the line moved or changed</Text>;
  }

  function movedNote(c: Comment, fs: FilePatch[] | undefined) {
    return fs && moved(c, fs) ? movedText() : null;
  }

  /** Feedback (the board's dialog): per agent its comments by file, each removable, a note; OK sends each its own. */
  function dialog() {
    const q = Object.values(readQueue());
    const n = queuedCount(readQueue());
    const close = () => feedback.set(false);
    return (
      <Modal
        title="Feedback"
        size="md"
        onClose={close}
        footer={
          <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexGrow: 1, flexShrink: 1, minWidth: 0, flexWrap: "wrap", justifyContent: "flex-end" }}>
            <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>OK sends each agent its comments as one message</Text>
            <Button text="Cancel" icon="close" onPress={close} />
            <Button text={sending() ? "Sending…" : "OK"} icon="enter" kind="primary" disabled={!n || sending()} onPress={() => void send()} />
          </View>
        }
      >
        {q.length ? (
          <View style={{ flexDirection: "column", gap: 14 }}>
            <Text style={{ fontSize: 13, color: palette.d }}>{`${plural(n, "comment")} · ${plural(q.length, "agent")}`}</Text>
            {q.map(group)}
          </View>
        ) : (
          <Empty icon="feedback" text="Nothing queued" body="Comment on a line of the diff: the comments wait here until OK sends them to their agent." />
        )}
      </Modal>
    );
  }

  function group(q: Queued) {
    const live = agents().find((a) => a.id === q.agent);
    const state = !live ? "closed" : live.state === "exited" ? "exited" : "";
    const problem = problems()[q.agent];
    const over = q.comments.length - PER_MESSAGE;
    const fs = diffOf(q);
    const remove = (c: Comment) => saveQueue(putAgent(readQueue(), { id: q.agent, name: q.name, cwd: q.cwd, machine: q.machine }, q.comments.filter((x) => x !== c), q.note));
    return (
      <View style={{ flexDirection: "column", gap: 8 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <View style={{ width: 7, height: 7, borderRadius: radius.pill, backgroundColor: state ? palette.dd : palette.ok }} />
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 13, color: palette.d2 }}>{q.name}</Text>
          <Badge text={String(q.comments.length)} />
          {state ? <Badge text={state} tint="er" /> : null}
          <View style={{ flexGrow: 1 }} />
          <Button text="Discard" icon="trash" kind="ghost" size="sm" onPress={() => askDiscard(q.agent)} />
        </View>
        {state ? <Text style={{ fontSize: 12, color: palette.d }}>{`${q.name} ${state === "closed" ? "is closed" : "has exited"}: these can no longer be sent to it. Copy what you need, then discard them.`}</Text> : null}
        {problem ? <Notice kind="er" text={said(problem)} /> : null}
        {over > 0 ? <Notice kind="info" text={`${PER_MESSAGE} comments go in one message: ${over} stay queued for the next.`} /> : null}
        {[...byFile(q.comments)].map(([path, list]) => (
          <View style={{ flexDirection: "column", gap: 6 }}>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
              <Icon name="file" size={13} />
              <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 12 }}>
                <Text style={{ color: palette.d }}>{dir(path)}</Text>
                <Text style={{ color: palette.d2 }}>{name(path)}</Text>
              </Text>
            </View>
            {list.map((c) => (
              <View style={{ flexDirection: "row", alignItems: "flex-start", gap: 10 }}>
                <Text style={{ width: 52, flexShrink: 0, paddingTop: 5, textAlign: "right", fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{lineLabel(c)}</Text>
                <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", gap: 4 }}>
                  {c.quote ? (
                    <View style={{ paddingVertical: 4, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
                      <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{`“${c.quote}”`}</Text>
                    </View>
                  ) : null}
                  <View style={{ flexDirection: "row", gap: 6 }}>
                    <Text style={{ color: palette.ac }}>→</Text>
                    <Text style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, color: palette.d2 }}>{c.text}</Text>
                  </View>
                  {movedNote(c, fs)}
                </View>
                <Close dim onPress={() => remove(c)} />
              </View>
            ))}
          </View>
        ))}
        <Field
          value={q.note}
          onChange={({ value }: { value: string }) => saveQueue(putAgent(readQueue(), { id: q.agent, name: q.name, cwd: q.cwd, machine: q.machine }, q.comments, value))}
          placeholder="overall note (optional)"
          accessibilityLabel={`Overall note to ${q.name}`}
        />
      </View>
    );
  }
}
