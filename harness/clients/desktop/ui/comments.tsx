// Comments (decisions 0217, 0218 and 0226, proposed; boards #comments-*): the list of every session, the list of one, a thread, and the
// box to write in. One flyout over the views and the terminals, as the switcher is: opened from the shell's buttons, or
// by a view's `threads.write` and `threads.open`. Only here is a comment typed, changed, sent or resolved: a view draws
// words and circles, never a field. The rules are `threads.ts`'s, the threads and Send `thread-store.ts`'s.
import * as nsh from "nsh";
import { cleanup, computed, effect, List, signal, Text, untracked, View } from "nsh";
import { Badge, Button, Field, Icon, IconButton, Markdown, Notice, Scroll, Seg, ThreadMark, clockText, ds, focusRing, fs, keyText, keymap, palette, radius, threadPlace, tip, whoTone } from "@getorrery/app/ui";
import { call, explain, on, post } from "app/orrery.js";
import { desktopCommands, extCommands, hiddenViews, LOCAL, popup, refocus, say, screen, viewFocus, views, viewsHidden } from "app/state.js";
import { findPlace } from "app/sdk/places.js";
import { threadsAsked } from "app/wiring.js";
import { isChanges } from "./arrange.js";
import { escCloses, flyoutAt, launchers, loadLaunchers, markOf, question } from "./bits.js";
import { inFolder } from "./goto.js";
import { confirm, start } from "./lifecycle.js";
import { plainLine } from "./lines.js";
import { ago } from "./needs.js";
import { changesFor, fileChanges, openChanges } from "./pane.js";
import { openFile } from "./screens/goto.js";
import { joining } from "./session-actions.js";
import { whoOf } from "./session-acts.js";
import { folderOf, sessionOfId, sessions } from "./sessions.js";
import { H, PANE_HEAD, TOP, W, dirOf, footerBlocks, paneIdOf, paneRect, popupFrame, repoOf, sessionTab, viewBlocks } from "./shell.js";
import { sidebarBlocks } from "./sidebar.js";
import { callerOffer } from "./statusbar.js";
import { Mark } from "./switcher.js";
import { showSession } from "./tabs.js";
import { entries, entryFor, isSilent, left, notSent, problems, runningTab, sendComments, threadIn } from "./thread-store.js";
import { Drafts, STOPPED, answeredLine, badge, counts, headOf, nextOpen, nowOf, plural, rowsOf, toSendIn, toneOf, turnIn, unsent, type By, type Comment, type Entry, type Filter, type Now, type Place, type Row, type Thread } from "./threads.js";

/** A point of the window. */
type At = { x: number; y: number };
/** What the flyout shows: a thread, else the box, else the list. */
interface Show {
  /** The list, shown or behind the thread: every session's, or one's (its id). */
  list?: "all" | string;
  thread?: { session: string; id: string };
  box?: { session: string; place: Place; via: string; done: (r: { thread: string } | null) => void };
  /** Where the press was; none: at the list's place. */
  at?: At;
  /** The view that had the keys: they go back to it. */
  key?: string;
}
const shown = signal<Show | null>(null);
const filter = signal<Filter>("open");
/** The person's own unsent comment being changed in the thread's field. */
const editing = signal<string | null>(null);
/** The sessions the thread's card offers to send it to, while its list is open. */
const picking = signal<{ session: string; name: string }[] | null>(null);
/** The thread shown last, for Next open comment. */
let last: string | undefined;
const drafts = new Drafts();

/**
 * Shows it, in place of what was shown. On Windows a field of the shell does not take the keys from a view's window by
 * itself: the host is told no view has them. Told each time: it knows of presses in views the shell never hears.
 */
function show(next: Show) {
  const was = untracked(shown);
  if (was?.box && was.box !== next.box) was.box.done(null);
  editing.set(null);
  if (next.thread) last = next.thread.id;
  shown.set({ ...next, key: next.key ?? was?.key ?? untracked(viewFocus) ?? undefined });
  post("viewFocus", { key: null });
}
/** Closes it. The keys go back to where they were, unless something else took them (`elsewhere`: a press in a view, a screen). */
function shut(elsewhere = false) {
  const was = untracked(shown);
  if (!was) return;
  shown.set(null);
  editing.set(null);
  was.box?.done(null);
  if (elsewhere) return;
  if (was.key) post("viewFocus", { key: was.key });
  else refocus.update((n) => n + 1);
}
/** Esc and the back arrow: the sessions to send to, the change being typed, then the thread's list, then all of it. */
function back() {
  const s = untracked(shown);
  if (untracked(picking)) picking.set(null);
  else if (untracked(editing)) editing.set(null);
  else if (s?.thread && s.list) show({ list: s.list, key: s.key });
  else shut();
}

/** The list of every session's comments, or of one's. */
export function openComments(session?: string) {
  filter.set("open");
  show({ list: session ?? "all" });
}
/** Commands' Next open comment: the one after the last shown, by file and line, session after session. */
export function openNextComment() {
  const next = nextOpen(untracked(entries).filter((e) => e.listed), last);
  if (!next) return say("No comment is open");
  toThread("all", next.session, next.thread);
}

