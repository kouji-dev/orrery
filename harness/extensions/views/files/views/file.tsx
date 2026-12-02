// The File tab: the file picked in the Files tree (or sent with `run("open-file", [path, root])`), in one of two
// forms, switched with f8 or a click on `Changes  File` in its header.
//
// - File: edited in nsh's Editor, highlighted from its name. ctrl+s saves it, with the line endings and final
//   newline it was read with; ctrl+r reads it again and drops unsaved edits. ctrl+f opens a row to find (enter or f3
//   next, shift+enter or shift+f3 previous; Aa, word and .* are clicked, or alt+c, alt+w, alt+r), ctrl+g a row to go
//   to a line; esc closes either. f7 and shift+f7 go to the next and the previous changed line.
// - Changes: what differs from the last commit, in nsh's DiffView (unified): removed rows red with −, added rows
//   green with +, unchanged lines between two changes folded. f7 and shift+f7 go from change to change, around the
//   ends. A file with changes opens here; a file git says is deleted shows here only, every row removed.
//
// A change on disk reads again by itself while nothing is edited; with edits it is never read over them: a notice
// says so, and ctrl+s overwrites or ctrl+r reloads. A binary file, or one the node will not read, shows why instead.
//
// Limits:
// - No undo across a reload, nor across a switch to Changes and back: the text is kept, its edit history is not.
// - Last writer wins on ctrl+s: a save after the "changed on disk" notice overwrites that change.
// - One file at a time: picking another file drops unsaved edits (a notification says so), as does closing the tab.
// - A file with mixed line endings is saved with CRLF throughout.
// - On a remote machine the save goes through that machine's node, which checks `[requires] write`.
// - Changes compares with the last commit (`HEAD`), staged or not; a file no commit holds, a folder that is no
//   repository, or no `git`: there is nothing to compare, and the tab has File only.
// - Changes is read only: edit in File. It shows the text as it is in the tab, saved or not.
// - In File, f7 goes by the changed lines of the file as it is saved: after edits above a change, save first.
// - A commit made elsewhere is seen at the next save, change on disk or ctrl+r.
// - The words changed inside a row are not marked: nsh's terminal backend does not draw them.
// - Without colour the matches of a search have no mark (a tint is all nsh draws): the count and the caret say where.
// - A file with a line over 10,000 characters is shown without syntax colours, in both forms (`hasLongLine`): with
//   them, nsh's highlighter did not come back from a changed line of 40,000 and every file opened next drew empty.
// - Replace is not here.

import { notify, shared, watch, type Unwatch } from "@getorrery/app";
import {
  batch,
  CH,
  cleanup,
  colour,
  computed,
  CW,
  DiffView,
  effect,
  Editor,
  Field,
  keymap,
  Muted,
  Notice,
  signal,
  Text,
  Toggle,
  tone,
  untracked,
  View,
} from "@getorrery/app/ui";
import {
  baseName,
  foundText,
  isDeleted,
  isModified,
  lf,
  hasLongLine,
  lineAt,
  loadChangedLines,
  loadCommitted,
  loadFile,
  nextChange,
  readChange,
  relative,
  saveText,
  serialByKey,
  toDisk,
  type Doc,
  type Found,
  type Open,
  type Problem,
} from "./files";

type Mode = "file" | "changes";
type Option = "caseSensitive" | "wholeWord" | "regex";

