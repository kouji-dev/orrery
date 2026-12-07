// A comment on a file, as the old ADE took one: select text in the preview and press Comment at the selection, or
// press the + beside a line number and drag over lines, then write it in the dialog (enter adds, esc cancels). It
// goes into Review's queue for the session running in the file's folder (`run("review.comment", [session, path,
// where, text])`), a preview's selection quoted first. A line or block commented keeps a mark while the view runs.
//
// Limits:
// - The + is in a column of the view's own beside the Editor's numbers, not on them: nsh 0.6.1's Editor reports a
//   press on a number (`onLineNumberPress`) but no hover, press-down, drag or release there. The column finds the
//   lines from the Editor's `visibleRange` and `rangeBounds`, read as the pointer comes over it: the wheel over the
//   column does not scroll the text, and a release outside the column drops the drag.
// - The marks are kept while the view runs, at the lines they were added at: the Editor carries them through edits
//   until the next comment sets them anew at those lines; a restart drops them. A comment once added is changed or
//   dropped in Review, not here.
// - The preview's selection needs the kit's Markdown to pass `onSelectionChange` on (see `Md` in aside.tsx).

import { agents, focused, notify, run, type Result } from "@getorrery/app";
import { Button, cleanup, desktop, ds, Field, keymap, Modal, Muted, palette, signal, Text, View } from "@getorrery/app/ui";
import { baseName, relative, sessionAt } from "./files";
import { whereOf } from "./markdown";
import { lineAtY, markRange, quoteOf, span, withQuote, type LineBox } from "./review";

/** A comment asked for: the file, its lines (from 1), and what the preview's selection quotes. */
export interface Ask {
  path: string;
  root: string;
  start: number;
  end: number;
  quote?: string;
}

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
export const picked = signal<{ path: string; root: string; key: string; start: number; end: number; text: string; at?: Box } | null>(null);

export type Box = { origin: { x: number; y: number }; size: { width: number; height: number } };
type Mouse = { pagePosition?: { x: number; y: number }; position?: { x: number; y: number }; pressedButton?: string | null; button?: string | null };

/** A failed call said as one line: the refusal's why and fix, or the error. */
const failText = (r: Result<unknown>) => (r.ok ? "" : "refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);

const session = (a: { root: string; path: string }) => sessionAt(a.root, a.path, agents(), focused());

/** Open the dialog on `a` when a session runs in its folder; else say how to have one. */
export function ask(a: Ask) {
  if (!session(a)) return notify(`No session runs in ${a.root}: start one there to comment on ${baseName(a.path)}.`);
  asking.set(a);
}

/** Comment on what the preview has selected (Comment at the selection, or alt+m). */
export function askPicked() {
  const s = picked();
  if (!s) return false;
  picked.set(null);
  ask({ path: s.path, root: s.root, start: s.start, end: s.end, quote: quoteOf(s.text) || undefined });
  return true;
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
    const id = session(a);
    if (!id) {
      close();
      return notify(`No session runs in ${a.root} any more: start one there and comment again.`);
    }
    const r = await run("review.comment", [id, relative(a.root, a.path).replace(/\\/g, "/"), where, withQuote(text, a.quote)]);
    if (!r.ok) return notify(`Not added to Review. ${failText(r)}`);
    marks.update((m) => [...m, { path: a.path, start: a.start, end: a.end, note: text }]);
    close();
    notify("Added to Review");
  };
  // The desktop's Modal binds esc itself; a terminal's does not.
  if (!desktop) cleanup(keymap.bind("escape", close, { when: "always" }));
  return (
    <Modal
      title={`Comment on ${baseName(a.path)} · ${where}`}
      width={desktop ? 440 : 60}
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
      {desktop ? <Text style={{ fontSize: 11, color: palette.dd }}>queued in Review for the session</Text> : <Muted>enter add · esc cancel</Muted>}
    </Modal>
  );
}

/** The column's width, in points: room for the + (14) and a little air. */
const WIDTH = 18;

/** A line's box beside the Editor; `row`, its first row's height (where the + sits). */
type Line = LineBox & { row: number };

/**
 * The column beside the Editor's line numbers (the desktop): the pointer over it shows + on its line; pressed and
 * dragged over lines, they tint as it goes; released, the comment dialog for them. `editor()`: the Editor's ref.
 */
export function PlusColumn(p: { editor: () => any; path: string; root: string }) {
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
        ask({ path: p.path, root: p.root, start: d.start, end: d.end });
      }}
    >
      {(() => {
        const d = dragged();
        if (d && d.path === p.path) return boxes().filter((b) => b.line >= d.start && b.line <= d.end).map((b) => box(b, <View style={{ width: 3, alignSelf: "stretch", backgroundColor: ds.ind }} />));
        const h = hover();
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

/** The Editor's decorations for `path`: a bar in the gutter beside each commented line, a tint on the lines dragged over or being commented on. */
export function decorationsOf(path: string, text: () => string) {
  const out: unknown[] = [];
  for (const m of marks()) if (m.path === path) out.push({ range: markRange(m.start, m.end, text()), gutter: { style: { backgroundColor: ds.ind } } });
  const d = dragged();
  const a = asking();
  const tint = d?.path === path ? d : a?.path === path ? a : null;
  if (tint) out.push({ range: markRange(tint.start, tint.end, text()), lineStyle: { backgroundColor: palette.sel } });
  return out;
}
