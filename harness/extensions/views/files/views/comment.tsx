// A comment on a file, as the old ADE took one: select text in the preview and press Comment at the selection, or
// press the + beside a line number and drag over lines. The app's box takes the words, and keeps them as a thread of the
// session running in the file's folder (`threads`, decision 0217). A line with a thread has a bar; the pointer over it
// shows the thread's circle in the +'s place, and a press on that floats its words beside the line. A preview's block
// has the circle in its margin.
// In an app with no threads the dialog here takes the words and they go into Review's queue (`run("review.comment",
// [session, path, where, text])`), a preview's selection quoted first; a line or block commented keeps a mark.
//
// Limits:
// - A thread is looked for again as the pointer comes over the column and at a save, not at each key: until then its
//   circle in the preview's margin may be off by the lines typed above it (the bars move with the text).
// - Only open threads show here; resolved ones are in the app's list, and so are those whose text cannot be found,
//   which a line over the file counts. The + is
//   not on a thread's last line, where its circle is: answer it there, or drag over the lines around it.
// - A thread's words stay where they opened: they do not follow a scroll.
// - The + is in a column of the view's own beside the Editor's numbers, not on them: nsh 0.6.1's Editor reports a
//   press on a number (`onLineNumberPress`) but no hover, press-down, drag or release there. The column finds the
//   lines from the Editor's `visibleRange` and `rangeBounds`, read as the pointer comes over it: the wheel over the
//   column does not scroll the text, and a release outside the column drops the drag.
// - With no threads, the marks are kept while the view runs, at the lines they were added at: the Editor carries them
//   through edits until the next comment sets them anew at those lines; a restart drops them. A comment once added is
//   changed or dropped in Review, not here.
// - The preview's selection needs the kit's Markdown to pass `onSelectionChange` on (see `Md` in aside.tsx).

import { notify } from "@getorrery/app";
// By namespace: an app before decision 0217 has no `ThreadNote`, and naming it would stop Files from loading there.
import * as kit from "@getorrery/app/ui";
import { Button, cleanup, desktop, ds, Field, keymap, Modal, Muted, palette, signal, Text, View } from "@getorrery/app/ui";
import { baseName } from "./files";
import { whereOf } from "./markdown";
import { lineAtY, markRange, queueInReview, quoteOf, session, span, threads, write, type Ask, type LineBox, type Spot } from "./review";

type Point = { x: number; y: number };

/** A comment added while the view runs. */
export interface Mark {
  path: string;
  start: number;
  end: number;
  note: string;
}

/** The comment being written: the File tab draws its dialog. */
export const asking = signal<Ask | null>(null);
/** The comments added while the view runs: each shows a mark (the Editor's gutter, the preview's block). */
export const marks = signal<readonly Mark[]>([]);
/** Lines being dragged over beside the Editor: tinted in it as the drag goes. */
export const dragged = signal<{ path: string; start: number; end: number } | null>(null);
/** The preview's selection: its block's lines and what is selected; `at`, its box in the block. */
export const picked = signal<{ path: string; root: string; key: string; start: number; end: number; text: string; at?: Box; page?: Box } | null>(null);

export type Box = { origin: { x: number; y: number }; size: { width: number; height: number } };
type Mouse = { pagePosition?: { x: number; y: number }; position?: { x: number; y: number }; pressedButton?: string | null; button?: string | null };

/** Open the app's box on `a`, a file that holds `text`, at the press; with no threads, the dialog. No session in its folder: say how to have one. */
export function ask(a: Ask, text: string, at?: Point) {
  const id = session(a);
  if (!id) return notify(`No session runs in ${a.root}: start one there to comment on ${baseName(a.path)}.`);
  if (!threads) return asking.set(a);
  void write(threads, a, text, id, at);
}

/** Comment on what the preview of `text` has selected (Comment at the selection, or alt+m): its block's lines. */
export function askPicked(text: string) {
  const s = picked();
  if (!s) return false;
  picked.set(null);
  const b = s.page;
  ask({ path: s.path, root: s.root, start: s.start, end: s.end, quote: quoteOf(s.text) || undefined }, text, b && { x: b.origin.x + b.size.width, y: b.origin.y + b.size.height });
  return true;
}

/** A thread to read, at its lines or on a picture (no `at`). */
type Noted = Pick<Spot, "of"> & Partial<Spot>;
/** The threads whose words float beside a line or a picture's number, and where (the view's points). */
export const reading = signal<{ path: string; ids: string[]; at: Point } | null>(null);
/** Float the words of `of` at the press; with nowhere to, the app's card. */
export function read(a: { root: string; path: string }, of: Noted[], at?: Point) {
  if (!of.length) return;
  if (at) reading.set({ path: a.path, ids: of.map((s) => s.of.thread), at });
  else void threads?.open(of[0].of.thread, undefined, session(a));
}

