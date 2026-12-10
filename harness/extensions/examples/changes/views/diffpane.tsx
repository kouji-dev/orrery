import { DiffView, ds, palette } from "@getorrery/app/ui";

// The board's --code-add/del tokens: sem-add / sem-del at 22% over the well, and their inks.
const ADD = { bg: "#57c98a38", ink: "#7fd7a5", word: "#57c98a66" };
const DEL = { bg: "#e06c7a38", ink: "#ef8a95", word: "#e06c7a66" };

/** The change's diff as the board draws it: a sign column, dim numbers, green and red rows (drop-in for `<DiffView>`). */
export function DiffPane(p: { old: string; new: string; name: string; split: boolean }) {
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
        lineNumber: { color: palette.dd },
        lineNumberAdded: { color: palette.dd },
        lineNumberDeleted: { color: palette.dd },
        lineAdded: { backgroundColor: ADD.bg },
        lineDeleted: { backgroundColor: DEL.bg },
        indicatorAdded: { color: ADD.ink },
        indicatorDeleted: { color: DEL.ink },
        wordAdded: { backgroundColor: ADD.word },
        wordDeleted: { backgroundColor: DEL.word },
      }}
    />
  );
}
