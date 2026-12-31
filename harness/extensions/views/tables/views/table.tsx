// A CSV or TSV file as a table, in the place of its text (`[opens]`, decision 0212): the app gives the file
// (`props().file`), the first record is the titles, and each row says the line of the file it starts on. Read only:
// the item, its strip and its edits are the Files pane's, one press away (Text, above).
//
// The file is watched while the table is shown, and read again when it changes: one read at a time, the rows replaced
// once all are found, so the row in view stays by its number. A file shown again after another opens on the row it was
// left at.
//
// Limits: 4 MiB (what the node reads for a view); no sort, no filter, no edit. The place is kept for the last 200 files
// while this copy lives: a press of Text ends it. The picked cell and the sideways scroll are not kept.

import { desk, focused, LOCAL_MACHINE, machines, props, readTextFile, watch, type ViewedFile } from "@getorrery/app";
import { batch, cleanup, computed, ds, effect, Empty, fs, Loading, palette, signal, TableView, Text, untracked, View, type TableColumn } from "@getorrery/app/ui";
import { cells, columns, recordAt, records, scan, separator, type Records } from "./csv";

/** What is drawn when there is no table: a failure, or nothing to show. */
interface Said {
  text: string;
  body?: string;
  error?: true;
}
interface Sheet {
  records: Records;
  columns: TableColumn[];
  lossy: boolean;
}

const nameOf = (path: string) => path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
/** The files whose place is kept. */
const LEFT_MAX = 200;
/** A turn of the loop: what is waiting (a key, the first rows) goes first. */
const turn = () => new Promise<void>((go) => setTimeout(go, 0));

function sheetOf(r: Records, lossy: boolean): Sheet {
  const line = { key: "line", title: "Line", width: Math.max(8, String(r.endLine).length + 4), align: "right", fixed: true } as const;
  const rest = columns(r).map((c, i): TableColumn => ({ key: `c${i}`, title: c.title, width: Math.min(40, Math.max(6, c.letters) + 3), align: c.number ? "right" : "left" }));
  return { records: r, columns: [line, ...rest], lossy };
}