/** The threads being read, beside their line: kept inside the view (`size`), above the line in its lower half. Esc closes. `session`: theirs, where the file's folder does not say it. */
export function Reading(p: { path: string; root: string; session?: string; spots: () => Noted[]; size: () => { width: number; height: number } }) {
  const r = reading()!;
  const close = () => reading.set(null);
  cleanup(keymap.bind("escape", close, { when: "always" }));
  const { width, height } = p.size();
  const low = r.at.y > height / 2;
  return (
    <View style={{ position: "absolute", left: Math.max(0, Math.min(r.at.x + 8, width - 368)), ...(low ? { bottom: Math.max(0, height - r.at.y) } : { top: r.at.y }), flexDirection: "column", gap: 8 }}>
      {p
        .spots()
        .filter((s) => r.ids.includes(s.of.thread))
        .map((s) => (
          <kit.ThreadNote of={s.of} at={s.at} onClose={close} onOpen={(at) => (close(), void threads?.open(s.of.thread, at, p.session ?? session(p)))} />
        ))}
    </View>
  );
}

/** The comment dialog, as the old ADE's: the file and its lines as the title, the quote, the note; enter adds, esc cancels. */
export function CommentDialog() {
  const a = asking()!;
  const note = signal("");
  const close = () => asking.set(null);
  const where = whereOf(a);
  const add = async () => {
    const text = note().trim();
    if (!text) return;
    const r = await queueInReview(a, text);
    if (r === "added") marks.update((m) => [...m, { path: a.path, start: a.start, end: a.end, note: text }]);
    if (r !== "failed") close();
  };
  // The desktop's Modal binds esc itself; a terminal's does not.
  if (!desktop) cleanup(keymap.bind("escape", close, { when: "always" }));
  return (
    <Modal
      title={`Comment on ${baseName(a.path)} · ${where}`}
      size="sm"
      width={60}
      onClose={close}
      footer={[<Button text="Cancel" kind="ghost" onPress={close} />, <Button text="Add" kind="primary" disabled={!note().trim()} onPress={() => void add()} />]}
    >
      {a.quote ? <Muted numberOfLines={2}>{`“${a.quote}”`}</Muted> : null}
      <Field
        value={note()}
        onChange={({ value }: { value: string }) => note.set(value)}
        onSubmit={() => void add()}
        placeholder="Leave a note for the agent: what to change and why"
        accessibilityLabel={`Comment on ${where}`}
        autoFocus
      />
      {desktop ? null : <Muted>enter add · esc cancel</Muted>}
    </Modal>
  );
}

/** The column's width, in points: room for the + (14) and a little air. */
const WIDTH = 18;

/** A line's box beside the Editor; `row`, its first row's height (where the + sits). */
type Line = LineBox & { row: number };

/**
 * The column beside the Editor's line numbers (the desktop): the pointer over it shows + on its line; pressed and
 * dragged over lines, they tint as it goes; released, a comment on them. A thread's last line shows its circle instead,
 * and a press on it reads the thread. `editor()`: the Editor's ref; `onOver`: the pointer came, the threads are looked for again.
 */
