// Comments on a web page (decision 0225; boards `#webbrowser-states`, `#comments-thread`): the bar under the address, the
// clear layer that takes the pointer while comment mode is on, the frame, the circles and the list of sessions. The words
// are typed in the app's box (`threads`, decision 0217), never here and never in the page.
//
// The page is only asked (`pick.ts`, `in-page.ts`): one question of each kind waits at a time, and an answer is taken
// only while its question waits, or while the circles are followed. No answer opens a box unless a press on the layer
// asked for it. No script goes into a page while the mode is off and the session has no open comment at its origin, nor
// ever into a page of another site.
//
// Limits: `docs-site/use/desktop.md`, Comment on a page. The layer over a real web view is not proven by any test.

// By namespace: an app before decision 0217 has no `threads`, and naming it would stop Browser from loading there.
import * as app from "@getorrery/app";
import * as kit from "@getorrery/app/ui";
import { cleanup, computed, effect, signal, Text, untracked, View } from "nsh";
import { desk, type DeskSession, type Mark as Thread, type Result } from "@getorrery/app";
import { Button, ds, focusRing, fs, Icon, palette, tip } from "@getorrery/app/ui";
import { LOADS, READS, type PageCopy, type Shown } from "./actions";
import { cleanUrl, originOf, ownPage } from "./address";
import { answer, boxAt, MARKS_MAX, nameOf, placeOf, readPlace, script, type Answer, type Ask, type Box, type Mark, type Part, type Point, type Stand } from "./pick";

const threads = (app as { threads?: typeof app.threads }).threads;

/** What the page's view (`page.tsx`) gives. */
export interface Page {
  inject(js: string): void;
  /** The address the bar shows, and the one the web view has: a file's are not the same. */
  url(): string;
  raw(): string;
  /** An address of the web view as the bar shows it. */
  told(address: string): string;
  loading(): boolean;
  failed(): string;
  /** How many loads ended well since the page was last sent somewhere. */
  loads(): number;
}
let page: Page;

const on = signal(false);
/** A line of the bar, for 4 s. */
const said = signal("");
/** The page's place in the view, in the view's points. */
const area = signal<Box>({ x: 0, y: 0, w: 0, h: 0 });
/** The session the person chose, by its lasting id. */
const chosen = signal("");
/** The list of sessions is open; `then` goes on with the press that opened it. */
const choosing = signal<{ then?: () => void } | null>(null);
/** The part under the pointer, and the pointer. */
const over = signal<(Part & { at: Point }) | null>(null);
/** A press waits for more than 300 ms. */
const slow = signal(false);
/** The page gave no answer to a press. */
const silent = signal(false);
const hidden = signal(false);
/** Where the page says each thread's part is, by the thread's id. */
const stands = signal<ReadonlyMap<string, Stand>>(new Map());
/** The address the page told since the bar's last one: a page may change it without a load. */
const went = signal("");
/** The `at` of the circle that rings. */
const ringed = signal("");

/** Under this the bar leaves its sentence out. */
const NARROW = 420;
const CIRCLE = 20;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

let saying: ReturnType<typeof setTimeout> | undefined;
function say(text: string) {
  clearTimeout(saying);
  said.set(text);
  saying = setTimeout(() => said.set(""), 4000);
}

// ── Whose comments ──────────────────────────────────────────────────────────────────────────────────────────

type Named = { id: string; name: string };
const named = (l: DeskSession[]): Named[] => l.flatMap((s) => (s.sessionId ? [{ id: s.sessionId, name: s.name }] : []));
/** The sessions whose terminals are in this tab. */
function beside(): Named[] {
  const tab = desk.pane()?.tab;
  return tab ? named(desk.panes(tab).flatMap((p) => (p.kind === "terminal" ? (desk.sessionOf(p.id) ?? []) : []))) : [];
}
/** The ones to choose from: the tab's, then the folder's; every one for a page that has neither. */
function choices(): Named[] {
  const folder = desk.folderOf(desk.pane()?.id ?? "")?.id;
  const near = [...beside(), ...(folder ? named(desk.sessions(folder)) : [])];
  return [...new Map((near.length ? near : named(desk.sessions())).map((s) => [s.id, s])).values()];
}
/** The one comments go to: the chosen one, else the only one in the tab. Never guessed. */
function session(): Named | undefined {
  const own = beside();
  return named(desk.sessions()).find((s) => s.id === chosen()) ?? (own.length === 1 ? own[0] : undefined);
}