/** The place to open once the session is in front and its repository known: a place's file is named from its top. */
const seek = signal<{ name: string; place: Place } | null>(null);
/** A thread pressed in a list: its session to the front, its file at the place, the thread over them. */
function toThread(list: string, session: string, id: string) {
  const s = sessionOfId(session);
  const t = untracked(() => threadIn(session, id));
  show({ list, thread: { session, id } });
  if (!s || !t) return;
  showSession(s.name);
  if ("picture" in t.place) openPicture(s.name, session, id);
  else if ("file" in t.place) seek.set({ name: s.name, place: t.place });
  else if (showerOf(t.place)) openThing(s.name, t.place);
}
/** What opens a picture with its comments (Files' `open-picture`); none in an older Files, or while it is closed. */
const pictureOpener = () => untracked(() => extCommands().find((c) => c.name === "open-picture" && !viewsHidden() && !hiddenViews().includes(c.key)));
function runOpenPicture(name: string, path: string, comment: boolean) {
  const by = pictureOpener();
  if (!by) return;
  popup.set(null);
  post("viewCommand", { key: by.key, name: by.name, args: [path, dirOf(sessionTab(name)), ...(comment ? ["comment"] : [])] });
}
/** The picture a thread is on, as it was commented on. One that is gone opens nothing: the thread's card says its words. */
function openPicture(name: string, session: string, thread: string) {
  if (!pictureOpener()) return;
  call<{ path: string }>("threads", { op: "picture-path", session, thread }).then(
    (r) => runOpenPicture(name, r.path, false),
    () => undefined,
  );
}
/** A pasted picture is kept first: the paste's own file is removed after 7 days. */
desktopCommands.pasted = (tab, path) => {
  const session = untracked(sessions).find((s) => s.name === tab.name)?.id;
  if (!session || !pictureOpener()) return;
  callerOffer("Picture pasted", "Comment on it", () =>
    void call<{ path: string }>("threads", { op: "keep", session, path }).then(
      (r) => {
        showSession(tab.name);
        runOpenPicture(tab.name, r.path, true);
      },
      (e) => say(`✗ The picture did not open for comments: ${explain(e)}`),
    ),
  );
};
/** An extension that can show the thing a comment is about declares `<its id>.show-comment` itself (decision 0225). */
const showerOf = (p: Place) => ("view" in p ? extCommands().find((c) => c.ext === p.view && c.name === `${p.view}.show-comment`) : undefined);
/** The session to the front, then its thing: the extension is told the place and no word of the comment. */
function openThing(name: string, place: Place) {
  const by = untracked(() => showerOf(place));
  if (!by || !("view" in place)) return;
  showSession(name);
  if (untracked(viewsHidden) || untracked(hiddenViews).includes(by.key))
    return say(`✗ ${by.ext} is closed, and it is what shows this: show the views again (ctrl+space g), then open the comment.`);
  popup.set(null);
  const { at, label, quote } = place;
  post("viewCommand", { key: by.key, name: by.name, args: [name, JSON.stringify({ at, label, quote })] });
}
function openPlace(name: string, place: Place, top: string) {
  if (!isFile(place)) return;
  const t = sessionTab(name);
  const path = inFolder(top, String(place.file));
  // A deleted line stands in Changes only. The dialog open already: it shows the file, or it would hide it.
  if (place.side === "old" || popupFrame()?.view.ext === "changes") {
    const v = changesFor(t) ?? fileChanges(views());
    if (!v) return say("✗ No extension here shows changes: install Changes (Add-ons), then open the comment again.");
    openChanges(v.key, t, path);
    // It took the keys as it opened: they are the thread's.
    return post("viewFocus", { key: null });
  }
  popup.set(null);
  openFile(path, dirOf(t), place.lines?.[0]);
}

// ── Who wrote ───────────────────────────────────────────────────────────────────────────────────────────────

/** A comment's writer as it is drawn: a session by the name it has now, never by one it chose for its words. */
function writer(by: By, moved?: boolean): { kind: By["kind"]; label: string; face: string; tone: 0 | 1 | 2 | 3 | 4 } {
  if (by.kind === "person") return { kind: "person", label: "You", face: "YO", tone: 0 };
  if (by.kind === "extension") {
    const title = plainLine(by.title) || by.ext;
    return { kind: "extension", label: moved ? `Moved from ${title}` : title, face: (title.match(/[\p{L}\p{N}]/gu) ?? []).slice(0, 2).join("").toUpperCase(), tone: toneOf(by.ext) };
  }
  loadLaunchers();
  const name = plainLine(sessionOfId(by.session)?.name ?? by.name);
  return { kind: "agent", label: name, face: launchers().find((l) => l.id === by.agent)?.glyph ?? name.slice(0, 1).toUpperCase(), tone: toneOf(by.session) };
}
const markFor = (t: Thread) => ({ thread: t.id, place: t.place as any, state: t.state, comments: t.comments.length, toSend: toSendIn(t), by: writer(t.comments[0]?.by ?? { kind: "person" }, t.comments[0]?.moved) });
/** Its first words, on one line. */
const gist = (t: Thread) => plainLine(t.comments[0]?.text ?? "");

function Face(p: { of: () => ReturnType<typeof writer>; size: number }) {
  const c = () => whoTone(p.of().tone) ?? palette.d;
  return (
    <View style={{ width: p.size, height: p.size, flexShrink: 0, alignItems: "center", justifyContent: "center", borderRadius: radius.pill, borderWidth: 1, borderColor: c(), backgroundColor: palette.bar }}>
      <Text style={{ fontSize: Math.round(p.size * 0.44), fontWeight: "600", color: palette.ink }}>{p.of().face}</Text>
    </View>
  );
}

// ── The buttons ─────────────────────────────────────────────────────────────────────────────────────────────

/**
 * The button of the top bar (no `session`), of a session's header and of the Changes dialog's title: the number to
 * send, else the threads where it is your turn, else the number open. There only while a comment is open; the top bar's also while a file of comments does not
 * read, or some have no session any more.
 */
export function CommentsButton(p: { session?: () => string | undefined; bar?: boolean }) {
  const mine = () => (p.session ? [entryFor(p.session())].filter((e): e is Entry => !!e) : entries());
  const n = () => badge(mine());
  const wrong = () => !p.session && problems().length + left().length > 0;
  const here = () => shown()?.list === (p.session ? p.session() : "all");
  const says = () => (!n().n ? "Comments: something needs you" : n().what === "turn" ? `Comments: your turn on ${n().n}` : `Comments: ${n().n} ${n().what === "send" ? "to send" : "open"}`);
  return (
    <Each of={mine().some((e) => e.open) || wrong() ? [1] : []}>
      {() => (
        <View
          tooltip={tip(p.session ? `${says()} in this session` : `${says()} in every session`)}
          accessibilityLabel={p.session ? "Comments of this session" : "Comments"}
          onPress={() => openComments(p.session?.())}
          hoverStyle={p.bar ? { borderColor: ds.hair2 } : { backgroundColor: palette.chip }}
          focusVisibleStyle={focusRing()}
          style={{ height: p.bar ? 26 : 24, flexDirection: "row", alignItems: "center", gap: p.bar ? 6 : 5, paddingHorizontal: p.bar ? 8 : 6, borderRadius: 5, borderWidth: 1, borderColor: p.bar || here() ? ds.hair : "transparent", backgroundColor: here() ? palette.chip : p.bar ? palette.bar : "transparent", cursor: "pointer", flexShrink: 0 }}
        >
          <Icon name="chat" size={p.bar ? 14 : 13} tone={n().what !== "open" || here() ? "ac" : "d"} />
          {p.bar ? null : <Text style={{ numberOfLines: 1, fontSize: fs.badge, color: here() ? palette.ink : palette.d }}>Comments</Text>}
          <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{n().n ? String(n().n) : "!"}</Text>
        </View>
      )}
    </Each>
  );
}

// ── The flyout ──────────────────────────────────────────────────────────────────────────────────────────────