export default function Table() {
  const file = () => props().file as ViewedFile | undefined;
  const path = computed(() => file()?.path);
  const ask = computed(() => `${path()}\0${file()?.at ?? 0}\0${file()?.line ?? 0}`);
  const shown = computed(() => desk.self.shown());
  const connected = computed(() => {
    const name = focused()?.machine ?? LOCAL_MACHINE;
    return machines().find((m) => m.name === name)?.connected ?? true;
  });

  const sheet = signal<Sheet | undefined>(undefined);
  /** The records found so far, the titles among them. */
  const found = signal(0);
  const said = signal<Said | undefined>(undefined);
  /** The row to bring into view, from 0. */
  const row = signal<number | undefined>(undefined);
  /** The line asked for, until the record that holds it is found. */
  let wanted: number | undefined;
  let held: string | undefined;
  /** Where each file was left: the first row in view, and the ask it was shown for (its line is not gone to again). */
  const left = new Map<string, { row: number; ask: string }>();
  const leave = (p: string, row: number) => {
    left.delete(p);
    left.set(p, { row, ask: untracked(ask) });
    if (left.size > LEFT_MAX) left.delete(left.keys().next().value!);
  };
  /** The row to go back to, until it is found, then given to the table. */
  let back: number | undefined;
  const first = signal<number | undefined>(undefined);

  const place = (r: Records) => {
    if (wanted === undefined && back !== undefined && (r.done || back < r.count - 1)) {
      first.set(Math.max(0, Math.min(back, r.count - 2)));
      back = undefined;
    }
    if (wanted === undefined || !(r.done || wanted < r.endLine)) return;
    const at = recordAt(r, wanted) - 1;
    wanted = back = undefined;
    if (at < 0) return;
    // Emptied first, so the row shown last is brought back into view when it is asked for again.
    row.set(undefined);
    setTimeout(() => row.set(at), 0);
  };
  const say = (s: Said) => batch(() => (sheet.set(undefined), said.set(s)));

  /** Reads `p` once; `gone` says the read is for nothing (another file, not shown any more). */
  const load = async (p: string, gone: () => boolean) => {
    const answer = (await readTextFile(p)) as Awaited<ReturnType<typeof readTextFile>> & { lossy?: boolean };
    if (gone()) return;
    if (!answer.ok) {
      if ("refused" in answer) return say({ text: answer.refused.why, body: answer.refused.fix, error: true });
      if (answer.code === "missing") return say({ text: `${nameOf(p)} is not there any more.`, body: "Text shows what the last commit held." });
      return say({ text: answer.error, error: true });
    }
    const text = answer.value;
    if (text.slice(0, 8000).includes("\0")) return say({ text: "This is not a table of text.", body: "Press Text, above, to see what Files says of it." });
    const old = untracked(sheet)?.records;
    if (old?.done && old.text === text) return;
    const r = records(text, /\.tsv$/i.test(p) ? "\t" : separator(text));
    if (r.done) return say({ text: `${nameOf(p)} is empty.` });
    const show = () =>
      batch(() => {
        said.set(undefined);
        sheet.set(sheetOf(r, !!answer.lossy));
        found.set(r.count);
      });
    if (!old) back = left.get(p)?.row;
    // A first read shows its first rows and counts on; a read again waits for its last, so nothing in view moves.
    let drawn = false;
    scan(r, 1000);
    for (;;) {
      if (r.done || (!old && !drawn && r.count)) {
        show();
        drawn = true;
      } else if (drawn) found.set(r.count);
      place(r);
      if (r.done) return;
      await turn();
      if (gone()) return;
      scan(r);
    }
  };

  effect(() => {
    ask();
    untracked(() => {
      wanted = left.get(path() ?? "")?.ask === ask() ? undefined : file()?.line;
      const s = sheet();
      if (s && held === path()) place(s.records);
    });
  });
  effect(() => {
    const p = path();
    if (p !== held) {
      held = p;
      batch(() => (sheet.set(undefined), said.set(undefined), row.set(undefined), first.set(undefined)));
    }
    if (!p || !shown() || (!connected() && untracked(sheet))) return;
    let gone = false;
    let busy = false;
    let again = false;
    const read = async () => {
      if (busy) return void (again = true);
      busy = true;
      do {
        again = false;
        await load(p, () => gone);
      } while (again && !gone);
      busy = false;
    };
    void read();
    let unwatch: (() => void) | undefined;
    void watch(p, () => void read()).then((r) => {
      if (!r.ok) return;
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      gone = true;
      unwatch?.();
    });
  });

  const rows = (from: number, to: number) => {
    const s = sheet();
    if (!s) return [];
    const out: Record<string, string | number>[] = [];
    for (let i = from + 1; i <= Math.min(to, found() - 1); i++) {
      const of: Record<string, string | number> = { line: s.records.line[i] };
      cells(s.records, i, s.columns.length - 1).forEach((c, n) => (of[`c${n}`] = c));
      out.push(of);
    }
    return out;
  };
  const many = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
  const foot = () => {
    const s = sheet();
    if (!s) return "";
    const size = many(found() - 1, "row");
    return s.records.done ? `${size} · ${many(s.columns.length - 1, "column")}` : `Reading… ${size} so far`;
  };
  const warnings = () => {
    const s = sheet();
    const out: string[] = [];
    if (s?.records.unclosed) out.push(`A quote opens on line ${s.records.unclosed.line} and never closes: from there each line is a row.`);
    if (s?.lossy) out.push("Some letters could not be read: the file is not UTF-8.");
    return out;
  };

  const has = computed(() => !!sheet());
  // Made once: a read again gives the same table other rows, so its scroll and its picked cell stay.
  const table = computed(() => {
    const of = held;
    return has() ? (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        <TableView columns={sheet()?.columns ?? []} scroll={{ count: Math.max(0, found() - 1), rows, show: row(), first: first(), onFirst: (n) => of === held && of && back === undefined && leave(of, n) }} />
        <View style={{ flexShrink: 0, flexDirection: "column", gap: 2, paddingHorizontal: 12, paddingVertical: 6, borderTopWidth: 1, borderColor: ds.hair }}>
          {warnings().map((w) => (
            <Text style={{ fontSize: fs.meta, color: palette.at }}>{w}</Text>
          ))}
          <Text style={{ fontSize: fs.meta, color: palette.d }}>{foot()}</Text>
        </View>
      </View>
    ) : null;
  });
  const other = () => {
    const s = said();
    if (s) return <Empty text={s.text} body={s.body} tone={s.error ? "error" : undefined} icon={s.error ? undefined : "grid"} />;
    // The props come a moment after the view starts: a pane with no file is one that has them.
    if (desk.pane() && !path()) return <Empty text="Open a CSV file from Files." icon="grid" />;
    return <Loading rows={6} />;
  };
  return (
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
      {table()}
      {has() ? null : <View style={{ flexDirection: "column", padding: 12 }}>{other()}</View>}
    </View>
  );
}