/** An older app keeps no comments: no button. */
export const offers = () => !!threads;
/** Why the button is off; "" when it works. */
const off = () => (!ownPage(page.url()) ? "Comments work on pages of this computer" : !choices().length ? "Open a session first: a comment goes to its agent" : "");

// ── The page is asked ───────────────────────────────────────────────────────────────────────────────────────

type Put<T> = T extends unknown ? Omit<T, "n" | "o" | "w"> : never;
const waits = new Map<Ask["op"], { q: Ask; done: (a: Answer | null) => void; timer: ReturnType<typeof setTimeout> }>();
/** The circles the page follows, and whose they are. */
let following: { q: Ask; ids: string[] } | null = null;
let seq = 0;

const numbered = (what: Put<Ask>) => ({ ...what, n: `${what.op}-${++seq}`, o: originOf(untracked(page.raw)), w: untracked(area).w }) as Ask;
function drop(op: Ask["op"]) {
  clearTimeout(waits.get(op)?.timer);
  waits.delete(op);
}
/** Asks the page, in place of a question of that kind that waits; `done` hears null when no good answer came in `ms`. */
function ask(what: Put<Ask>, ms: number, done: (a: Answer | null) => void) {
  drop(what.op);
  if (!ownPage(untracked(page.raw))) return done(null);
  const q = numbered(what);
  const timer = setTimeout(() => (waits.delete(q.op), done(null)), ms);
  waits.set(q.op, { q, done, timer });
  page.inject(script(q));
}
/** The web view's `onMessage`. What nobody asked for is dropped before it is read. */
export function heard(e: any) {
  const data = (e?.nativeEvent ?? e)?.data;
  const size = untracked(area);
  for (const [op, w] of waits) {
    const a = answer(data, w.q, size);
    if (!a) continue;
    drop(op);
    return w.done(a);
  }
  const f = following;
  const a = f && answer(data, f.q, size);
  if (!f || !a) return;
  went.set(cleanUrl(page.told(a.href)));
  stands.set(new Map(f.ids.map((id, i) => [id, a.marks![i]])));
}

// ── The mode ────────────────────────────────────────────────────────────────────────────────────────────────

/** A press whose answer has not come: the next key or press ends it, so a late box never opens over what is typed. */
let pressed: ReturnType<typeof setTimeout> | undefined;
export function forget() {
  if (pressed === undefined) return;
  clearTimeout(pressed);
  pressed = undefined;
  slow.set(false);
  drop("part");
}
function end(why = "") {
  forget();
  drop("part");
  drop("wheel");
  on.set(false);
  over.set(null);
  silent.set(false);
  choosing.set(null);
  if (why) say(why);
}
export function toggle() {
  const why = untracked(off);
  if (untracked(on)) end();
  else if (why) say(why);
  else if (untracked(page.failed)) say("The page did not load: load it again, then comment");
  else on.set(true);
}
/** Esc has something to close here. */
export const open = () => on() || !!choosing();
export function escape(): boolean {
  if (!untracked(open)) return false;
  if (untracked(choosing)) choosing.set(null);
  else end();
  return true;
}