/** Where a view stands in the window. */
function blockOf(key: string): At | undefined {
  const f = popupFrame();
  if (f?.view.key === key) return { x: f.x + 1, y: f.y + 40 };
  return [...viewBlocks(), ...sidebarBlocks(), ...footerBlocks()].find((b) => b.key === key);
}
/** A view's own `threads.write` or `threads.open`, checked by the host; `at` is in the view's points (0, 0: none, the list's place then). */
async function asked(a: { key: string; ext: string; what: string; args: any }): Promise<unknown> {
  const { session, thread, place, at } = a.args ?? {};
  const b = untracked(() => blockOf(a.key));
  const from = b && (at?.x || at?.y) ? { x: b.x + (Number(at.x) || 0), y: b.y + (Number(at.y) || 0) + 8 } : undefined;
  if (typeof session !== "string" || !sessionOfId(session)) throw { refused: { why: "the comment's session is not in the app's list", fix: "show a session, then try again" } };
  if (a.what === "write") return new Promise((done) => show({ box: { session, place: place ?? {}, via: a.ext, done }, at: from, key: a.key }));
  if (typeof thread !== "string") return openComments(session), {};
  if (!untracked(() => threadIn(session, thread))) throw { refused: { why: "that comment is gone", fix: "read the comments again: threads.of()" } };
  return show({ thread: { session, id: thread }, at: from, key: a.key }), {};
}

/**
 * `threads.answered`: `threads` of `session` hold the new words, `begun` of them are the agent's own. `by`: the session
 * that wrote, `name` is its; none from an older host, where it was always `session`.
 */
type Answered = { session: string; by?: string; name: string; threads: string[]; begun: number };
const MARGIN = 8;
/** Mounted once, last: over the terminals, a view's dialog and the panes. */
export function ThreadsHost() {
  threadsAsked.show = asked;
  cleanup(() => (threadsAsked.show = undefined));
  // An agent wrote, in a call this window took: one line, which that agent's next calls join. Not for what is on screen.
  const line = joining<Answered>();
  cleanup(
    on("threads.answered", (a: Answered) => {
      const s = untracked(shown);
      // An answered thread is under Open only.
      if (s?.list === a.session && !s.thread && untracked(filter) === "open") return;
      const threads = a.threads.filter((id) => id !== s?.thread?.id);
      if (!threads.length) return;
      const by = a.by ?? a.session;
      const ids = (all: Answered[]) => [...new Set(all.flatMap((x) => x.threads))];
      const text = (all: Answered[]) => {
        const begun = all.reduce((n, x) => n + x.begun, 0);
        return answeredLine(whoOf({ kind: "agent" }, sessionOfId(by)?.name ?? a.name), ids(all).length - begun, begun);
      };
      const all = line.add(by, { ...a, threads }, text);
      const of = ids(all);
      const one = all.every((x) => x.session === a.session);
      callerOffer(text(all), "Show", () => (of.length === 1 ? toThread(a.session, a.session, of[0]) : openComments(one ? a.session : undefined)), undefined, undefined, undefined, `answered:${by}`);
    }),
  );
  // A press in a view. Another app in front (`away`) leaves it: people copy from there into their comment.
  cleanup(on("menu.close", (d) => void (d?.away || shut(true))));
  // A pane or a view opened under it (a thread's own file) is given the keys as it opens: what is typed for the comment
  // would go into the file. They stay here, and are that view's once this closes. After the turn: the giver posts last.
  // Null is a terminal's turn (a thread's session shown): the view that had them before may be hidden by now.
  effect(() => {
    const key = viewFocus();
    if (!untracked(shown)) return;
    setTimeout(() => {
      const now = untracked(shown);
      if (!now) return;
      shown.set({ ...now, key: key ?? undefined });
      if (key) post("viewFocus", { key: null });
    }, 0);
  });
  effect(() => {
    // Send and a question come over it and give it back; any other screen takes its place.
    if (screen() && screen() !== "send") untracked(() => shut(true));
  });
  effect(() => {
    const s = seek();
    if (!s) return;
    const repo = repoOf(sessionTab(s.name));
    if (repo === undefined) return;
    untracked(() => {
      seek.set(null);
      openPlace(s.name, s.place, repo?.top ?? dirOf(sessionTab(s.name)));
    });
  });
  const open = computed(() => (question() || screen() ? null : shown()));
  const id = (s: Show) => (s.thread ? `thread:${s.thread.id}` : s.box ? "box" : `list:${s.list}`);
  return (
    <Each of={open() ? [open()!] : []} key={id}>
      {(s: () => Show) => <Flyout s={s} />}
    </Each>
  );
}

function Flyout(p: { s: () => Show }) {
  const first = untracked(p.s);
  const tall = signal(0);
  /** A thread's card is drawn once the lines as they are now are known: they stand above what is read. */
  const ready = signal(!first.thread);
  const w = () => Math.min(W() - 2 * MARGIN, first.list === "all" ? 480 : first.list ? 380 : 400);
  const at = (): At => {
    const s = p.s();
    if (s.at) return s.at;
    if (s.list === "all") return { x: W() - w() - 12, y: TOP + 4 };
    // One session's: at its pane's right edge, or under the title of the dialog that covers it.
    const f = popupFrame();
    if (f) return { x: f.x + f.w - w() - MARGIN, y: f.y + 44 };
    const name = sessionOfId(s.list ?? s.thread?.session ?? "")?.name;
    const r = paneRect(name ? paneIdOf(sessionTab(name)) : null);
    return { x: r.x + r.w - w() - 4, y: r.y + PANE_HEAD + 4 };
  };
  const x = () => Math.round(Math.max(MARGIN, Math.min(at().x, W() - w() - MARGIN)));
  const y = () => Math.round(Math.max(MARGIN, Math.min(at().y, H() - tall() - MARGIN)));
  const most = () => Math.min(640, H() - 2 * MARGIN);
  effect(() => void (tall() && flyoutAt("comments", { x: x(), y: y(), w: w(), h: tall(), r: radius.lg })));
  cleanup(() => flyoutAt("comments", null));
  cleanup(keymap.bind({ escape: back }, { when: "always" }));
  cleanup(escCloses(back));
  return (
    <View style={{ position: "fixed", left: 0, top: 0, width: W(), height: H() }} onPress={() => shut()}>
      <View
        onPress={() => undefined}
        focusable={false}
        accessibilityLabel={first.thread ? "Comment thread" : first.box ? "Write a comment" : "Comments list"}
        onLayout={(e: any) => tall.set(Math.round(e?.bounds?.size?.height ?? 0))}
        style={{ position: "absolute", left: x(), top: y(), width: w(), maxHeight: most(), opacity: ready() ? 1 : 0, flexDirection: "column", overflow: "hidden", borderWidth: 1, borderColor: ds.hair2, borderRadius: radius.lg, backgroundColor: ds.elev, boxShadow: ds.shadow, fontFamily: ds.ui }}
      >
        {first.thread ? <Card at={first.thread} list={first.list} onReady={() => ready.set(true)} /> : first.box ? <Box box={first.box} /> : <Lists only={first.list === "all" ? undefined : first.list} w={w()} most={most()} />}
      </View>
    </View>
  );
}

