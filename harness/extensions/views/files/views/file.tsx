// The File tab: the files picked in the Files tree (or sent with `run("open-file", [path, root, line])`), each as a
// tab of its own (● when it has unsaved edits), the shown one in one of two forms, switched with f8 or a click on
// `Changes  File` in its header. Above the text, its breadcrumb (the folder down to the file) and the caret's place.
//
// - File: edited in nsh's Editor, highlighted from its name. ctrl+s saves it, ctrl+shift+s saves every tab, with the
//   line endings and final newline each was read with; ctrl+r reads it again and drops unsaved edits. ctrl+f opens
//   a row to find (enter or f3 next, shift+enter or shift+f3 previous; Aa, word and .* are clicked, or alt+c, alt+w,
//   alt+r), ctrl+g a row to go to a line; esc closes either. f7 and shift+f7 go to the next and the previous changed line.
// - Changes: what differs from the last commit, in nsh's DiffView (unified): removed rows red with −, added rows
//   green with +, unchanged lines between two changes folded. f7 and shift+f7 go from change to change, around the
//   ends. A file with changes opens here; a file git says is deleted shows here only, every row removed.
// - Tabs: ctrl+w closes the shown one, ctrl+alt+w the others (a right click on a tab too); a tab with unsaved
//   edits asks first: save, don't save, or cancel. ctrl+pagedown / ctrl+pageup go to the next and previous tab,
//   alt+← and alt+→ back and forward through what was shown, ctrl+e lists the recent files.
// - Beside the text (`aside.tsx`, read only): a Markdown file's preview (alt+p: source, preview, both), Blame
//   (alt+b), History (alt+h) and Local history (alt+l); on the desktop, the header's toggle and chips. Restoring a
//   version asks first, and keeps the tab's text (unsaved edits too) in local history before it writes.
//
// A change on disk reads again by itself while nothing is edited; with edits it is never read over them: a notice
// asks which to keep (Keep mine saves over it, Use the disk's reloads). A binary file, or one the node will not read,
// shows why instead; a text over 2 MB opens read only, with a notice.
//
// Limits:
// - No undo across a reload, a switch of tab, nor a switch to Changes and back: the text is kept, its edit history
//   is not. A tab shown again keeps its caret, not its scroll.
// - Only the shown tab is watched: a tab shown again is read again then, and asks if it changed under edits.
// - Last writer wins on ctrl+s: a save after the "changed on disk" notice overwrites that change.
// - Closing the whole File tab, or the app, drops unsaved edits: a notification says which.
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
// - Over 4 MB the node does not read a file: its refusal is shown. Replace across files is in Search.

