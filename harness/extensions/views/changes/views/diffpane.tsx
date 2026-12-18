import { DiffView, ds, palette } from "@getorrery/app/ui";
import { diffTints } from "./changes";

/** The change's diff as the board draws it: a sign column, muted numbers, green and red rows (drop-in for `<DiffView>`). */
export function DiffPane(p: { old: string; new: string; name: string; split: boolean }) {
  const t = diffTints(palette);
  return (
    <DiffView
      style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
      oldValue={p.old}
      newValue={p.new}
      language={p.name.slice(p.name.lastIndexOf("/") + 1)}
      layout={p.split ? "split" : "unified"}
      indicators="classic"
      fontFamily={ds.mono}
      fontSize={13}
      lineHeight={18}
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
  );
}