const Head = (p: { children?: any }) => (
  <View style={{ height: 40, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 12, paddingRight: 8, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
    {p.children}
    <IconButton icon="close" size="sm" title="Close" label="Close comments" onPress={() => shut()} />
  </View>
);
const Title = (p: { text: string }) => <Text tooltip={tip(p.text)} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>{p.text}</Text>;
const Sub = (p: { text: string; tip?: string }) => <Text tooltip={tip(p.tip)} style={{ numberOfLines: 1, flexShrink: 100, minWidth: 0, fontSize: 12, color: palette.d }}>{p.text}</Text>;
const Grow = () => <View style={{ flexGrow: 1, flexShrink: 1, minWidth: 0 }} />;
/** The rows a box of lines shows at most; the rest scrolls, so the comments keep their room. */
const QUOTE_ROWS = 4;
const tallOf = (rows: number) => rows * 18 + 18;
/** Four rows of lines at most, or `rows` of them whatever it holds. In a low window it gives way once the comments have (`COMMENTS_MIN`). */
const Quote = (p: { text: string; rows?: number; label?: string }) => (
  <Scroll accessibilityLabel={p.label} style={{ ...(p.rows ? { height: tallOf(p.rows) } : { maxHeight: tallOf(QUOTE_ROWS) }), minHeight: 0, flexShrink: 1, marginHorizontal: 12, marginBottom: 10, borderWidth: 1, borderColor: ds.hair, borderRadius: radius.sm, backgroundColor: ds.well }}>
    <Text style={{ paddingVertical: 8, paddingHorizontal: 10, fontFamily: ds.mono, fontSize: 12, lineHeight: 18, color: palette.d2 }}>{p.text}</Text>
  </Scroll>
);
/** Takes the keys where there is no field: the arrows and Enter walk the list, and none of it reaches the terminal. */
const Catcher = (p: { hold: (r: any) => void }) => <View focusable autoFocus ref={(r: any) => (p.hold(r), [0, 50, 200].forEach((ms) => setTimeout(() => r?.focus?.(), ms)))} style={{ position: "absolute", left: 0, top: 0, width: 1, height: 1, opacity: 0 }} />;

function copy(text: string, done: string) {
  try {
    (nsh as any).Clipboard.writeText(text);
    say(`✓ ${done}`);
  } catch (e) {
    say(`✗ Not copied: ${explain(e)}. Try again`);
  }
}

// ── The lists ───────────────────────────────────────────────────────────────────────────────────────────────

const TALL: Record<Row["k"], number> = { problem: 58, left: 66, apart: 28, session: 36, stopped: 40, thread: 74 };
const NONE: Record<Filter, string> = { open: "No comment is open.", send: "Nothing waits to be sent.", resolved: "No comment is resolved." };
const FILTERS: [Filter, string][] = [["open", "Open"], ["send", "To send"], ["resolved", "Resolved"]];
const stoppedNow = (e: Entry) => !runningTab(e.name);

function Lists(p: { only?: string; w: number; most: number }) {
  const mine = () => (p.only ? [entryFor(p.only)].filter((e): e is Entry => !!e) : entries());
  const rows = computed(() => rowsOf(mine(), filter(), { only: p.only, stopped: stoppedNow, problems: problems(), left: left() }));
  const walk = () => rows().filter((r): r is Row & { k: "thread" } => r.k === "thread");
  const pick = signal<string | null>(null);
  const on = () => pick() ?? walk()[0]?.id;
  const n = () => counts(mine());
  const e = () => mine()[0];
  const why = () => (notSent() && (!p.only || notSent()!.session === p.only) ? notSent()!.text : "");
  cleanup(() => notSent.set(null));
  let list: any;
  let keys: any;
  const move = (by: number) => {
    const all = walk();
    const i = Math.max(0, Math.min(all.length - 1, all.findIndex((r) => r.id === on()) + by));
    if (!all[i]) return;
    pick.set(all[i].id);
    // nsh gives Enter to a button that has the focus before any binding: the arrows take it back for the row.
    keys?.focus?.();
    list?.scrollToIndex?.({ index: rows().findIndex((r) => r.id === all[i].id), animated: false });
  };
  const go = (r: Row | undefined) => r?.k === "thread" && toThread(p.only ?? "all", r.e.session, r.t.id);
  cleanup(keymap.bind({ up: () => move(-1), down: () => move(1), enter: () => go(walk().find((r) => r.id === on())) }, { when: "always" }));
  const clear = () => {
    const at = e();
    if (!at) return;
    confirm({
      title: `Delete the ${plural(n().resolved, "resolved thread")} of ${at.name}?`,
      text: "Their comments go for good: this has no Undo.",
      yes: "Delete",
      act: () => void call("threads", { op: "clear", session: at.session }).catch((err) => say(`✗ Not deleted: ${explain(err)}`)),
    });
  };
  // Cells are recycled across the kinds of row: the choice (`rowOf`) is made in the JSX, so it follows the cell.
  // Every row has its height, so the list is as tall as its rows and no taller than the window leaves.
  const height = () => Math.min(p.most - (why() ? 170 : 83), rows().reduce((h, r) => h + TALL[r.k], 0));
  return (
    <>
      {/* First, so Tab goes on to the list's own buttons. */}
      <Catcher hold={(r) => (keys = r)} />
      <Head>
        <Icon name="chat" size={14} tone="ac" />
        <Title text="Comments" />
        {p.only ? <Sub text={e()?.name ?? ""} /> : null}
        <Grow />
        {p.only && filter() === "resolved" && n().resolved ? <Button text="Clear resolved" icon="trash" kind="ghost" size="sm" onPress={clear} /> : null}
        {p.only && filter() !== "resolved" && e()?.toSend && !stoppedNow(e()!) ? <Button text={`Send ${e()!.toSend}`} icon="send" kind="primary" size="sm" onPress={() => void sendComments(e()!.session)} /> : null}
      </Head>
      <View style={{ height: 41, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <Seg
          text
          label="Which comments"
          value={filter()}
          options={FILTERS.map(([value, word]) => ({ value, label: `${word} ${n()[value]}` }))}
          onChange={(v) => {
            filter.set(v as Filter);
            pick.set(null);
          }}
        />
      </View>
      {why() ? <View style={{ padding: 8, flexShrink: 0 }}><Notice kind="er" text={why()} /></View> : null}
      {rows().length ? (
        <List ref={(r: any) => (list = r)} each={rows()} keyExtractor={(r: Row) => r.id} estimatedItemSize={74} style={{ height: height(), flexShrink: 0 }}>
          {(r: () => Row) => <View style={{ height: TALL[r().k], flexShrink: 0 }}>{rowOf(r(), () => on() === r().id, () => go(r()), p.w)}</View>}
        </List>
      ) : (
        <Text style={{ padding: 28, textAlign: "center", fontSize: 13, color: palette.d }}>{mine().length ? NONE[filter()] : "No comment yet"}</Text>
      )}
    </>
  );
}

const LINE = { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair } as const;
function rowOf(r: Row, on: () => boolean, go: () => void, w: number) {
  if (r.k === "thread") return <ThreadRow e={r.e} t={r.t} on={on} onPress={go} />;
  if (r.k === "session") return <SessionRow e={r.e} w={w} />;
  if (r.k === "apart") return <View style={{ ...LINE, height: TALL.apart }}><Sub text="Not in the list" /></View>;
  if (r.k === "stopped")
    return (
      <View style={{ ...LINE, height: TALL.stopped }}>
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d }}>{`${r.e.name} is stopped: start it, then send.`}</Text>
        <Button text="Start" icon="play" kind="primary" size="sm" onPress={() => void start(r.e.name)} />
      </View>
    );
  if (r.k === "problem") {
    const text = `${r.problem.why}. ${r.problem.fix}`.replace(/([^.])$/, "$1.");
    return (
      <View style={{ ...LINE, height: TALL.problem }}>
        <Icon name="alert" size={14} tone="er" />
        <Text selectable tooltip={tip(text)} style={{ numberOfLines: 2, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 12, lineHeight: 18, color: palette.ink }}>{text}</Text>
      </View>
    );
  }
  const l = r.left;
  const forget = () =>
    confirm({
      title: `Forget ${l.comments.length === 1 ? "this comment" : `these ${l.comments.length} comments`}?`,
      text: "They are deleted for good: this has no Undo. Copy them first to keep the words.",
      yes: "Forget",
      act: () => void call("threads", { op: "forget", left: l.name }).catch((err) => say(`✗ Not forgotten: ${explain(err)}`)),
    });
  return (
    <View style={{ ...LINE, height: TALL.left, flexDirection: "column", alignItems: "stretch", justifyContent: "center", gap: 6 }}>
      <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.ink }}>{`${plural(l.comments.length, "comment")} of ${plainLine(l.name)} ${l.comments.length === 1 ? "has" : "have"} no session any more.`}</Text>
      <View style={{ flexDirection: "row", gap: 6 }}>
        <Button text="Copy" icon="copy" size="sm" onPress={() => copy(l.comments.join("\n\n"), `Copied ${plural(l.comments.length, "comment")}`)} />
        <Button text="Forget" icon="trash" kind="ghost" size="sm" onPress={forget} />
      </View>
    </View>
  );
}