export default function File() {
  const target = computed(() => shared<Open>("open"));
  // Strings, so the same file picked again keeps its edits, and so the tab is drawn again only for another file:
  // the app sends what is shared anew (a new object, the same file) whenever its state changes.
  const path = computed(() => target()?.path);
  const root = computed(() => target()?.root);
  const name = () => {
    const t = target();
    return t ? relative(t.root, t.path) : "";
  };
  /** What was read, or why not; the Editor is made again only when this (or the form shown) changes. */
  const doc = signal<Doc | undefined>(undefined);
  /** What the file holds as far as this tab knows: read or saved last. */
  const base = signal("");
  /** The Editor's text. */
  const text = signal("");
  /** The file changed on disk while edited. */
  const stale = signal(false);
  /** Why the last save failed. */
  const failed = signal<Problem | undefined>(undefined);
  /** What a save in flight writes, so its own watch event is not taken for someone else's change. */
  let writing: string | undefined;

  /** The file as the last commit has it (`\n` line ends); `undefined`: nothing to compare with. */
  const committed = signal<string | undefined>(undefined);
  /** Git says the file is deleted: its changes are all there is to show. */
  const gone = signal(false);
  /** The form shown. */
  const mode = signal<Mode>("file");
  /** The row under the header: find, go to a line, or none. */
  const bar = signal<"find" | "line" | null>(null);
  const query = signal("");
  const options = signal<Record<Option, boolean>>({ caseSensitive: false, wholeWord: false, regex: false });
  const found = signal<Found>({ count: 0 });
  const lineText = signal("");
  const lineWhy = signal("");
  /** What the diff counted, and the change it is on (from 0). */
  const stats = signal<{ added: number; deleted: number; hunks: number } | undefined>(undefined);
  const at = signal(0);
  // The Editor and the DiffView, and what they said last.
  let ed: any;
  let dv: any;
  let field: any;
  let edFocused = false;
  let placed = false;
  let scroll = { y: 0, max: 0, page: 1 };
  /** Where each change starts in the file as it is saved (lines from 0): f7 in File. */
  let changes: number[] = [];

  const modified = () => doc()?.ok === true && isModified(text(), base());
  /** There is a commit to compare with, and the text differs from it. */
  const differs = () => committed() !== undefined && lf(text()) !== committed();
  /** Shown without syntax colours: a line of it is too long for nsh's highlighter (`LONG_LINE`). */
  const plain = computed(() => hasLongLine(text()) || hasLongLine(committed() ?? ""));
  const showing = (): Mode => (untracked(gone) ? "changes" : untracked(mode));

  const show = (d: Doc) =>
    batch(() => {
      doc.set(d);
      base.set(d.ok ? d.text : "");
      text.set(d.ok ? d.text : "");
      stale.set(false);
      failed.set(undefined);
    });

  /** What git knows of the file: its committed text, and where it differs as it is saved. */
  const compare = async (p: string) => {
    const [was, lines] = await Promise.all([loadCommitted(p), loadChangedLines(p)]);
    if (path() !== p) return;
    committed.set(was);
    changes = lines;
  };

  const load = async (p: string, opened = false) => {
    const [d] = await Promise.all([loadFile(p), compare(p)]);
    if (path() !== p) return; // a file picked meanwhile wins
    const was = untracked(committed);
    const deleted = !d.ok && was !== undefined && (await isDeleted(p));
    if (path() !== p) return;
    batch(() => {
      gone.set(deleted);
      show(d);
      // A file with changes opens on them; a reload keeps the form shown.
      if (opened) {
        mode.set(d.ok && was !== undefined && lf(d.text) !== was ? "changes" : "file");
        bar.set(null);
        at.set(0);
      }
    });
  };

  const changed = serialByKey(async (p) => {
    void compare(p);
    if (doc()?.ok !== true) return load(p);
    const r = await readChange(p, () => ({ base: base(), text: text(), writing }));
    if (path() !== p || r === "same") return;
    if (r === "stale") stale.set(true);
    else show(r);
  });

  const save = async () => {
    const p = path();
    if (!p || doc()?.ok !== true) return;
    const disk = toDisk(text(), base());
    writing = disk;
    const r = await saveText(p, disk);
    writing = undefined;
    if (path() !== p) return;
    if (!r.ok) return failed.set({ why: r.why, fix: r.fix });
    batch(() => {
      base.set(disk);
      stale.set(false);
      failed.set(undefined);
    });
    void compare(p);
    notify(`Saved ${name()}`);
  };

  effect(() => {
    const p = path();
    if (!p) return;
    const shown = untracked(name);
    // Another file: its changes are placed on their first one again (the last file's scroll is past a shorter one's end).
    placed = false;
    doc.set(undefined);
    void load(p, true);
    let unwatch: Unwatch | undefined;
    let over = false;
    void watch(p, () => void changed(p)).then((r) => {
      if (!r.ok) return;
      if (over) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      over = true;
      unwatch?.();
      if (untracked(modified)) notify(`${shown}: unsaved edits dropped`);
    });
  });

  // ── The two forms ─────────────────────────────────────────────────────────

  const setMode = (m: Mode) => {
    if (untracked(gone) || untracked(doc)?.ok !== true || untracked(mode) === m) return;
    if (m === "changes" && untracked(committed) === undefined) return notify(`${name()}: no commit holds it, there is nothing to compare`);
    ed = dv = undefined;
    placed = false;
    batch(() => {
      bar.set(null);
      at.set(0);
      mode.set(m);
    });
  };

  const step = async (by: 1 | -1) => {
    if (showing() === "changes") {
      const i = await (by > 0 ? dv?.nextHunk() : dv?.previousHunk());
      if (typeof i === "number") at.set(i);
      return;
    }
    if (untracked(doc)?.ok !== true) return;
    const selections = await ed?.selections();
    const to = nextChange(changes, selections?.[selections.length - 1]?.head?.line ?? 0, by);
    if (to === undefined) return notify(`${name()}: no changed line since the last commit`);
    ed?.setSelections([{ anchor: { line: to, column: 0 }, head: { line: to, column: 0 } }]);
  };

  const scrollBy = (rows: number) => {
    if (showing() !== "changes" || !dv) return;
    dv.setScrollOffset({ x: 0, y: Math.max(0, Math.min(scroll.max, scroll.y + rows * CH)) });
  };

  // ── Find, and go to a line ────────────────────────────────────────────────

  const open = (what: "find" | "line") => {
    if (showing() !== "file" || untracked(doc)?.ok !== true) return;
    batch(() => {
      lineText.set("");
      lineWhy.set("");
      bar.set(what);
    });
  };
  const close = () => {
    if (!untracked(bar)) return;
    bar.set(null);
    ed?.focus?.();
  };
  const find = (command: "findNext" | "findPrevious") => ed?.run(command);
  const flip = (o: Option) => {
    if (untracked(bar) !== "find") return;
    options.update((v) => ({ ...v, [o]: !v[o] }));
    // A click on a switch takes the keys: the field has them back.
    focused(field);
  };
  const go = () => {
    const r = lineAt(lineText(), lf(text()).split("\n").length);
    if ("why" in r) return lineWhy.set(r.why);
    ed?.setSelections([{ anchor: { line: r.line, column: 0 }, head: { line: r.line, column: 0 } }]);
    close();
  };
  // The row's own keys, while its field has the keys: with them in the text, f3 is the Editor's own.
  const inRow = () => untracked(bar) === "find" && !edFocused;

  const key = (keys: string, run: () => void, when: "always" | "notEditing" = "always") => cleanup(keymap.bind(keys, run, { when }));
  key("ctrl+s", () => void save());
  // With ctrl, as the save: a bare r is typed into the Editor, which has the keys here.
  key("ctrl+r", () => {
    const p = path();
    if (p) void load(p);
  });
  key("ctrl+f", () => open("find"));
  key("ctrl+g", () => open("line"));
  key("escape", close);
  key("f3", () => inRow() && find("findNext"));
  key("shift+f3", () => inRow() && find("findPrevious"));
  key("shift+enter", () => inRow() && find("findPrevious"));
  key("alt+c", () => flip("caseSensitive"));
  key("alt+w", () => flip("wholeWord"));
  key("alt+r", () => flip("regex"));
  key("f7", () => void step(1));
  key("shift+f7", () => void step(-1));
  key("f8", () => setMode(showing() === "file" ? "changes" : "file"));
  // Not while a field has the keys: there the arrows are the text's.
  key("up", () => scrollBy(-1), "notEditing");
  key("down", () => scrollBy(1), "notEditing");
  key("pageup", () => scrollBy(-scroll.page), "notEditing");
  key("pagedown", () => scrollBy(scroll.page), "notEditing");

  // Made once per change, whoever reads it: nsh runs a child expression twice and mounts one of the two results,
  // and a ref kept from the other one (the Editor's, the DiffView's) answers nothing.
  const view = computed(body);
  return <View style={{ flexGrow: 1, flexDirection: "column" }}>{view()}</View>;

  /** A field that takes the keys when it appears. nsh drops a focus asked for before its layout: asked again after. */
  function focused(r: any) {
    for (const ms of [0, 50, 200]) setTimeout(() => r?.focus?.(), ms);
  }

  /** The row under the header: its label, its field, what it says, then its keys flush right. */
  function row(label: string, width: number, field: any, says: any, keys: string) {
    return (
      // No fill of its own: nsh draws a filled box that holds a field as a control, in the terminal's blue.
      <View style={{ flexDirection: "row", height: CH }}>
        <Muted>{` ${label}  `}</Muted>
        <View style={{ width: width * CW }}>{field}</View>
        <Text>{"  "}</Text>
        {says}
        <View style={{ flexGrow: 1 }} />
        <Muted numberOfLines={1}>{`${keys} `}</Muted>
      </View>
    );
  }

  function findRow() {
    const said = () => foundText(query(), found());
    const option = (label: string, o: Option) => (
      <Text onPress={() => flip(o)} style={{ color: tone(options()[o] ? "ac" : "d"), fontWeight: options()[o] ? "700" : "400" }}>
        {!colour() && options()[o] ? `[${label}]` : ` ${label} `}
      </Text>
    );
    return row(
      "Find",
      22,
      <Field
        autoFocus
        ref={(r: any) => {
          field = r;
          focused(r);
        }}
        value={query()}
        onChange={({ value }: { value: string }) => query.set(value)}
        onSubmit={() => find("findNext")}
        // The row stays open after enter: its field keeps the keys (nsh's default gives them up).
        submitBehavior="submit"
        accessibilityLabel="Find in the file"
      />,
      <Text numberOfLines={1}>
        <Text style={{ color: tone(said().bad ? "er" : "d2") }}>{said().text}</Text>
        <Text>{"   "}</Text>
        {option("Aa", "caseSensitive")}
        {option("word", "wholeWord")}
        {option(".*", "regex")}
      </Text>,
      "enter next · shift+enter previous · esc close",
    );
  }

  function lineRow() {
    const count = () => lf(text()).split("\n").length;
    return row(
      "Line",
      8,
      <Field
        autoFocus
        ref={(r: any) => {
          field = r;
          focused(r);
        }}
        value={lineText()}
        onChange={({ value }: { value: string }) => {
          lineText.set(value);
          lineWhy.set("");
        }}
        onSubmit={go}
        // A number that is no line leaves the row open, to type another.
        submitBehavior="submit"
        accessibilityLabel="Go to a line"
      />,
      <Text numberOfLines={1} style={{ color: tone(lineWhy() ? "er" : "d") }}>
        {lineWhy() || `of ${count()}`}
      </Text>,
      "enter go · esc close",
    );
  }

  function fileForm(t: Open) {
    // Made once per change, as the body is: the row's field is the one `field` holds.
    const rowShown = computed(() => (bar() === "find" ? findRow() : bar() === "line" ? lineRow() : null));
    return (
      <View style={{ flexGrow: 1, flexDirection: "column" }}>
        {rowShown()}
        <Editor
          // Typed into at once: the tab has the keys when a file opens. nsh drops a focus asked for before the
          // editor is laid out, so it is asked again after the next layouts.
          autoFocus
          ref={(r: any) => {
            ed = r;
            focused(r);
          }}
          style={{ flexGrow: 1 }}
          value={text()}
          language={plain() ? undefined : baseName(t.path)}
          onChange={({ value }: { value: string }) => text.set(value)}
          onFocus={() => (edFocused = true)}
          onBlur={() => (edFocused = false)}
          search={bar() === "find" && query() ? { query: query(), ...options() } : undefined}
          onSearchChange={({ result }: { result?: Found }) => found.set(result ?? { count: 0 })}
          softWrap
        />
      </View>
    );
  }

  function changesForm(t: Open, now: string) {
    return (
      // A box of its own to fill: the DiffView is as tall as what holds it.
      <View style={{ flexGrow: 1, flexBasis: 0 }}>
        <DiffView
          ref={(r: any) => (dv = r)}
          style={{ flexGrow: 1 }}
          oldValue={committed() ?? ""}
          newValue={now}
          language={plain() ? undefined : baseName(t.path)}
          layout="unified"
          indicators="classic"
          onStatsChange={({ stats: s }: { stats: { added: number; deleted: number; hunks: number } }) => {
            stats.set(s);
            // It opens on its first change, which is then the one f7 goes on from.
            if (placed || !s?.hunks) return;
            placed = true;
            dv?.goToHunk(0);
          }}
          onScroll={(e: any) => {
            const [offset, content, size] = [e?.offset, e?.contentSize, e?.size];
            if (!offset || !content || !size) return;
            scroll = { y: offset.y, max: Math.max(0, content.height - size.height), page: Math.max(1, Math.floor(size.height / CH) - 1) };
          }}
        />
      </View>
    );
  }

  function counts() {
    const s = stats();
    if (!s) return null;
    if (!s.hunks) return <Muted>no change since the last commit</Muted>;
    return (
      <Text numberOfLines={1}>
        <Text style={{ color: tone("d") }}>{`${s.hunks} ${s.hunks === 1 ? "change" : "changes"} · `}</Text>
        <Text style={{ color: tone("ok") }}>{`+${s.added}`}</Text>
        <Text style={{ color: tone("er") }}>{` -${s.deleted}`}</Text>
        <Text style={{ color: tone("d") }}>{` · change ${Math.min(at(), s.hunks - 1) + 1} of ${s.hunks}`}</Text>
      </Text>
    );
  }

  function hints(m: Mode, deleted: boolean): string {
    const why = plain() ? " · no syntax colours: a line is too long" : "";
    if (m === "file") return `ctrl+s save · ctrl+r reload · ctrl+f find · ctrl+g line${differs() ? " · f7 next change · f8 changes" : ""}${why}`;
    return `f7 next change · shift+f7 previous${deleted ? "" : " · f8 edit the file"} · ↑↓ pgup pgdn scroll · click ⋯ to show the lines${why}`;
  }

  // Reads the file's `path` and `root`, `doc`, `gone` and `mode` only: typing, saving, the rows and the notices
  // redraw their own expressions, never the Editor. Not `target` itself: it is a new object each time the app's
  // state is sent, and an Editor made again loses its caret and its history (and the rows would run the old one).
  function body() {
    const file = path();
    if (!file) return <Text>Pick a file in Files, beside an agent, to edit it here.</Text>;
    const t: Open = { path: file, root: root() ?? "" };
    const n = relative(t.root, t.path);
    const d = doc();
    if (!d) return <Text>{`Reading ${n}…`}</Text>;
    const deleted = gone();
    if (!d.ok && !deleted)
      return (
        <View>
          <Text>{`${n}: ${d.why}`}</Text>
          <Text>{d.fix}</Text>
        </View>
      );
    const m: Mode = deleted ? "changes" : mode();
    return (
      <View style={{ flexGrow: 1, flexDirection: "column" }}>
        <View style={{ flexDirection: "row", height: CH }}>
          <Text numberOfLines={1}>{n}</Text>
          {deleted ? <Text style={{ color: tone("er") }}>{" · deleted  "}</Text> : null}
          {/* The two forms, while there is something to compare with. */}
          {!deleted && (m === "changes" || differs()) ? (
            <View style={{ flexDirection: "row" }}>
              <Text>{"  "}</Text>
              <Toggle options={["Changes", "File"]} value={m === "changes" ? "Changes" : "File"} onChange={(v) => setMode(v === "Changes" ? "changes" : "file")} />
              <Text>{"  "}</Text>
            </View>
          ) : null}
          {m === "file" && modified() ? <Text style={{ color: tone("at") }}>{"· modified"}</Text> : null}
          {m === "changes" ? counts() : null}
        </View>
        {stale() ? (
          <Notice kind="at" text={`${n} changed on disk: ctrl+s overwrites it, ctrl+r reloads it and drops your edits`} />
        ) : null}
        {failed() ? <Notice kind="er" text={`${failed()!.why} ${failed()!.fix}`} /> : null}
        {m === "file" ? fileForm(t) : changesForm(t, d.ok ? lf(untracked(text)) : "")}
        <Muted numberOfLines={1}>{hints(m, deleted)}</Muted>
      </View>
    );
  }
}