import { notify, shared, watch, type Unwatch } from "@getorrery/app";
import {
  batch,
  Button,
  CH,
  Chip,
  clamp,
  cleanup,
  colour,
  computed,
  CW,
  desktop,
  DiffView,
  ds,
  effect,
  Editor,
  Empty,
  Field,
  keymap,
  MenuList,
  MenuRow,
  MenuRule,
  Modal,
  Muted,
  Notice,
  palette,
  signal,
  Tab,
  Tabs,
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
  parentOf,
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
import { caretText, closeIn, closeOthersIn, crumbs, cycle, dirtyOf, EMPTY, goBack, goForward, LARGE, openIn, titles, type Session } from "./session";
import { ASIDE_TITLE, BlamePanel, HistoryPanel, LocalPanel, Preview, type Aside, type PanelProps } from "./aside";
import { snapshot } from "./history";
import { isMarkdown, MD_LABEL, nextMd, type MdMode } from "./markdown";

type Mode = "file" | "changes";
type Option = "caseSensitive" | "wholeWord" | "regex";
type Caret = { line: number; column: number };

/** A tab not shown: what it held when it was left. */
interface Kept {
  doc: Doc | undefined;
  base: string;
  text: string;
  stale: boolean;
  committed: string | undefined;
  gone: boolean;
  mode: Mode;
  changes: number[];
  caret: Caret | undefined;
}

export default function File() {
  const target = computed(() => shared<Open>("open"));
  // A string, so the app sending what is shared anew (a new object, the same ask) opens nothing: a file asked again
  // carries a new `at`.
  const asked = computed(() => {
    const t = target();
    return t ? `${t.path}\0${t.root}\0${t.at ?? 0}\0${t.line ?? 0}` : "";
  });
  const session = signal<Session>(EMPTY);
  /** Each open file's folder, to show its path inside. */
  const roots = new Map<string, string>();
  /** The tabs not shown. */
  const kept = new Map<string, Kept>();
  /** The line to put the caret on once the shown file is in the Editor (from 0). */
  let pendingCaret: Caret | undefined;

  const path = computed(() => session().active);
  const root = () => roots.get(path() ?? "") ?? parentOf(path() ?? "");
  const nameOf = (p: string) => relative(roots.get(p) ?? parentOf(p), p);
  const name = () => nameOf(path() ?? "");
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
  const caret = signal<Caret | undefined>(undefined);
  /** Tabs to close that hold unsaved edits: the question asked. */
  const asking = signal<{ close: string[]; dirty: string[] } | null>(null);
  const recentShown = signal(false);
  /** A tab's menu (right click), where it was asked. */
  const tabMenu = signal<{ path: string; x: number; y: number } | null>(null);
  /** A Markdown file shown as its source, its preview, or both side by side. */
  const md = signal<MdMode>("source");
  /** The panel beside the text: blame, the file's commits, or its local history. */
  const aside = signal<Aside | null>(null);
  /** A version to write over the file: the question asked. */
  const restoring = signal<{ text: string; label: string } | null>(null);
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
  const dirty = (p: string) => {
    if (p === path()) return modified();
    const k = kept.get(p);
    return !!k && k.doc?.ok === true && isModified(k.text, k.base);
  };
  /** Over 2 MB: shown read only. */
  const large = computed(() => {
    const d = doc();
    return d?.ok === true && d.text.length > LARGE;
  });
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
      // A file with changes opens on them, unless a line was asked for; a reload keeps the form shown.
      if (opened) {
        mode.set(d.ok && was !== undefined && lf(d.text) !== was && !pendingCaret ? "changes" : "file");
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
    if (!p || doc()?.ok !== true || large()) return;
    const disk = toDisk(text(), base());
    const was = base();
    writing = disk;
    const r = await saveText(p, disk);
    writing = undefined;
    if (r.ok && disk !== was) keep(p, disk);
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

  /** A copy of what a save wrote, in local history; a copy that fails is said, the save stands. */
  function keep(p: string, disk: string) {
    void snapshot(roots.get(p) ?? parentOf(p), p, disk).then((r) => {
      if (!r.ok) notify(`${nameOf(p)} is saved, but no copy went to local history: ${r.why} ${r.fix}`);
    });
  }

  /** Write `version` over the file, after a copy of the tab's text went to local history: a restore loses nothing. */
  const restore = async (version: string) => {
    const p = path();
    if (!p || doc()?.ok !== true || large()) return;
    const kept = await snapshot(root(), p, toDisk(untracked(text), untracked(base)));
    if (!kept.ok && untracked(modified))
      return failed.set({ why: `Your edits could not be kept in local history first: ${kept.why}`, fix: "Save them, or copy them out, then restore again." });
    const disk = toDisk(version, untracked(base));
    writing = disk;
    const r = await saveText(p, disk);
    writing = undefined;
    if (path() !== p) return;
    if (!r.ok) return failed.set({ why: r.why, fix: r.fix });
    show({ ok: true, text: disk });
    void compare(p);
    notify(`Restored ${name()}`);
  };

  /** Save a tab, shown or not; false when it failed (the shown tab says why, another notifies it). */
  const saveOne = async (p: string): Promise<boolean> => {
    if (p === path()) {
      await save();
      return !untracked(failed) && !untracked(modified);
    }
    const k = kept.get(p);
    if (!k || k.doc?.ok !== true || !isModified(k.text, k.base)) return true;
    const disk = toDisk(k.text, k.base);
    const r = await saveText(p, disk);
    if (!r.ok) {
      notify(`${nameOf(p)}: ${r.why} ${r.fix}`);
      return false;
    }
    keep(p, disk);
    k.base = disk;
    k.stale = false;
    return true;
  };

  const saveAll = async () => {
    const list = dirtyOf(untracked(session).open, dirty);
    const ok = (await Promise.all(list.map(saveOne))).filter(Boolean).length;
    if (list.length > 1) notify(`Saved ${ok} of ${list.length} files`);
  };

  // ── Tabs ──────────────────────────────────────────────────────────────────

  /** Close `paths` as they are: no question. */
  const drop = (paths: string[]) => session.update((s) => paths.reduce(closeIn, s));
  /** Close `paths`; with unsaved edits in any, ask first. */
  const closeTabs = (paths: string[]) => {
    tabMenu.set(null);
    const d = paths.filter(dirty);
    if (d.length) asking.set({ close: paths, dirty: d });
    else drop(paths);
  };
  const closeOthers = (keep: string) => closeTabs(untracked(session).open.filter((p) => p !== keep));
  const answer = async (how: "save" | "drop" | "cancel") => {
    const a = untracked(asking);
    asking.set(null);
    if (!a || how === "cancel") return;
    if (how === "save") {
      const saved = await Promise.all(a.dirty.map(saveOne));
      // A file that did not save stays open, with why.
      return drop(a.close.filter((p) => !a.dirty.includes(p) || saved[a.dirty.indexOf(p)]));
    }
    drop(a.close);
  };

  effect(() => {
    if (!asked()) return;
    const t = untracked(target)!;
    roots.set(t.path, t.root);
    pendingCaret = t.line ? { line: t.line - 1, column: 0 } : undefined;
    // The file already shown: its caret moves; another: it is shown, then placed.
    if (untracked(path) === t.path && pendingCaret) placeCaret(pendingCaret);
    session.update((s) => openIn(s, t.path));
  });

  effect(() => {
    const p = path();
    if (!p) return;
    // Another file: its changes are placed on their first one again (the last file's scroll is past a shorter one's end).
    placed = false;
    ed = dv = undefined;
    const k = kept.get(p);
    if (k) {
      kept.delete(p);
      batch(() => {
        doc.set(k.doc);
        base.set(k.base);
        text.set(k.text);
        stale.set(k.stale);
        failed.set(undefined);
        committed.set(k.committed);
        gone.set(k.gone);
        mode.set(k.mode);
        bar.set(null);
        caret.set(k.caret);
      });
      changes = k.changes;
      pendingCaret ??= k.caret;
      // It may have changed while it was not watched.
      void changed(p);
    } else {
      batch(() => {
        doc.set(undefined);
        caret.set(undefined);
      });
      void load(p, true);
    }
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
      // Still a tab: what it holds is kept for when it is shown again.
      if (!untracked(session).open.includes(p)) return;
      kept.set(p, {
        doc: untracked(doc),
        base: untracked(base),
        text: untracked(text),
        stale: untracked(stale),
        committed: untracked(committed),
        gone: untracked(gone),
        mode: untracked(mode),
        changes,
        caret: untracked(caret),
      });
    });
  });

  cleanup(() => {
    const lost = dirtyOf(untracked(session).open, dirty);
    if (lost.length) notify(`Unsaved edits dropped: ${lost.map(nameOf).join(", ")}`);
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

  /** The caret at `c` once the Editor is there: asked again after its next layouts, as a focus is. */
  function placeCaret(c: Caret) {
    for (const ms of [0, 50, 200]) setTimeout(() => ed?.setSelections([{ anchor: c, head: c }]), ms);
  }

  // ── The panels beside the text ────────────────────────────────────────────

  const flipAside = (a: Aside) => {
    if (untracked(path)) aside.update((x) => (x === a ? null : a));
  };
  const answerRestore = (yes: boolean) => {
    const r = untracked(restoring);
    restoring.set(null);
    if (yes && r) void restore(r.text);
  };
  // Made once per panel and file, as the body is: a panel reads what it shows when it is made.
  const asideView = computed(() => {
    const a = aside();
    const p = path();
    if (!a || !p) return null;
    const props: PanelProps = {
      path: p,
      root: untracked(root),
      saved: base,
      now: () => lf(text()),
      dirty: modified,
      large,
      onClose: () => aside.set(null),
      onGoto: (line) => {
        if (showing() === "file") ed?.setSelections([{ anchor: { line: line - 1, column: 0 }, head: { line: line - 1, column: 0 } }]);
      },
      onRestore: (text, label) => restoring.set({ text, label }),
    };
    const Panel = a === "blame" ? BlamePanel : a === "history" ? HistoryPanel : LocalPanel;
    return (
      <View
        style={{
          flexDirection: "column",
          minWidth: 0,
          ...(a === "blame" ? { width: desktop ? 320 : 38 * CW, flexShrink: 0 } : { flexGrow: 1, flexBasis: 0 }),
          ...(desktop ? { borderLeftWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel } : {}),
        }}
      >
        <Panel {...props} />
      </View>
    );
  });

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
    if (untracked(tabMenu)) return tabMenu.set(null);
    if (untracked(recentShown)) return recentShown.set(false);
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
  const move = (to: (s: Session) => Session) => session.update(to);

  const key = (keys: string, run: () => void, when: "always" | "notEditing" = "always") => cleanup(keymap.bind(keys, run, { when }));
  key("ctrl+s", () => void save());
  key("ctrl+shift+s", () => void saveAll());
  // With ctrl, as the save: a bare r is typed into the Editor, which has the keys here.
  key("ctrl+r", () => {
    const p = path();
    if (p) void load(p);
  });
  key("ctrl+f", () => open("find"));
  key("ctrl+g", () => open("line"));
  key("ctrl+w", () => {
    const p = path();
    if (p) closeTabs([p]);
  });
  key("ctrl+alt+w", () => {
    const p = path();
    if (p) closeOthers(p);
  });
  key("ctrl+pagedown", () => move((s) => cycle(s, 1)));
  key("ctrl+pageup", () => move((s) => cycle(s, -1)));
  key("alt+left", () => move(goBack));
  key("alt+right", () => move(goForward));
  key("ctrl+e", () => recentShown.update((v) => !v));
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
  key("alt+p", () => isMarkdown(path() ?? "") && showing() === "file" && md.update(nextMd));
  key("alt+b", () => flipAside("blame"));
  key("alt+h", () => flipAside("history"));
  key("alt+l", () => flipAside("local"));
  effect(() => {
    if (!restoring()) return;
    cleanup(keymap.bind({ enter: () => answerRestore(true), escape: () => answerRestore(false) }, { when: "always" }));
  });
  // Not while a field has the keys: there the arrows are the text's.
  key("up", () => scrollBy(-1), "notEditing");
  key("down", () => scrollBy(1), "notEditing");
  key("pageup", () => scrollBy(-scroll.page), "notEditing");
  key("pagedown", () => scrollBy(scroll.page), "notEditing");
  // The question's keys, only while it is asked: enter would be the Editor's newline otherwise.
  effect(() => {
    if (!asking()) return;
    cleanup(keymap.bind({ enter: () => void answer("save"), "alt+d": () => void answer("drop"), escape: () => void answer("cancel") }, { when: "always" }));
  });

  // Made once per change, whoever reads it: nsh runs a child expression twice and mounts one of the two results,
  // and a ref kept from the other one (the Editor's, the DiffView's) answers nothing.
  const view = computed(body);
  return (
    <View style={{ flexGrow: 1, flexDirection: "column", ...(desktop ? { backgroundColor: ds.bg, fontFamily: ds.ui } : {}) }}>
      {tabStrip()}
      {view()}
      {asking() ? askModal() : null}
      {recentShown() ? recentModal() : null}
      {tabMenu() ? tabMenuDrawn() : null}
      {restoring() ? restoreModal() : null}
    </View>
  );

  function restoreModal() {
    const r = restoring()!;
    return (
      <Modal
        title={`Restore ${name()}?`}
        width={desktop ? 440 : 56}
        onClose={() => answerRestore(false)}
        footer={[<Button text="Cancel" kind="ghost" onPress={() => answerRestore(false)} />, <Button text="Restore" kind="primary" onPress={() => answerRestore(true)} />]}
      >
        <Text style={desktop ? { color: palette.d2 } : undefined}>
          {`The file is written with ${r.label}. What the tab holds now${modified() ? ", unsaved edits too," : ""} is kept in local history first.`}
        </Text>
        {desktop ? null : <Muted>enter restore · esc cancel</Muted>}
      </Modal>
    );
  }

  /** A field that takes the keys when it appears. nsh drops a focus asked for before its layout: asked again after. */
  function focused(r: any) {
    for (const ms of [0, 50, 200]) setTimeout(() => r?.focus?.(), ms);
  }

  // ── Tabs, the question, recent files ──────────────────────────────────────

  function tabStrip() {
    const s = session();
    if (!s.open.length) return null;
    const names = titles(s.open);
    return (
      <Tabs>
        {s.open.map((p) => (
          <View
            onContextMenu={(e: any) => tabMenu.set({ path: p, x: e?.pagePosition?.x ?? 0, y: e?.pagePosition?.y ?? 0 })}
            style={{ flexDirection: "row", flexShrink: 1, minWidth: 0 }}
          >
            <Tab
              title={`${names.get(p)}${dirty(p) ? " ●" : ""}`}
              glyph={desktop ? "file" : undefined}
              on={p === s.active}
              onPress={() => move((x) => openIn(x, p))}
              onClose={() => closeTabs([p])}
            />
          </View>
        ))}
      </Tabs>
    );
  }

  function tabMenuDrawn() {
    const m = tabMenu()!;
    const others = session().open.length > 1;
    return (
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={() => tabMenu.set(null)}>
        <MenuList width={desktop ? 200 : 28} style={{ position: "absolute", left: m.x, top: m.y }}>
          <MenuRow text="Save" icon="download" keys="ctrl+s" disabled={!dirty(m.path)} onPress={() => void saveOne(m.path).then(() => tabMenu.set(null))} />
          <MenuRule />
          <MenuRow text="Close" icon="x" keys="ctrl+w" onPress={() => closeTabs([m.path])} />
          <MenuRow text="Close others" keys="ctrl+alt+w" disabled={!others} onPress={() => closeOthers(m.path)} />
        </MenuList>
      </View>
    );
  }

  function askModal() {
    const a = asking()!;
    const one = a.dirty.length === 1;
    return (
      <Modal
        title={one ? `Save changes to ${baseName(a.dirty[0])}?` : `Save changes to ${a.dirty.length} files?`}
        width={desktop ? 440 : 56}
        onClose={() => void answer("cancel")}
        footer={[
          <Button text="Cancel" kind="ghost" onPress={() => void answer("cancel")} />,
          <Button text="Don't save" onPress={() => void answer("drop")} />,
          <Button text="Save" kind="primary" onPress={() => void answer("save")} />,
        ]}
      >
        <Text style={desktop ? { color: palette.d2 } : undefined}>
          {one ? "Your edits are lost if you close it without saving." : `Unsaved: ${a.dirty.map(nameOf).join(", ")}.`}
        </Text>
        {desktop ? null : <Muted>enter save · alt+d don't save · esc cancel</Muted>}
      </Modal>
    );
  }

  function recentModal() {
    const list = session().recent;
    const pick = (p: string) => {
      recentShown.set(false);
      move((s) => openIn(s, p));
    };
    return (
      <Modal title="Recent files" width={desktop ? 480 : 60} onClose={() => recentShown.set(false)}>
        {list.length ? (
          <MenuList width={desktop ? 440 : 56} style={desktop ? { boxShadow: "none", borderWidth: 0, backgroundColor: "transparent", padding: 0 } : undefined}>
            {list.map((p) => (
              <MenuRow text={nameOf(p)} icon="file" checked={p === session().active} onPress={() => pick(p)} />
            ))}
          </MenuList>
        ) : (
          <Empty text="No recent files" icon="file" body="Files you open here are listed, the last one first." />
        )}
      </Modal>
    );
  }

  // ── The rows under the header ─────────────────────────────────────────────

  /** The row under the header: its label, its field, what it says, then its keys flush right. */
  function row(label: string, width: number, field: any, says: any, keys: string) {
    if (desktop)
      return (
        <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, height: 36, gap: 8, paddingHorizontal: 10, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          <Text style={{ fontSize: 12, color: palette.d }}>{label}</Text>
          <View style={{ width: width * 9 }}>{field}</View>
          {says}
          <View style={{ flexGrow: 1 }} />
          <Text style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, fontSize: 11, fontFamily: ds.mono, color: palette.dd }}>{keys}</Text>
        </View>
      );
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
      <Text numberOfLines={1} style={clamp(1)}>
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
      <Text numberOfLines={1} style={{ ...clamp(1), color: tone(lineWhy() ? "er" : "d") }}>
        {lineWhy() || `of ${count()}`}
      </Text>,
      "enter go · esc close",
    );
  }

  function fileForm(t: Open) {
    // Made once per change, as the body is: the row's field is the one `field` holds.
    const rowShown = computed(() => (bar() === "find" ? findRow() : bar() === "line" ? lineRow() : null));
    // The Editor stays while the preview alone is shown, hidden and read only: its text and history are kept.
    const form = () => (isMarkdown(t.path) ? md() : "source");
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column" }}>
        {rowShown()}
        <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "row" }}>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", display: form() === "preview" ? "none" : "flex" }}>
        <Editor
          // Typed into at once: the tab has the keys when a file opens. nsh drops a focus asked for before the
          // editor is laid out, so it is asked again after the next layouts.
          autoFocus
          ref={(r: any) => {
            ed = r;
            focused(r);
            const c = pendingCaret;
            pendingCaret = undefined;
            if (c) placeCaret(c);
          }}
          style={{ flexGrow: 1 }}
          value={text()}
          readOnly={large() || form() === "preview"}
          language={plain() ? undefined : baseName(t.path)}
          onChange={({ value }: { value: string }) => text.set(value)}
          onFocus={() => (edFocused = true)}
          onBlur={() => (edFocused = false)}
          onSelectionChange={({ selections }: { selections?: { head: Caret }[] }) => caret.set(selections?.at(-1)?.head)}
          search={bar() === "find" && query() ? { query: query(), ...options() } : undefined}
          onSearchChange={({ result }: { result?: Found }) => found.set(result ?? { count: 0 })}
          softWrap
        />
        </View>
        {form() === "source" ? null : <Preview text={text} />}
        </View>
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
      <Text numberOfLines={1} style={clamp(1)}>
        <Text style={{ color: tone("d") }}>{`${s.hunks} ${s.hunks === 1 ? "change" : "changes"} · `}</Text>
        <Text style={{ color: tone("ok") }}>{`+${s.added}`}</Text>
        <Text style={{ color: tone("er") }}>{` -${s.deleted}`}</Text>
        <Text style={{ color: tone("d") }}>{` · change ${Math.min(at(), s.hunks - 1) + 1} of ${s.hunks}`}</Text>
      </Text>
    );
  }

  function hints(m: Mode, deleted: boolean): string {
    const why = plain() ? " · no syntax colours: a line is too long" : "";
    const tabs = " · ctrl+w close · ctrl+e recent · alt+←→ back/forward";
    const side = `${isMarkdown(path() ?? "") ? ` · alt+p ${MD_LABEL[nextMd(md())].toLowerCase()}` : ""} · alt+b blame · alt+h history · alt+l local history`;
    if (m === "file") return `${caretText(caret())}  ctrl+s save · ctrl+shift+s all · ctrl+f find · ctrl+g line${differs() ? " · f7 next change · f8 changes" : ""}${side}${tabs}${why}`;
    return `f7 next change · shift+f7 previous${deleted ? "" : " · f8 edit the file"} · ↑↓ pgup pgdn scroll · click ⋯ to show the lines · alt+h history · alt+l local history${why}`;
  }

  /** The breadcrumb: the folder, then each folder down to the file, the file in the ink. */
  function crumbLine(t: Open) {
    const parts = crumbs(t.root, t.path);
    if (!desktop) return <Text numberOfLines={1} style={clamp(1)}>{parts.join(" › ")}</Text>;
    return (
      <Text style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, fontSize: 12, color: palette.d }}>
        {parts.map((s, i) => (
          <Text style={{ color: i === parts.length - 1 ? palette.ink : palette.d }}>{i ? ` › ${s}` : s}</Text>
        ))}
      </Text>
    );
  }

  /** A change on disk under unsaved edits: which to keep. */
  function staleNotice(n: string) {
    return (
      <View style={{ flexDirection: "column", flexShrink: 0, gap: desktop ? 6 : 0, padding: desktop ? 8 : 0 }}>
        <Notice kind="at" text={`${n} changed on disk while you edited it: keep yours (saves over it, ctrl+s) or use the disk's (drops your edits, ctrl+r)`} />
        <View style={{ flexDirection: "row", gap: desktop ? 8 : CW }}>
          <Button text="Keep mine" kind="primary" size="sm" onPress={() => void save()} />
          <Button text="Use the disk's" size="sm" onPress={() => void load(path()!)} />
        </View>
      </View>
    );
  }

  // Reads the file's `path` and `root`, `doc`, `gone` and `mode` only: typing, saving, the rows and the notices
  // redraw their own expressions, never the Editor. Not `target` itself: it is a new object each time the app's
  // state is sent, and an Editor made again loses its caret and its history (and the rows would run the old one).
  function body() {
    const file = path();
    if (!file)
      return desktop ? (
        <View style={{ flexGrow: 1, justifyContent: "center" }}>
          <Empty text="No file open" icon="file" body="Pick a file in Files, beside an agent, to edit it here. ctrl+e lists the recent ones." />
        </View>
      ) : (
        <Text>Pick a file in Files, beside an agent, to edit it here. ctrl+e lists the recent ones.</Text>
      );
    const t: Open = { path: file, root: untracked(root) };
    const n = relative(t.root, t.path);
    const d = doc();
    if (!d) return desktop ? <Text style={{ padding: 16, color: palette.d }}>{`Reading ${n}…`}</Text> : <Text>{`Reading ${n}…`}</Text>;
    const deleted = gone();
    if (!d.ok && !deleted)
      return (
        <View style={{ padding: desktop ? 12 : 0, gap: desktop ? 8 : 0, alignItems: "flex-start" }}>
          <Notice kind="er" text={`${n}: ${d.why}`} />
          <Text style={desktop ? { color: palette.d2 } : undefined}>{d.fix}</Text>
          <Button text="Close" onPress={() => closeTabs([file])} />
        </View>
      );
    const m: Mode = deleted ? "changes" : mode();
    const header = (
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, height: desktop ? 28 : CH, gap: desktop ? 8 : 0, paddingHorizontal: desktop ? 12 : 0, ...(desktop ? { borderBottomWidth: 1, borderColor: ds.hair } : {}) }}>
        {crumbLine(t)}
        {deleted ? <Text style={{ color: tone("er") }}>{" · deleted  "}</Text> : null}
        {/* The two forms, while there is something to compare with. */}
        {!deleted && (m === "changes" || differs()) ? (
          <View style={{ flexDirection: "row" }}>
            <Text>{"  "}</Text>
            <Toggle options={["Changes", "File"]} value={m === "changes" ? "Changes" : "File"} onChange={(v) => setMode(v === "Changes" ? "changes" : "file")} />
            <Text>{"  "}</Text>
          </View>
        ) : null}
        {m === "file" && modified() ? <Text style={{ color: tone("at") }}>{desktop ? "modified" : "· modified"}</Text> : null}
        {m === "changes" ? counts() : null}
        {desktop ? <View style={{ flexGrow: 1 }} /> : null}
        {desktop && m === "file" ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{caretText(caret())}</Text> : null}
        {/* The terminal has these on keys (the hint line): its header has no room. */}
        {desktop && m === "file" && isMarkdown(file) ? (
          <Toggle options={Object.values(MD_LABEL)} value={MD_LABEL[md()]} onChange={(v) => md.set((Object.keys(MD_LABEL) as MdMode[]).find((k) => MD_LABEL[k] === v) ?? "source")} />
        ) : null}
        {desktop
          ? (Object.keys(ASIDE_TITLE) as Aside[]).map((a) => <Chip text={ASIDE_TITLE[a]} on={aside() === a} onPress={() => flipAside(a)} />)
          : null}
      </View>
    );
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column" }}>
        {header}
        {large() ? <Notice kind="info" text={`${n} is over 2 MB: it opens read only. Edit it with another program.`} /> : null}
        {stale() ? staleNotice(n) : null}
        {failed() ? <Notice kind="er" text={`${failed()!.why} ${failed()!.fix}`} /> : null}
        <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "row" }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
            {m === "file" ? fileForm(t) : changesForm(t, d.ok ? lf(untracked(text)) : "")}
          </View>
          {asideView()}
        </View>
        {desktop ? null : <Muted numberOfLines={1}>{hints(m, deleted)}</Muted>}
      </View>
    );
  }
}