function SessionRow(p: { e: Entry; w: number }) {
  const s = () => sessions().find((x) => x.id === p.e.session) ?? { name: p.e.name };
  return (
    <View style={{ ...LINE, height: TALL.session, backgroundColor: palette.bar }}>
      {p.e.listed ? <Mark s={s} /> : <Icon name="terminal" size={14} tone="d" />}
      <Title text={plainLine(p.e.name)} />
      {/* The first to go in a narrow window. */}
      {p.w < 420 ? null : <Sub text={`${p.e.listed ? `${folderOf(p.e.name)} · ` : ""}${ago(p.e.newest, Date.now())}`} />}
      <Grow />
      {p.e.toSend ? <Badge text={`${p.e.toSend} to send`} tint="at" /> : null}
      {headOf(p.e) && (p.w >= 420 || !p.e.toSend) ? <Text style={{ flexShrink: 0, fontSize: 12, color: palette.d }}>{headOf(p.e)}</Text> : null}
      {p.w < 420 ? null : <Text style={{ flexShrink: 0, fontSize: 12, color: palette.d }}>{`${p.e.open} open`}</Text>}
      {p.e.listed && p.e.toSend && !stoppedNow(p.e) ? <Button text="Send" icon="send" kind="primary" size="sm" onPress={() => void sendComments(p.e.session)} /> : null}
    </View>
  );
}

/** When it was sent, and to whom when that is not the thread's own `session`. */
const sentSays = (s: Comment["sent"][number], session: string) =>
  `sent ${clockText(s.at, Date.now())}${s.to === session ? "" : ` to ${plainLine(sessionOfId(s.to)?.name ?? "another session")}`}`;
/** What a row of `session`'s threads says at its end. */
function standing(t: Thread, session: string): string {
  if (t.state === "resolved") return t.resolvedAt ? `resolved ${clockText(t.resolvedAt, Date.now())}` : "resolved";
  const sent = t.comments.flatMap((c) => c.sent);
  return sent.length ? sentSays(sent.reduce((a, b) => (b.at > a.at ? b : a)), session) : "";
}
const isFile = (p: Place): p is Extract<Place, { file: string }> => "file" in p && !("picture" in p);
const iconOf = (p: Place) => (isFile(p) || "picture" in p ? "file" : "tag");
function ThreadRow(p: { e: Entry; t: Thread; on: () => boolean; onPress: () => void }) {
  const turn = () => turnIn(p.e, p.t);
  const where = () => threadPlace(p.t.place as any);
  /** Each writer once. */
  const faces = () => [...new Map(p.t.comments.map((c) => [JSON.stringify(c.by), writer(c.by, c.moved)])).values()].slice(0, 4);
  return (
    <View
      accessibilityLabel={[`Thread ${gist(p.t)}`, turn()].filter(Boolean).join(", ")}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: palette.sel }}
      focusVisibleStyle={focusRing()}
      style={{ height: TALL.thread, flexDirection: "row", gap: 10, paddingVertical: 9, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: p.on() ? palette.sel : undefined, cursor: "pointer" }}
    >
      <ThreadMark of={markFor(p.t)} size={20} />
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
        <Text style={{ numberOfLines: 1, fontSize: 13, lineHeight: 19, color: palette.ink }}>{gist(p.t)}</Text>
        <View style={{ height: 18, flexDirection: "row", alignItems: "center", gap: 6 }}>
          <Icon name={iconOf(p.t.place)} size={12} tone="d" />
          <Sub text={W() < 420 && isFile(p.t.place) ? p.t.place.file : where()} tip={where()} />
        </View>
        <View style={{ height: 18, flexDirection: "row", alignItems: "center", gap: 6 }}>
          {faces().map((f) => <Face of={() => f} size={16} />)}
          {toSendIn(p.t) ? <Badge text="to send" tint="at" /> : null}
          {turn() ? <Badge text={turn()} tint="ac" /> : null}
          {toSendIn(p.t) || (turn() && turn() !== STOPPED) ? null : <Sub text={standing(p.t, p.e.session)} tip={standing(p.t, p.e.session)} />}
        </View>
      </View>
    </View>
  );
}

// ── A thread, and the box ───────────────────────────────────────────────────────────────────────────────────

/**
 * The field and its button. What is typed stays for the next time at that place; a refusal keeps it too. `hold` is given
 * what writes it: false when words are left that were not written. `onSendTo`: the button Send to…, beside it.
 */