/** The pointer in the page, from an event of the view. */
function pointOf(e: any): Point | null {
  const p = e?.pagePosition;
  const a = untracked(area);
  return p ? { x: Math.max(0, Math.min(a.w, p.x - a.x)), y: Math.max(0, Math.min(a.h, p.y - a.y)) } : null;
}
/** The boxes of the app that are open for this page: the frame stays on the part they are about. */
let writing = 0;
/** Where the pointer went while a question waited. */
let next: Point | null = null;
function look(p: Point) {
  if (writing || untracked(page.loading)) return;
  next = p;
  if (waits.has("part") || waits.has("wheel")) return;
  next = null;
  ask({ op: "part", ...p }, 1000, (a) => saw(a, p));
}
function saw(a: Answer | null, p: Point) {
  if (!untracked(on) || writing) return;
  over.set(a?.part ? { ...a.part, at: p } : null);
  if (next) look(next);
}
let turned: Point = { x: 0, y: 0 };
function wheel(e: any) {
  const p = pointOf(e);
  if (!p || untracked(page.loading)) return;
  // A notch of a mouse comes as lines, a touchpad as points.
  const k = e?.deltaMode === "lines" ? 40 : 1;
  turned = { x: turned.x + (Number(e?.delta?.x) || 0) * k, y: turned.y + (Number(e?.delta?.y) || 0) * k };
  if (waits.has("wheel")) return;
  const by = turned;
  turned = { x: 0, y: 0 };
  ask({ op: "wheel", ...p, dx: by.x, dy: by.y }, 1000, (a) => {
    saw(a, p);
    if (turned.x || turned.y) wheel({ ...e, delta: { x: 0, y: 0 } });
  });
}

