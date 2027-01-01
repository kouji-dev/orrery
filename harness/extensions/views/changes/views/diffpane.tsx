import * as kit from "@getorrery/app/ui";
import { Button, computed, DiffView, ds, focusRing, palette, signal, Text, View } from "@getorrery/app/ui";
import { diffTints, grouped, hasLongLine, LONG_LINE, type Spot } from "./changes";
import { cutPatch, cutTexts } from "./longlines";

/** By namespace: an older app's kit has no `DiffStay`; there new texts keep the scroll, not the change that is read. */
const Diff = (kit as { DiffStay?: typeof kit.DiffStay }).DiffStay ?? DiffView;

type Side = "old" | "new";
type Point = { x: number; y: number };
/** The threads of a file: where they hang, what draws one, and what a line or a range (from 0) commented on calls. */
export interface Notes {
  at: () => Spot[];
  draw: (id: string) => unknown;
  add: (side: Side, start: number, end: number, at?: Point) => void;
  /** Where the pointer is over the diff. */
  over: (at?: Point) => void;
}

/**
 * The change's diff as the board draws it: a sign column, muted numbers, green and red rows (drop-in for `<DiffView>`).
 * Two texts, or git's `patch` alone: that one takes no `notes` (nsh counts a patch's lines from its first one, not the
 * file's). `notes` is one object for as long as the pane lives; make a pane per file. Its long lines are cut to what
 * changed in them, wrapped so that it is in sight, until the person asks for them whole; the lines and their numbers stay.
 */
export function DiffPane(p: { old?: string; new?: string; patch?: string; name: string; split: boolean; notes?: Notes }) {
  const t = diffTints(palette);
  const plain = computed(() => [p.old, p.new, p.patch].some((text) => !!text && hasLongLine(text)));
  const whole = signal(false);
  const cut = () => plain() && !whole();
  const drawn = computed<{ old?: string; new?: string; patch?: string }>(() => {
    const { old, new: now, patch } = p;
    return !cut() ? { old, new: now, patch } : patch === undefined ? cutTexts(old ?? "", now ?? "") : cutPatch(patch);
  });
  const noted = p.notes
    ? {
        onLineNumberPress: ({ line }: { line: { side: Side; line: number } }) => p.notes?.add(line.side, line.line, line.line),
        renderAddAnnotation: (r: { side: Side; start: number; end: number }) => (
          <View accessibilityLabel="Comment on these lines" onPress={(e: any) => p.notes?.add(r.side, r.start, r.end, e?.pagePosition)} focusVisibleStyle={focusRing()} style={{ width: 16, height: 16, borderRadius: 4, alignItems: "center", justifyContent: "center", backgroundColor: palette.pri, cursor: "pointer" }}>
            <Text style={{ fontSize: 12, fontWeight: "700", color: palette.onPri }}>+</Text>
          </View>
        ),
        renderAnnotation: (a: { id: string }) => p.notes?.draw(a.id),
      }
    : {};
  return (
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
      {plain() ? (
        <View style={{ flexShrink: 0, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 12, paddingRight: 8, paddingVertical: 4, borderBottomWidth: 1, borderColor: ds.hair }}>
          <Text style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d2 }}>
            {whole() ? `Lines over ${grouped(LONG_LINE)} characters are whole: a change may be far to the right.` : `Lines over ${grouped(LONG_LINE)} characters show only what changed in them.`}
          </Text>
          <Button size="sm" kind="ghost" text={whole() ? "Show only the changes" : "Show whole lines"} onPress={() => whole.set(!whole())} />
        </View>
      ) : null}
      <View onMouseMove={p.notes ? (e: { pagePosition?: Point }) => p.notes?.over(e?.pagePosition) : undefined} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
        <Diff
          style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
          oldValue={drawn().old}
          newValue={drawn().new}
          patch={drawn().patch}
          // Empty is no language; none given is the patch's own.
          language={plain() ? "" : p.name.slice(p.name.lastIndexOf("/") + 1)}
          // Only with no long line left: one of 1 MB would wrap into thousands of rows.
          softWrap={cut()}
          layout={p.split ? "split" : "unified"}
          indicators="classic"
          fontFamily={ds.mono}
          fontSize={13}
          lineHeight={18}
          annotations={(p.notes?.at() ?? []).map(({ id, side, line }) => ({ id, side, line }))}
          {...noted}
          styles={{
            lineNumber: { color: palette.d },
            lineNumberAdded: { color: palette.d },
            lineNumberDeleted: { color: palette.d },
            lineAdded: { backgroundColor: t.addBg },
            lineDeleted: { backgroundColor: t.delBg },
            indicatorAdded: { color: t.add },
            indicatorDeleted: { color: t.del },
            wordAdded: { backgroundColor: t.addWord },
            wordDeleted: { backgroundColor: t.delWord },
          }}
        />
      </View>
    </View>
  );
}