function Write(p: { draft: string; hint: string; yes: () => string; save: (text: string) => Promise<unknown>; label: string; typing?: (on: boolean) => void; hold?: (write: () => Promise<boolean>) => void; onSendTo?: () => void }) {
  const text = signal(drafts.get(p.draft));
  effect(() => p.typing?.(!!text()));
  const failed = signal("");
  let busy = false;
  const write = (): Promise<boolean> => {
    const typed = untracked(text);
    const words = typed.trim();
    if (!words || busy) return Promise.resolve(!busy);
    busy = true;
    failed.set("");
    return p.save(words).then(
      () => {
        busy = false;
        // What was typed meanwhile was not written: it stays.
        if (drafts.get(p.draft) === typed) drafts.set(p.draft, "");
        if (untracked(text) === typed) text.set("");
        return true;
      },
      (e) => {
        busy = false;
        failed.set(explain(e));
        return false;
      },
    );
  };
  p.hold?.(write);
  cleanup(keymap.bind({ "ctrl+enter": () => void write() }, { when: "always" }));
  return (
    <View style={{ flexDirection: "column", gap: 8, flexShrink: 0, paddingVertical: 10, paddingHorizontal: 12, borderTopWidth: 1, borderColor: ds.hair }}>
      {/* Bounded, or in a low window it would push the button out of the card. */}
      {failed() ? <Scroll style={{ maxHeight: 60, flexShrink: 0 }}><Notice kind="er" text={`Not written: ${failed()}`} /></Scroll> : null}
      <Field
        multiline
        autoFocus
        value={text()}
        placeholder={p.hint}
        accessibilityLabel={p.label}
        ref={(r: any) => [0, 50, 200].forEach((ms) => setTimeout(() => r?.focus?.(), ms))}
        onChange={({ value }: any) => {
          text.set(value);
          drafts.set(p.draft, value);
        }}
        style={{ height: 72, paddingVertical: 7 }}
      />
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
        <Grow />
        {editing() ? <Button text="Cancel" kind="ghost" size="sm" onPress={() => (drafts.set(p.draft, ""), editing.set(null))} /> : null}
        {p.onSendTo ? <Button text="Send to…" icon="send" size="sm" onPress={p.onSendTo} /> : null}
        <View tooltip={tip(keyText("ctrl+enter"))}>
          <Button text={p.yes()} kind="primary" size="sm" disabled={!text().trim()} onPress={() => void write()} />
        </View>
      </View>
    </View>
  );
}

function Box(p: { box: NonNullable<Show["box"]> }) {
  const { session, place, via, done } = p.box;
  const name = () => sessionOfId(session)?.name ?? "";
  const title = isFile(place) || "picture" in place ? threadPlace({ ...place, ...(place.file ? { file: String(place.file).split("/").pop() } : {}) } as any) : "at" in place ? plainLine(String(place.label)) : "the whole work";
  const write = async (text: string) => {
    const r = await call<{ thread: string }>("threads", { op: "write", session, place, text, via });
    done({ thread: r.thread });
    shut();
  };
  return (
    <>
      <Head>
        <Icon name="chat" size={14} tone="ac" />
        <Title text={`Comment on ${title}`} />
        <Grow />
      </Head>
      <View style={{ height: 10, flexShrink: 0 }} />
      {"quote" in place && place.quote ? <Quote text={String(place.quote)} /> : null}
      <View style={{ paddingHorizontal: 12, paddingBottom: 10, flexDirection: "row" }}><Sub text={`to ${name()}`} /></View>
      <Write draft={Drafts.at(session, { place })} hint="Write a comment…" label="Your comment" yes={() => "Comment"} save={write} />
    </>
  );
}