/** The host's refusal when the keys went to another view or a terminal since the press: the person is typing there. */
const NO_KEYS = "this view does not have the keys";
function tell(r: Result<unknown>) {
  if (r.ok || ("refused" in r && r.refused.why === NO_KEYS)) return;
  say("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : `The comment did not open: ${r.error}. Try again`);
}
const inView = (p: Point): Point => ({ x: untracked(area).x + p.x, y: untracked(area).y + p.y });
async function write(to: Named, part: Part | null, url: string, at: Point) {
  writing++;
  try {
    tell(await threads!.write(placeOf(url, part), inView(at), to.id));
  } finally {
    writing--;
  }
}
/** Goes on with `then` once it is known whose comment it is. */
function withSession(then: (s: Named) => void) {
  const s = untracked(session);
  if (s) then(s);
  else choosing.set({ then: () => withSession(then) });
}
function press(e: any) {
  const p = pointOf(e);
  forget();
  silent.set(false);
  choosing.set(null);
  if (!p) return;
  if (untracked(page.loading)) return say("The page is still loading");
  withSession((s) => {
    next = null;
    pressed = setTimeout(() => slow.set(true), 300);
    ask({ op: "part", ...p }, 1000, (a) => {
      clearTimeout(pressed);
      pressed = undefined;
      slow.set(false);
      if (!a) return silent.set(true);
      const part = a.part ?? null;
      over.set(part && { ...part, at: p });
      void write(s, part, page.told(a.href), part ? boxAt(part.box, p, untracked(area)) : p);
    });
  });
}
/** The address comments are about now. */
const here = () => went() || cleanUrl(page.url());
function wholePage() {
  forget();
  silent.set(false);
  withSession((s) => void write(s, null, untracked(here), { x: Math.max(1, (untracked(area).w - 400) / 2), y: 0 }));
}

// ── The circles ─────────────────────────────────────────────────────────────────────────────────────────────

type Placed = { of: Thread; at: string; url: string; mark: Mark | null };
/** The session's open threads at this origin. */
let atOrigin: () => Placed[] = () => [];
const onPage = () => atOrigin().filter((t) => t.url === here());
const parts = () => onPage().filter((t) => t.mark);

/** Has the page follow `marks`; null: nothing any more. */
function follow(marks: { ids: string[]; marks: Mark[] } | null) {
  const was = following;
  following = null;
  if (marks) {
    const q = numbered({ op: "marks", marks: marks.marks });
    following = { q, ids: marks.ids };
    return page.inject(script(q));
  }
  stands.set(new Map());
  if (was && ownPage(untracked(page.raw)) && !untracked(page.loading)) page.inject(script({ ...was.q, op: "marks", n: "", marks: [] } as Ask));
}
async function openThread(t: Placed | undefined, box?: Box) {
  forget();
  const s = untracked(session);
  if (!s) return;
  const at = box ? boxAt(box, { x: box.x, y: box.y + box.h }, untracked(area)) : { x: 8, y: 0 };
  tell(await threads!.open(t?.of.thread, inView(at), s.id));
}

// ── What the mailbox orders ─────────────────────────────────────────────────────────────────────────────────

let seeking: ReturnType<typeof setTimeout> | undefined;
/** Scrolls to a comment's part and rings its circle. A page just opened may draw it a moment later. */
export function showPlace(s: Shown) {
  const mark = readPlace(s)?.mark;
  chosen.set(s.session);
  hidden.set(false);
  clearTimeout(seeking);
  if (!mark) return;
  let until = Date.now() + LOADS;
  const seek = () => {
    const later = () => {
      if (Date.now() >= until) say("This part is not on the page any more");
      else seeking = setTimeout(seek, 300);
    };
    if (untracked(page.loading)) return later();
    ask({ op: "show", mark }, 1000, (a) => {
      if (!a?.mark || a.mark.as === "gone") {
        if (a) until = Math.min(until, Date.now() + 2000);
        return later();
      }
      ringed.set(s.at);
      seeking = setTimeout(() => ringed.set(""), 1200);
    });
  };
  seek();
}
let reads = 0;
/** Ends a read whose order was replaced: nobody waits for it. */
export function endRead() {
  reads++;
  drop("read");
}
/** A copy of the page, or why there is none; null once `endRead` ended it. */
export async function readPage(): Promise<PageCopy | string | null> {
  endRead();
  const mine = reads;
  // A page just sent somewhere does not say that it loads yet.
  const waiting = () => !untracked(page.failed) && (untracked(page.loading) || !untracked(page.loads));
  for (const end = Date.now() + LOADS; waiting() && Date.now() < end; await sleep(100)) if (mine !== reads) return null;
  if (mine !== reads) return null;
  if (untracked(page.failed)) return "The page did not load: read browser.current for the reason, then run browser.reload";
  if (waiting()) return `The page was still loading after ${LOADS / 1000} s: run browser.read again`;
  if (!ownPage(untracked(page.url))) return "The page went to another site, and only a page of this computer is read: open localhost or a file with browser.go";
  const a = await new Promise<Answer | null>((done) => ask({ op: "read" }, READS, done));
  if (mine !== reads) return null;
  return a?.read ? { ...a.read, url: page.told(a.href) } : `The page gave no answer in ${READS / 1000} s: run browser.reload, then read it again`;
}

// ── What the view draws ─────────────────────────────────────────────────────────────────────────────────────

/** Called once by the page's view, before it draws the parts below. */
export function begin(given: Page) {
  page = given;
  atOrigin = computed(() => {
    const s = session();
    if (!s || !threads || !ownPage(page.raw())) return [];
    return threads.of(s.id).flatMap((of) => {
      if (of.state !== "open" || !("at" in of.place) || of.place.view !== "browser") return [];
      const to = readPlace(of.place);
      return to && originOf(to.url) === originOf(page.url()) ? [{ of, at: String(of.place.at), ...to }] : [];
    });
  });
  effect(() => {
    page.url();
    went.set("");
  });
  // Another site or a failed load ends the mode; a load of the same site does not.
  effect(() => {
    const why = page.failed() ? "The page did not load: comments are off" : off();
    if (on() && why) untracked(() => end(why));
  });
  effect(() => {
    if (page.loading()) untracked(() => (forget(), over.set(null), silent.set(false)));
  });
  let last = "";
  effect(() => {
    const all = parts().slice(0, MARKS_MAX);
    const some = atOrigin().length > 0 && page.loads() > 0 && !page.loading() && !page.failed() && area().w > 0;
    const marks = some ? { ids: all.map((t) => t.of.thread), marks: all.map((t) => t.mark!) } : null;
    // A comment more in a thread changes nothing for the page.
    const now = marks ? JSON.stringify([page.loads(), originOf(page.raw()), area().w, marks]) : "";
    if (now === last) return;
    last = now;
    untracked(() => follow(marks));
  });
  cleanup(() => {
    for (const op of [...waits.keys()]) drop(op);
    for (const t of [saying, seeking, pressed]) clearTimeout(t);
  });
}
/** The page's own box was laid out. */
export function laid(e: any) {
  const b = e?.bounds;
  if (!b) return;
  const now = { x: Math.round(b.origin?.x ?? 0), y: Math.round(b.origin?.y ?? 0), w: Math.round(b.size?.width ?? 0), h: Math.round(b.size?.height ?? 0) };
  const was = untracked(area);
  if (now.x !== was.x || now.y !== was.y || now.w !== was.w || now.h !== was.h) area.set(now);
}

/** The button of the page's bar. */
export function CommentButton() {
  return (
    <kit.IconButton
      icon="chat"
      size={24}
      title={on() ? "Stop commenting · Ctrl+M" : off() || "Comment on this page · Ctrl+M"}
      label={on() ? "Comment, on" : "Comment"}
      kind={on() ? "primary" : undefined}
      tone={off() ? "dd" : "d"}
      onPress={toggle}
    />
  );
}

/** Under the address: while the mode is on, while it has something to say, and while this address has an open comment. */
export function CommentBar() {
  const lost = () => parts().filter((t) => stands().get(t.of.thread)?.as === "gone").length;
  const more = () => Math.max(0, parts().length - MARKS_MAX);
  const text = () => said() || (silent() ? "This page did not say what is there. Comment on the whole page?" : on() && area().w >= NARROW ? "Comment on this page" : "");
  return (
    <>
      {on() || said() || onPage().length ? (
        <View focusable={false} accessibilityLabel="Comments on this page" style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 8, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
          {text() ? <Text tooltip={tip(text())} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.ink, fontSize: fs.meta }}>{text()}</Text> : null}
          {on() ? (
            <View
              accessibilityLabel={`Comments go to ${session()?.name ?? "no session yet"}: choose the session`}
              onPress={() => (forget(), choosing.update((c) => (c ? null : {})))}
              hoverStyle={{ backgroundColor: palette.chip }}
              focusVisibleStyle={focusRing()}
              style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 4, paddingHorizontal: 6, borderRadius: 5, flexShrink: 1, minWidth: 0, cursor: "pointer" }}
            >
              <Text style={{ color: palette.d, fontSize: fs.meta, flexShrink: 0 }}>to</Text>
              <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.ink, fontSize: fs.meta, fontWeight: "600" }}>{session()?.name ?? "Choose a session"}</Text>
              <Icon name="chevron-down" size={12} tone="d" />
            </View>
          ) : null}
          {/* A comment on the whole page has no part to stand beside. */}
          <Each of={hidden() ? [] : onPage().filter((t) => !t.mark)} key={(t: Placed) => t.of.thread}>
            {(t: () => Placed) => <kit.ThreadMark of={t().of} size={CIRCLE} onPress={() => void openThread(t(), { x: 8, y: 0, w: CIRCLE, h: 1 })} />}
          </Each>
          {lost() ? <Button text={`${lost()} not on this page now`} kind="ghost" size="sm" onPress={() => void openThread(undefined)} /> : null}
          {more() ? <Button text={`${more()} more not shown`} kind="ghost" size="sm" onPress={() => void openThread(undefined)} /> : null}
          <View style={{ flexGrow: 1, flexShrink: 1, minWidth: 0 }} />
          {onPage().length ? <Button text={hidden() ? "Show circles" : "Hide circles"} kind="ghost" size="sm" onPress={() => hidden.update((h) => !h)} /> : null}
          {on() ? <Button text="Whole page" kind="ghost" size="sm" onPress={wholePage} /> : null}
          {on() ? <Button text="Done" size="sm" onPress={() => end()} /> : null}
        </View>
      ) : null}
    </>
  );
}