export function PlusColumn(p: { editor: () => any; path: string; root: string; text: () => string; spots: () => Spot[]; onOver: () => void }) {
  /** The threads that end on `line`. */
  const endingAt = (line: number) => p.spots().filter((s) => s.at.lines[1] === line);
  /**
   * The lines in view, read as the pointer comes over the column (the Editor says nothing as it scrolls). A signal:
   * the Editor answers a turn later, after the pointer's first move has been heard. `row`: the first row's height
   * (the + sits there); `height` reaches the next line, so a wrapped line's other rows count as it.
   */
  const boxes = signal<Line[]>([]);
  /** The column's top in the root view. */
  let top = 0;
  /** The pointer's last height over the column (the root view's points), while it is over it. */
  let y: number | undefined;
  let asked = 0;
  let measuring = false;
  const hover = signal<Line | undefined>(undefined);
  const from = signal<number | undefined>(undefined);
  const lineAt = (py: number | undefined) => {
    if (py === undefined) return undefined;
    const line = lineAtY(boxes(), py);
    return boxes().find((b) => b.line === line);
  };
  // nsh 0.6.1 `EditorApi` (nsh-base src/editor/mod.rs:629, :646): `visibleRange()` and `rangeBounds(range)` answer
  // Promises; lines and columns from 0 (src/editor/data.rs:12); each box `{ bounds, pageBounds }`, `pageBounds` in
  // the root view as a mouse event's `pagePosition` (src/editor/hooks.rs:90).
  const measure = async () => {
    const ed = p.editor();
    if (!ed || measuring) return;
    const n = ++asked;
    measuring = true;
    try {
      const seen = await ed.visibleRange();
      if (!seen) return;
      const lines: number[] = [];
      for (let l = seen.start.line; l <= seen.end.line; l++) lines.push(l);
      const got = await Promise.all(lines.map((l) => ed.rangeBounds({ start: { line: l, column: 0 }, end: { line: l, column: 0 } })));
      if (n !== asked) return;
      const next: Line[] = [];
      got.forEach((b: { pageBounds: Box }[] | undefined, i: number) => {
        const box = b?.[0]?.pageBounds;
        if (box) next.push({ line: lines[i] + 1, top: box.origin.y, height: box.size.height, row: box.size.height });
      });
      for (let i = 0; i + 1 < next.length; i++) next[i].height = Math.max(next[i].row, next[i + 1].top - next[i].top);
      boxes.set(next);
      // The pointer may rest where it came: its line shows its + now, without another move.
      if (from() === undefined && y !== undefined) hover.set(lineAt(y));
    } finally {
      measuring = false;
    }
  };
  const at = (e: Mouse) => {
    const py = e?.pagePosition?.y;
    if (py === undefined) return undefined;
    y = py;
    if (e?.position) top = py - e.position.y;
    return lineAt(py);
  };
  const drop = () => {
    from.set(undefined);
    dragged.set(null);
  };
  const box = (b: { top: number; height: number }, children?: unknown) => (
    <View style={{ position: "absolute", left: 0, width: WIDTH, top: b.top - top, height: b.height, alignItems: "center", justifyContent: "center" }}>{children}</View>
  );
  return (
    <View
      accessibilityLabel="Comment on lines: press + beside a line, drag over more, release"
      style={{ width: WIDTH, flexShrink: 0, alignSelf: "stretch", overflow: "hidden", cursor: "pointer" }}
      onMouseEnter={(e: Mouse) => {
        p.onOver();
        at(e);
        void measure();
      }}
      onMouseMove={(e: Mouse) => {
        const b = at(e);
        // Nothing measured yet (the Editor had not answered, or had no text): ask again.
        if (!boxes().length) void measure();
        const f = from();
        if (f === undefined) return hover.set(b);
        // A release outside the column was not heard: the next move without the button drops the drag.
        if (e?.pressedButton !== "left") return drop();
        if (b) dragged.set({ path: p.path, ...span(f, b.line) });
      }}
      onMouseLeave={() => {
        y = undefined;
        hover.set(undefined);
      }}
      onPress={() => {}}
      onPressDown={(e: Mouse) => {
        const b = at(e) ?? hover();
        if (!b) return void measure();
        from.set(b.line);
        dragged.set({ path: p.path, start: b.line, end: b.line });
      }}
      onMouseUp={(e: Mouse) => {
        const d = dragged();
        if (e?.button !== "left" || from() === undefined || !d) return;
        drop();
        hover.set(undefined);
        const here = d.start === d.end ? endingAt(d.end) : [];
        if (here.length) return read(p, here, e.pagePosition);
        ask({ path: p.path, root: p.root, start: d.start, end: d.end }, p.text(), e.pagePosition);
      }}
    >
      {(() => {
        const d = dragged();
        if (d && d.path === p.path) return boxes().filter((b) => b.line >= d.start && b.line <= d.end).map((b) => box(b, <View style={{ width: 3, alignSelf: "stretch", backgroundColor: ds.ind }} />));
        const h = hover();
        const here = h ? endingAt(h.line) : [];
        if (h && here.length) return box({ top: h.top, height: h.row }, <kit.ThreadMark of={here[0].of} size={17} on={!!reading()} />);
        return h
          ? box(
              { top: h.top, height: h.row },
              <View style={{ width: 14, height: 14, borderRadius: 4, alignItems: "center", justifyContent: "center", backgroundColor: ds.ind }}>
                <Text style={{ fontSize: 11, lineHeight: 14, color: ds.onSolid }}>+</Text>
              </View>,
            )
          : null;
      })()}
    </View>
  );
}

/** The Editor's decorations for `path`: a bar in the gutter beside each commented line (its writer's colour), a tint on the lines dragged over or being commented on. */
export function decorationsOf(path: string, text: () => string, spots: Spot[]) {
  const out: unknown[] = [];
  for (const m of marks()) if (m.path === path) out.push({ range: markRange(m.start, m.end, text()), gutter: { style: { backgroundColor: ds.ind } } });
  for (const { of, at } of spots) out.push({ range: markRange(at.lines[0], at.lines[1], text()), gutter: { style: { backgroundColor: kit.whoTone(of.by.tone) ?? palette.d } } });
  const d = dragged();
  const a = asking();
  const tint = d?.path === path ? d : a?.path === path ? a : null;
  if (tint) out.push({ range: markRange(tint.start, tint.end, text()), lineStyle: { backgroundColor: palette.sel } });
  return out;
}