/** What the comments keep of the card, whatever the lines over them take: one of them. */
const COMMENTS_MIN = 64;
/** What the comments of a sent thread have from the start: an answer that comes in stands there. */
const ROOM = 200;
/** Under this height Now's lines start folded: there is no room for them and the comments. */
const LOW = 560;
/** The card waits this long for Now at most; what comes later comes folded, in the row kept for it. */
const NOW_WAIT = 250;
function Card(p: { at: { session: string; id: string }; list?: string; onReady: () => void }) {
  const now = () => threadIn(p.at.session, p.at.id);
  let was = untracked(now);
  if (!was) return p.onReady(), setTimeout(back, 0), null;
  // The last one known: a thread deleted meanwhile stays drawn for the moment its card takes to close.
  const t = computed(() => (was = now() ?? was!));
  const e = () => entryFor(p.at.session);
  // Computed: read as they are, every comment that comes in would build the field again and end what is being typed.
  const listed = computed(() => !!e()?.listed);
  const resolved = computed(() => t().state === "resolved");
  const stopped = computed(() => turnIn({ listed: listed(), rests: e()?.rests }, t()) === STOPPED);
  const failed = signal("");
  const why = () => failed() || (notSent()?.session === p.at.session ? notSent()!.text : "");
  let gone = false;
  cleanup(() => {
    gone = true;
    picking.set(null);
    notSent.set(null);
  });
  const pick = () => {
    if (untracked(picking)) return picking.set(null);
    failed.set("");
    call<{ session: string; name: string }[]>("threads", { op: "targets", session: p.at.session, thread: p.at.id }).then(
      (all) => void (gone || picking.set(all)),
      (err) => failed.set(explain(err)),
    );
  };
  let write = () => Promise.resolve(true);
  /** What is in the field goes with it: it is written first. */
  const sendTo = async (to: string) => {
    picking.set(null);
    if (await write()) void sendComments(p.at.session, { thread: p.at.id, to });
  };
  // Deleted here or in another window: its list, else nothing.
  effect(() => {
    if (!now()) untracked(back);
  });
  const resolve = (open: boolean) => {
    failed.set("");
    call("threads", { op: "resolve", session: p.at.session, thread: p.at.id, open }).catch((err) => failed.set(explain(err)));
  };
  const remove = (c: Comment) =>
    confirm({
      title: "Delete this comment?",
      text: "It was not sent, and it cannot be brought back.",
      yes: "Delete",
      act: () => void call("threads", { op: "delete", session: p.at.session, thread: p.at.id, comment: c.id }).catch((err) => say(`✗ Not deleted: ${explain(err)}`)),
    });
  const place = (): Place => t().place;
  const quote = () => String((place() as { quote?: string }).quote ?? "");
  const words = () => t().comments.map((c) => `${writer(c.by, c.moved).label}: ${c.text}`).join("\n\n");
  // The lines as they are now, under the lines as they were: once an agent wrote or stopped, asked as the card opens and
  // after each answer. They stand above what is read and typed, so nothing of theirs moves it: one row is kept from the start, the
  // lines show under it as the card opens or by a press, and keep their height when the next answer changes them.
  const current = signal<Now | null>(null);
  /** The rows Now's lines have; 0: folded. */
  const nowRows = signal(0);
  const hasNow = untracked(() => {
    const at = place();
    // Of a thread an agent answered, or can: it was sent.
    return isFile(at) && !!at.lines && !!at.quote && at.side !== "old" && t().comments.some((c) => c.by.kind === "agent" || c.sent.length);
  });
  // Drawn once Now is known and the comments are measured: their height is the one they keep.
  let opening = true;
  let laid = false;
  const ready = () => {
    opening = false;
    if (laid) p.onReady();
  };
  const wait = setTimeout(() => {
    laid = true;
    ready();
  }, NOW_WAIT);
  cleanup(() => clearTimeout(wait));
  // About 48 letters stand on a row.
  const unfold = () => nowRows.set(Math.min(QUOTE_ROWS, untracked(nowText).split("\n").reduce((n, l) => n + Math.max(1, Math.ceil(l.length / 48)), 0)));
  const answers = computed(() => t().comments.filter((c) => c.by.kind === "agent").length);
  effect(() => {
    const at = untracked(place);
    if (!(answers() || stopped()) || !hasNow) return ready();
    let over = false;
    cleanup(() => (over = true));
    const got = (now: Now | null) => {
      if (over) return;
      current.set(now);
      if (opening && now && "text" in now && untracked(H) >= LOW) unfold();
      ready();
    };
    call<{ text?: string } | null>("threads", { op: "now", session: p.at.session, thread: p.at.id }).then(
      (r) => got(typeof r?.text === "string" ? nowOf(at as any, findPlace(at as any, r.text), r.text) : null),
      () => got(null),
    );
  });
  const nowSays = () => {
    const c = current();
    return !c ? "" : "says" in c ? c.says : threadPlace({ file: "Now", lines: c.lines });
  };
  const nowText = () => {
    const c = current();
    return c && "text" in c ? c.text : "";
  };
  // The list is as tall as what it opened with, `ROOM` at least once an agent can answer: what comes in later stands in
  // what is left of it, then under its end, so neither what is read nor the field moves.
  const ids = () => t().comments.map((c) => c.id).join();
  const first = untracked(ids);
  const answerable = computed(() => listed() && !resolved() && t().comments.some((c) => c.by.kind === "agent" || c.sent.length));
  let room = untracked(answerable) ? ROOM : 0;
  const tall = signal(room);
  /** Words are in the field under it. */
  const typing = signal(false);
  // Sent while it is open: that room now, once, and never under what is being typed.
  effect(() => {
    if (room || !answerable() || typing()) return;
    room = ROOM;
    tall.update((h) => Math.max(h, ROOM));
  });
  /** The height of the comments, and of what is seen of them. */
  const full = signal(0);
  const seen = signal(0);
  /** An answer came that was not scrolled to. */
  const fresh = signal(false);
  const under = () => fresh() && full() > seen() + 1;
  let scroller: any;
  let atEnd = true;
  const onScroll = (e: any) => {
    const v = e?.nativeEvent ?? e ?? {};
    if (typeof v.contentHeight !== "number") return;
    atEnd = v.contentHeight - (v.y ?? 0) - (v.height ?? 0) < 48;
    if (atEnd) fresh.set(false);
  };
  const onWords = (e: any) => {
    const h = Math.ceil(e?.bounds?.size?.height ?? 0);
    full.set(h);
    // A sent comment loses its buttons and is lower: the field stays while words are in it.
    if (untracked(ids) === first) tall.set(Math.max(room, h, untracked(typing) ? untracked(tall) : 0));
    if (untracked(under)) atEnd = false;
    laid = true;
    if (!opening) p.onReady();
  };
  const toEnd = () => {
    fresh.set(false);
    atEnd = true;
    scroller?.scrollToEnd?.({ animated: false });
  };
  // The newest in view as it opens, and again as you write one or Now takes room; an answer moves nothing.
  const lastId = computed(() => t().comments[t().comments.length - 1]?.id ?? "");
  let known: string[] | null = null;
  effect(() => {
    nowRows();
    const id = lastId();
    // The last one can also be an older one, once the one under it was deleted.
    const came = known !== null && !known.includes(id);
    known = untracked(t).comments.map((c) => c.id);
    const yours = came && untracked(t).comments.find((c) => c.id === id)?.by.kind === "person";
    if (came && !yours) return fresh.set(true);
    if (!atEnd && !yours) return;
    const wait = setTimeout(toEnd, 0);
    cleanup(() => clearTimeout(wait));
  });
  /** Where a comment went; of the last one, what came of it. */
  const sentLine = (c: Comment): SentLine | null => {
    const s = c.sent.at(-1);
    if (!s) return null;
    const text = sentSays(s, p.at.session);
    if (c.id !== lastId() || resolved() || !listed()) return { text };
    if ((sessionOfId(s.to)?.machine ?? LOCAL) !== LOCAL) return { text, then: "· it answers in its terminal" };
    if (stopped()) return { text, then: `· ${STOPPED} without an answer` };
    return isSilent(s.to) ? { text, then: "Sent. This agent does not say when it stops.", alone: true } : { text };
  };
  const changing = () => t().comments.find((c) => c.id === editing());
  return (
    <>
      <Head>
        {p.list ? <IconButton icon="arrow-left" size="sm" title="Back to the list" label="Back to the list" onPress={back} /> : null}
        <ThreadMark of={markFor(t())} size={20} />
        <Title text={gist(t())} />
        <Grow />
        {!listed() ? <Button text="Copy" icon="copy" size="sm" onPress={() => copy(words(), "Copied the comments")} /> : !resolved() ? <Button text="Resolve" icon="check" size="sm" onPress={() => resolve(false)} /> : <Button text="Open again" icon="refresh" size="sm" onPress={() => resolve(true)} />}
      </Head>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexShrink: 0, paddingTop: 10, paddingBottom: 8, paddingHorizontal: 12 }}>
        <Icon name={iconOf(place())} size={12} tone="d" />
        <Text tooltip={tip(threadPlace(place() as any))} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{threadPlace(place() as any)}</Text>
        <Grow />
        {listed() && (isFile(place()) || showerOf(place())) ? <Button text="Open" icon="external" size="sm" onPress={() => (isFile(place()) ? seek.set({ name: e()!.name, place: place() }) : openThing(e()!.name, place()))} /> : null}
        {listed() && "picture" in place() && pictureOpener() ? <Button text="Open" icon="external" size="sm" onPress={() => openPicture(e()!.name, p.at.session, p.at.id)} /> : null}
      </View>
      {quote() ? <Quote text={quote()} /> : null}
      {hasNow ? (
        <View style={{ height: 24, marginTop: -8, marginBottom: 2, flexDirection: "row", alignItems: "center", flexShrink: 0, paddingLeft: 12, paddingRight: 8 }}>
          <Sub text={nowSays()} tip={nowSays()} />
          <Grow />
          {nowText() || nowRows() ? <Button text={nowRows() ? "Hide" : "Show"} kind="ghost" size="sm" onPress={() => (nowRows() ? nowRows.set(0) : unfold())} /> : null}
        </View>
      ) : null}
      {nowRows() ? <Quote text={nowText() || nowSays() || "The file cannot be read now."} rows={nowRows()} label="The lines as they are now" /> : null}
      <View style={{ height: tall() + 1, flexShrink: 1000, minHeight: COMMENTS_MIN, flexDirection: "column" }}>
        <Scroll accessibilityLabel="Comments of the thread" ref={(r: any) => (scroller = r)} onScroll={onScroll} onLayout={(e: any) => seen.set(Math.round(e?.bounds?.size?.height ?? 0))} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, borderTopWidth: 1, borderColor: ds.hair }}>
          <View onLayout={onWords} style={{ flexDirection: "column", flexShrink: 0 }}>
            <Each of={t().comments} key={(c: Comment) => c.id}>
              {(c: () => Comment) => <Said c={c} sent={() => sentLine(c())} closed={resolved} mine={() => listed() && !resolved() && c().by.kind === "person" && unsent(c())} onDelete={() => remove(c())} />}
            </Each>
          </View>
        </Scroll>
        <NewAnswer on={under} onPress={toEnd} />
      </View>
      {why() ? <View style={{ paddingHorizontal: 12, paddingVertical: 8, flexShrink: 0 }}><Notice kind="er" text={why()} /></View> : null}
      {!listed() ? null : resolved() ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexShrink: 0, paddingVertical: 8, paddingHorizontal: 12 }}>
          <Icon name="check" size={12} tone="d" />
          <Sub text={standing(t(), p.at.session).replace(/^r/, "R")} />
        </View>
      ) : (
        // Made again when the comment being changed is another: its words are the field's.
        <Each of={[editing() ?? ""]} key={(k: string) => k}>
          {(k: () => string) => {
            const id = untracked(k);
            const draft = Drafts.at(p.at.session, { thread: id ? `${p.at.id}/${id}` : p.at.id });
            if (id && !drafts.get(draft)) drafts.set(draft, untracked(changing)?.text ?? "");
            return (
              <Write
                draft={draft}
                hint="Reply…"
                label={id ? "Your comment, changed" : "Your reply"}
                yes={() => (id ? "Save" : "Reply")}
                typing={(on) => typing.set(on)}
                hold={(w) => (write = w)}
                onSendTo={id ? undefined : pick}
                save={(text) => call("threads", { op: id ? "edit" : "write", session: p.at.session, thread: p.at.id, ...(id ? { comment: id } : {}), text }).then(() => void (id && editing.set(null)))}
              />
            );
          }}
        </Each>
      )}
      {listed() && !resolved() && picking() ? <Targets onPick={(to) => void sendTo(to)} /> : null}
    </>
  );
}