/** A circle at its part's right edge, in sight; the next of the same part beside it. */
function circles() {
  if (hidden()) return [];
  const a = area();
  const taken = new Map<string, number>();
  return parts().flatMap((t) => {
    const box = stands().get(t.of.thread)?.box;
    if (!box) return [];
    const spot = `${Math.round(box.x + box.w)} ${Math.round(box.y)}`;
    const n = taken.get(spot) ?? 0;
    taken.set(spot, n + 1);
    return [{ ...t, box, x: Math.max(0, Math.min(box.x + box.w + 4 + n * (CIRCLE + 4), a.w - CIRCLE - 2)), y: Math.max(2, Math.min(box.y + box.h / 2 - CIRCLE / 2, a.h - CIRCLE - 2)) }];
  });
}
type Circle = ReturnType<typeof circles>[number];

/** Over the page, drawn after its web view: the page gets nothing of the pointer while the layer is there, and cannot press or fake what is drawn here. */
export function CommentLayer() {
  const label = () => (slow() ? "Reading…" : over() ? nameOf(over()!) : "");
  const under = (b: Box) => (b.y + b.h + 26 <= area().h ? b.y + b.h + 4 : Math.max(0, b.y - 24));
  return (
    <>
      {on() ? (
        <View
          focusable={false}
          accessibilityLabel="The page: press a part to comment on it"
          onPress={press}
          onMouseMove={(e: any) => {
            const p = pointOf(e);
            if (p) look(p);
          }}
          onMouseLeave={() => (next = null)}
          onWheel={wheel}
          style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, cursor: "pointer" }}
        />
      ) : null}
      {on() && over() ? <View testID="comment-frame" style={{ position: "absolute", left: over()!.box.x, top: over()!.box.y, width: over()!.box.w, height: over()!.box.h, borderWidth: 2, borderColor: palette.ac, borderRadius: 3, pointerEvents: "none" }} /> : null}
      {on() && over()?.holds ? <View style={{ position: "absolute", left: over()!.at.x - 3, top: over()!.at.y - 3, width: 6, height: 6, borderRadius: 3, backgroundColor: palette.ac, pointerEvents: "none" }} /> : null}
      {on() && over() && label() ? (
        <View style={{ position: "absolute", left: over()!.box.x, top: under(over()!.box), maxWidth: 320, height: 20, justifyContent: "center", paddingHorizontal: 6, borderRadius: 4, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, pointerEvents: "none" }}>
          <Text style={{ numberOfLines: 1, color: palette.ink, fontSize: fs.badge }}>{label()}</Text>
        </View>
      ) : null}
      <Each of={circles()} key={(c: Circle) => c.of.thread}>
        {(c: () => Circle) => (
          <View style={{ position: "absolute", left: c().x, top: c().y }}>
            <kit.ThreadMark of={c().of} size={CIRCLE} on={ringed() === c().at} onPress={() => void openThread(c(), c().box)} />
          </View>
        )}
      </Each>
      {choosing() ? (
        <View accessibilityLabel="Sessions to comment to" style={{ position: "absolute", left: 8, top: 4, width: Math.min(280, Math.max(0, area().w - 16)), flexDirection: "column", padding: 4, borderRadius: 8, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow }}>
          {/* As many as the page has room for: the tab's come first. */}
          {choices().slice(0, Math.max(3, Math.floor((area().h - 20) / 28))).map((s) => (
            <View
              accessibilityLabel={`Comment to ${s.name}`}
              onPress={() => {
                const then = untracked(choosing)?.then;
                chosen.set(s.id);
                choosing.set(null);
                then?.();
              }}
              focusVisibleStyle={focusRing()}
              hoverStyle={{ backgroundColor: ds.elevHover }}
              style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderRadius: 5, cursor: "pointer", backgroundColor: s.id === session()?.id ? ds.elevHover : "transparent" }}
            >
              <Icon name="terminal" size={12} tone="d" />
              <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.ink, fontSize: fs.meta }}>{s.name}</Text>
            </View>
          ))}
        </View>
      ) : null}
    </>
  );
}