const TARGET = 32;
/** The running agents a thread can go to, under the field. Four rows show; the rest scrolls. */
function Targets(p: { onPick: (session: string) => void }) {
  const to = () => (picking() ?? []).flatMap((x) => sessions().filter((s) => s.id === x.session && s.run && runningTab(s.name)));
  return (
    <View accessibilityLabel="Send this thread to" style={{ flexDirection: "column", flexShrink: 0, borderTopWidth: 1, borderColor: ds.hair }}>
      {to().length ? (
        <Scroll style={{ maxHeight: 4 * TARGET }}>
          <Each of={to()} key={(s) => s.id!}>
            {(s) => (
              <View accessibilityLabel={`Send to ${plainLine(s().name)}`} onPress={() => p.onPick(s().id!)} hoverStyle={{ backgroundColor: palette.sel }} focusVisibleStyle={focusRing()} style={{ height: TARGET, flexShrink: 0, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, cursor: "pointer" }}>
                <Mark s={s} />
                <Title text={plainLine(s().name)} />
              </View>
            )}
          </Each>
        </Scroll>
      ) : (
        <Text style={{ paddingVertical: 10, paddingHorizontal: 12, fontSize: 12, lineHeight: 18, color: palette.d }}>No other agent runs in this folder. Start one, then send.</Text>
      )}
    </View>
  );
}

/** Over the end of the comments, so that it moves nothing. */
const NewAnswer = (p: { on: () => boolean; onPress: () => void }) => (
  <Each of={p.on() ? [1] : []}>
    {() => (
      <View style={{ position: "absolute", right: 12, bottom: 8, borderRadius: radius.sm, backgroundColor: ds.elev, boxShadow: ds.shadow }}>
        <Button text="New answer" icon="arrow-down" size="sm" onPress={p.onPress} />
      </View>
    )}
  </Each>
);

/** `then`: what came of it, never cut before `text`; `alone`: it stands instead, and `text` is read by pointing at it. */
type SentLine = { text: string; then?: string; alone?: boolean };
/** One comment: who, when, the words, whether they were sent; your own unsent ones can still change. */
function Said(p: { c: () => Comment; sent: () => SentLine | null; closed: () => boolean; mine: () => boolean; onDelete: () => void }) {
  const who = () => writer(p.c().by, p.c().moved);
  // Read once: it never changes, and the words keep their selection.
  const agent = untracked(p.c).by.kind === "agent";
  return (
    <View style={{ flexDirection: "row", gap: 10, padding: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
      <Face of={who} size={24} />
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", gap: 4 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: whoTone(who().tone) ?? palette.ink }}>{who().label}</Text>
          {who().kind === "person" ? null : <Badge text={who().kind} tint="d" />}
          <Text style={{ flexShrink: 0, fontSize: 12, color: palette.d }}>{clockText(p.c().at, Date.now())}</Text>
        </View>
        {/* No picture is loaded: a comment is words. nsh shows a link's address while the pointer is on it, whatever its words say. */}
        {/* An agent's are plain text: no mark hides what it wrote, and no link can be pressed. */}
        {agent ? <Text selectable style={{ fontSize: fs.body, lineHeight: 22, color: palette.ink }}>{p.c().text}</Text> : <Markdown markdown={p.c().text} selectable loadImage={() => Promise.resolve(undefined)} />}
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
          {p.c().done ? <Sub text="says it is done" /> : null}
          {p.sent() && !p.sent()!.alone ? <Sub text={p.sent()!.text} tip={p.sent()!.text} /> : null}
          {p.sent()?.then ? <Text tooltip={tip(p.sent()!.text)} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>{p.sent()!.then}</Text> : null}
          {p.sent() || !unsent(p.c()) ? null : p.closed() ? <Sub text="not sent" /> : <Badge text="to send" tint="at" />}
          {p.mine() ? <Button text="Edit" icon="edit" kind="ghost" size="sm" onPress={() => (picking.set(null), editing.set(p.c().id))} /> : null}
          {p.mine() ? <Button text="Delete" icon="trash" kind="ghost" size="sm" onPress={p.onDelete} /> : null}
        </View>
      </View>
    </View>
  );
}
