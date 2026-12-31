// The Files pane (`[pane.editor]`, decision 0184), one a tab: the files picked in the Files tree (or sent with
// `run("open-file", [path, root, line])`), each an item of the pane, whose strip the app draws (its file icon, its
// name, the unsaved dot this view sets with `updateItem`). One running copy per pane keeps every open file's text,
// place and unsaved edits in memory while the pane lives, and drops a file's when its item goes. The shown one is in
// one of two forms, switched with f8 or a click on `Changes  File` in its header. Above the text, its breadcrumb (the folder down to the file) and the caret's place.
//
// - File: edited in nsh's Editor, highlighted from its name. ctrl+s saves it, ctrl+shift+s saves every tab, with the
//   line endings and final newline each was read with; ctrl+r reads it again and drops unsaved edits. ctrl+f opens
//   a row to find (enter or f3 next, shift+enter or shift+f3 previous; Aa, word and .* are clicked, or alt+c, alt+w,
//   alt+r), ctrl+g a row to go to a line; esc closes either. f7 and shift+f7 go to the next and the previous changed line.
// - Changes: what differs from the last commit, in nsh's DiffView (unified): removed rows red with −, added rows
//   green with +, unchanged lines between two changes folded. f7 and shift+f7 go from change to change, around the
//   ends. A file with changes opens here (a Markdown file on its preview); a file git says is deleted shows here only.
// - Items: ctrl+w closes the shown one, ctrl+alt+w the others; one with unsaved edits is asked about by the app
//   first, in its own dialog. ctrl+pagedown / ctrl+pageup go to the next and previous file,
//   alt+← and alt+→ back and forward through what was shown (the desktop's own Back / Forward, over file tabs and
//   sessions alike, is alt+shift+← and alt+shift+→), ctrl+e lists the recent files.
// - Beside the text (`aside.tsx`, read only): a Markdown file's preview (alt+p: source, preview, both), Blame
//   (alt+b), History (alt+h) and Local history (alt+l); on the desktop, the header's toggle and chips. Restoring a
//   version asks first, and keeps the tab's text (unsaved edits too) in local history before it writes.
// - A comment for the session's agent (`comment.tsx`): on the desktop, press the + beside a line number and drag over
//   lines, or select text in the preview and press Comment at it; alt+m comments on the caret's line or the selected
//   lines (the preview's selection while it shows). The app's box takes the words and keeps them as a thread.
//
// A change on disk reads again by itself while nothing is edited; with edits it is never read over them: a notice
// asks which to keep (Keep mine saves over it, Use the disk's reloads). A binary file, or one the node will not read,
// shows why instead; a text over 2 MB opens read only, with a notice.
//
// A file a viewer draws (Tables, for a CSV) is an item here all the same: the app shows the viewer in this view's place
// (`desk.pane().drawnBy`), and Text, in the file strip, shows it here, where it was left.
//
// On the desktop an image (png, jpg, jpeg, gif, webp, svg) shows as itself, fitted and never drawn larger than its
// pixels, with its pixel and file size in the header; no editor. Autosave (`[extensions.files] autosave`): off, focus
// (the text or its tab loses the focus) or delay (a second after the last edit); quiet when it works.
//
// Limits:
// - ctrl+pagedown (or alt+←→, ctrl+e) onto a file a viewer draws asks for its text once: the app says who draws it
//   only after. That text is dropped.
// - No undo across a reload, a switch of tab, nor a switch to Changes and back: the text is kept, its edit history
//   is not.
// - A file shown again (its tab, alt+←→, ctrl+e, f8 back to File, a reload) opens where it was left: scroll and
//   selections, and a Markdown preview's scroll, kept in memory for the last 200 files (`viewstate.ts`); a line
//   handed over wins (the preview then opens at its top). Not kept: the place a tab is closed at, anything after the
//   app closes. The Editor and the preview may draw the file's top for a frame first, and a scroll in the preview's
//   first 200 ms is put back: nsh takes a scroll only once a view is laid out. The preview's place is in points: an
//   edit made elsewhere above it, or a narrower tab, leaves it on other text.
// - Only the shown tab is watched: a tab shown again is read again then, and asks if it changed under edits.
// - Last writer wins on ctrl+s: a save after the "changed on disk" notice overwrites that change.
// - Closing the whole Files pane, or the app, drops unsaved edits: a notification says which.
// - An app from before the tabs API (no `desk.openItem`) opens no file: a notice says to update it.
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
// - An image over 5 MiB is not shown: its size and why. A remote image comes whole over the relay or SSH. Its size
//   is in points: on a screen scaled over 100% a small image is drawn at its pixel count in points, not upscaled
//   beyond that. A terminal shows an image as a binary file.
// - Autosave never writes a file read lossy (not UTF-8), over 2 MB, or changed on disk since it was read (the tab
//   asks which to keep, as for any change on disk), and reads the file once before each write to know. Each autosave
//   is a local history copy (30 kept). The setting is read when the view starts: reload it after changing it. A
//   window losing the focus saves only when nsh tells the text it lost it; closing the File tab or the app drops
//   edits a pending delay had not saved yet.

import { agents, command, desk, notify, settings, watch, type Unwatch } from "@getorrery/app";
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
  focusRing,
  Image,
  keymap,
  MenuList,
  MenuRow,
  Modal,
  Muted,
  Notice,
  palette,
  signal,
  Text,
  Toggle,
  tone,
  untracked,
  View,
  ViewBar,
} from "@getorrery/app/ui";
// By namespace: `ThreadsLost` is not in an older app's kit (`threads` in ./review).
import * as kit from "@getorrery/app/ui";
import {
  baseName,
  cannotShow,
  EDITOR,
  foundText,
  isDeleted,
  isImage,
  isModified,
  lf,
  hasLongLine,
  inside,
  lineAt,
  loadChangedLines,
  loadCommitted,
  loadFile,
  loadImage,
  nextChange,
  openInPane,
  openOf,
  ownerOf,
  parentOf,
  readChange,
  relative,
  revealPath,
  samePath,
  saveText,
  serialByKey,
  sizeText,
  toDisk,
  type Doc,
  type Form,
  type Found,
  type Open,
  type Problem,
} from "./files";
import { PANE_SAVE } from "./actions";
import { caretText, closeIn, crumbs, cycle, dirtyOf, EMPTY, goBack, goForward, LARGE, openIn, type Session } from "./session";
import { ASIDE_TITLE, BlamePanel, HistoryPanel, LocalPanel, Preview, type Aside, type PanelProps } from "./aside";
import { snapshot } from "./history";
import { isMarkdown, MD_LABEL, nextMd, openingForm, type MdMode } from "./markdown";
import { autosaveOf, autosaver, mayAutosave } from "./autosave";
// `commenting`: the comment dialog's question, named apart from the other questions here.
import { isJson, jsonKeyDecorations } from "./syntax";
import { ask, askPicked, asking as commenting, CommentDialog, decorationsOf, picked, PlusColumn, Reading, reading } from "./comment";
import { openOn, selectedLines, session as sessionFor, spotsIn, threadFile, threads, threadsAt } from "./review";
import { fitted, remember, type ViewState } from "./viewstate";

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
  /** This view's pane (decision 0184): its items are the open files, the one it shows is the file shown here. */
  const me = () => desk.pane();
  const target = computed<Open | undefined>(() => {
    const p = me();
    const it = p?.items.find((i) => i.id === p.item);
    return it ? openOf(it) : undefined;
  });
  /** The pane's item that holds `path`. */
  const itemOf = (path: string) => untracked(me)?.items.find((i) => openOf(i).path === path)?.id;
  // A string, so the app sending what is shared anew (a new object, the same ask) opens nothing: a file asked again
  // carries a new `at`.
  const asked = computed(() => {
    const t = target();
    return t ? `${t.path}\0${t.root}\0${t.at ?? 0}\0${t.line ?? 0}\0${t.form ?? ""}` : "";
  });
  /** How an agent asked the file to be shown (`files.show-*`): applied once the file is read, or at once when it is shown. */
  let pendingForm: Form | undefined;
  const session = signal<Session>(EMPTY);
  /** Each open file's folder, to show its path inside. */
  const roots = new Map<string, string>();
  /** The tabs not shown. */
  const kept = new Map<string, Kept>();
  /** The line to put the caret on once the shown file is in the Editor (from 0): it wins over `views`. */
  let pendingCaret: Caret | undefined;
  /** Where each file was left in the Editor (`viewstate.ts`): back there when it shows again. */
  const views = new Map<string, ViewState>();
  /** The shown Markdown file's preview: how far down it is (its `Preview` says each scroll). */
  let previewAt: { path: string; y: number } | undefined;

  const path = computed(() => session().active);
  /** A viewer (`[opens]`, decision 0212) draws the file shown, in this view's place: it is neither read nor watched here. */
  const drawn = computed(() => !!me()?.drawnBy);
  /** `p` is the file in the Editor; any other's text, a viewer's file too, is in `kept`. */
  const inEditor = (p: string) => p === path() && !drawn();
  /** Bumped when a file's folder is found late (below): the shown file's crumb and comments follow. */
  const rootsFound = signal(0);
  const root = () => (rootsFound(), roots.get(path() ?? "") || parentOf(path() ?? ""));
  const nameOf = (p: string) => relative(roots.get(p) || parentOf(p), p);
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
  const recentShown = signal(false);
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
    if (inEditor(p)) return modified();
    const k = kept.get(p);
    return !!k && k.doc?.ok === true && isModified(k.text, k.base);
  };
  // The files with unsaved edits: each one's item wears the pane strip's unsaved dot; sent when it changes only.
  const unsaved = computed(() => dirtyOf(session().open, dirty).join("\0"));
  let marked: string[] = [];
  effect(() => {
    const u = unsaved();
    const now = u ? u.split("\0") : [];
    const was = marked;
    marked = now;
    untracked(() => {
      const mark = (p: string, dirty: boolean) => {
        const id = itemOf(p);
        if (id !== undefined) void desk.self.updateItem(id, { dirty });
      };
      for (const p of now) if (!was.includes(p)) mark(p, true);
      for (const p of was) if (!now.includes(p)) mark(p, false);
    });
  });
  /** Over 2 MB: shown read only. */
  const large = computed(() => {
    const d = doc();
    return d?.ok === true && d.text.length > LARGE;
  });
  /** Not UTF-8: shown read only, so a save never re-encodes it. */
  const lossy = computed(() => {
    const d = doc();
    return d?.ok === true && !!d.lossy;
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

  /**
   * Remember where the shown Editor is (its scroll and selections) before it goes: another file, a reload, Changes.
   * The Editor tells its scroll only when asked; one that does not answer soon holds nothing up, its caret is kept.
   */
  const keepView = async () => {
    const p = untracked(path);
    const e = ed;
    if (!p || !e) return;
    let got: any;
    // Never throws: a file's open waits on this, and an Editor that is gone or cannot answer must not hold it back.
    try {
      got = await Promise.race([Promise.all([e.scrollOffset(), e.selections()]), new Promise((r) => setTimeout(r, 150))]);
    } catch (err) {
      console.warn(`files: the editor's place was not read: ${err}`);
    }
    const c = untracked(caret);
    // Known without asking: the preview says each scroll.
    const preview = previewAt?.path === p ? previewAt.y : views.get(p)?.preview;
    remember(views, p, got ? { scroll: got[0], selections: got[1], preview } : { selections: c ? [{ anchor: c, head: c }] : undefined, preview });
  };

  /** The Editor `e`, just made for `p`, back where `p` was left: its selections (clamped to the text now), then its scroll. */
  function restoreView(e: any, p: string) {
    const v = views.get(p);
    if (!v) return;
    const sel = v.selections?.length ? fitted(v.selections, lf(untracked(text))) : undefined;
    if (sel) e.setSelections(sel);
    if (!v.scroll) return;
    // After the selection's own reveal, and again after the next layouts: an offset past rows not laid out is cut short.
    e.setScrollOffset(v.scroll);
    for (const ms of [50, 200]) setTimeout(() => ed === e && e.setScrollOffset(v.scroll), ms);
  }

  /** What git knows of the file: its committed text, and where it differs as it is saved. */
  const compare = async (p: string) => {
    const [was, lines] = await Promise.all([loadCommitted(p), loadChangedLines(p)]);
    if (path() !== p) return;
    committed.set(was);
    changes = lines;
  };

  const load = async (p: string, opened = false, tries = 0): Promise<void> => {
    // An image is shown, never compared nor edited (the desktop: a terminal shows why it cannot).
    const img = desktop && isImage(p);
    if (img) {
      committed.set(undefined);
      changes = [];
    }
    const [d] = await Promise.all([img ? loadImage(p) : loadFile(p), img ? undefined : compare(p)]);
    if (!inEditor(p)) return; // a file picked meanwhile wins, and a viewer's is not held here
    // A pane restored while the node restarts (after an update) reads too early: try again, up to 5 times.
    if (!d.ok && /not connected/.test(d.why) && tries < 5) {
      await new Promise((r) => setTimeout(r, 2000));
      return inEditor(p) ? load(p, opened, tries + 1) : undefined;
    }
    const was = untracked(committed);
    const deleted = !d.ok && was !== undefined && (await isDeleted(p));
    // Read again (ctrl+r, Use the disk's): the Editor is made anew, where it was.
    if (!opened) await keepView();
    if (!inEditor(p)) return;
    batch(() => {
      gone.set(deleted);
      show(d);
      // A Markdown file opens on its preview, another file with changes on them, a line asked for on the text; a
      // reload keeps the form shown.
      if (opened) {
        const form = openingForm(p, d.ok && was !== undefined && lf(d.text) !== was, !!pendingCaret);
        mode.set(form === "changes" ? "changes" : "file");
        if (isMarkdown(p)) md.set(form === "preview" ? "preview" : "source");
        bar.set(null);
        at.set(0);
        const asked = pendingForm;
        pendingForm = undefined;
        if (asked === "changes" && d.ok && was !== undefined) mode.set("changes");
        else if (asked === "preview" && isMarkdown(p)) (mode.set("file"), md.set("preview"));
        else if (asked === "blame" || asked === "history") aside.set(asked);
      }
    });
  };

  const changed = serialByKey(async (p) => {
    if (desktop && isImage(p)) return load(p);
    void compare(p);
    if (doc()?.ok !== true) return load(p);
    const r = await readChange(p, () => ({ base: base(), text: text(), writing }));
    if (path() !== p || r === "same") return;
    if (r === "stale") return stale.set(true);
    await keepView();
    if (path() === p) show(r);
  });

  /** `quiet`: an autosave, which says nothing when it worked. */
  const save = async (quiet = false) => {
    const p = path();
    const d = doc();
    if (!p || d?.ok !== true || d.image || large() || lossy()) return;
    saver.cancel(p);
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
    if (!quiet) notify(`Saved ${name()}`);
  };

  // ── Autosave: `[extensions.files] autosave` (off, focus, delay) ───────────

  /**
   * Save `p` by itself, when `mayAutosave` lets it and the disk still holds what was read: a change made there
   * meanwhile is never written over (the shown tab says so, as for a change seen by its watch).
   */
  const autoSave = async (p: string) => {
    if (untracked(() => inEditor(p))) {
      const d = untracked(doc);
      const ok = d?.ok === true;
      if (!mayAutosave({ ok, lossy: untracked(lossy), large: untracked(large), image: ok && !!d.image, stale: untracked(stale), modified: untracked(modified) })) return;
      const r = await readChange(p, () => ({ base: base(), text: text(), writing }));
      if (untracked(path) !== p) return;
      if (r === "stale") return stale.set(true);
      if (r === "same") await save(true);
      return;
    }
    const k = kept.get(p);
    const d = k?.doc;
    const ok = d?.ok === true;
    if (!k || !mayAutosave({ ok, lossy: ok && !!d.lossy, large: ok && d.text.length > LARGE, image: ok && !!d.image, stale: k.stale, modified: isModified(k.text, k.base) })) return;
    const now = await loadFile(p);
    if (!now.ok || now.text !== k.base) return void (k.stale = true);
    await saveOne(p);
  };
  // Read when it is asked: the settings come with the view's first answer from the app.
  const saver = autosaver(() => autosaveOf(untracked(settings).autosave), (p) => void autoSave(p));
  cleanup(saver.stop);

  /** A copy of what a save wrote, in local history; a copy that fails is said, the save stands. */
  function keep(p: string, disk: string) {
    void snapshot(roots.get(p) || parentOf(p), p, disk).then((r) => {
      if (!r.ok) notify(`${nameOf(p)} is saved, but no copy went to local history: ${r.why} ${r.fix}`);
    });
  }

  /** Write `version` over the file, after a copy of the tab's text went to local history: a restore loses nothing. */
  const restore = async (version: string) => {
    const p = path();
    if (!p || doc()?.ok !== true || large() || lossy()) return;
    const kept = await snapshot(root(), p, toDisk(untracked(text), untracked(base)));
    if (!kept.ok && untracked(modified))
      return failed.set({ why: `Your edits could not be kept in local history first: ${kept.why}`, fix: "Save them, or copy them out, then restore again." });
    const disk = toDisk(version, untracked(base));
    writing = disk;
    const r = await saveText(p, disk);
    writing = undefined;
    if (path() !== p) return;
    if (!r.ok) return failed.set({ why: r.why, fix: r.fix });
    await keepView();
    if (path() !== p) return;
    show({ ok: true, text: disk });
    void compare(p);
    notify(`Restored ${name()}`);
  };

  /** Save a tab, shown or not; false when it failed (the shown tab says why, another notifies it). */
  const saveOne = async (p: string): Promise<boolean> => {
    if (inEditor(p)) {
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

  /** Another Files pane with unsaved edits of `p`, as the person finds it: each pane holds its own text of a file. */
  const unsavedElsewhere = (p: string) =>
    untracked(() => {
      const pane = desk.findPanes({ kind: EDITOR }).find((q) => q.id !== me()?.id && q.items.some((i) => i.dirty && samePath(openOf(i).path, p)));
      if (!pane) return undefined;
      const folder = desk.folderOf(pane.id)?.name;
      return `the tab "${desk.tabOf(pane.id)?.title ?? pane.title}"${folder ? ` of the folder ${folder}` : ""}`;
    });

  // `files.save` (views/actions.ts) asks this pane to write a file's text: only the pane holds it. The guards are the
  // autosave's: never a file read lossy, too large or an image, nor one changed on disk since it was read. With nothing
  // to save here, edits held by another pane are said: `saved: false` would read as none.
  cleanup(
    command<{ path: string }, { path: string; saved: boolean }>(PANE_SAVE, async ({ path: p }) => {
      const where = untracked(() => dirty(p)) ? undefined : unsavedElsewhere(p);
      if (where) throw new Error(`The unsaved edits of ${nameOf(p)} are in the Files pane of ${where}: nothing was written. Show that tab and press ctrl+s in the file.`);
      const shown = untracked(() => inEditor(p));
      const k = shown ? undefined : kept.get(p);
      const d = shown ? untracked(doc) : k?.doc;
      // Not read here (a viewer draws it, or it was never in front): nothing is unsaved.
      if (!d && itemOf(p) !== undefined) return { path: p, saved: false };
      if (!d) throw new Error(`This pane does not hold ${nameOf(p)}. Open it with files.open, then save it.`);
      if (d.ok !== true) throw new Error(`${nameOf(p)} could not be read, so there is nothing to save. Open it again with files.open.`);
      if (d.image || d.lossy || d.text.length > LARGE)
        throw new Error(`${nameOf(p)} is shown read only (an image, not UTF-8, or over 2 MB): saving would change its bytes. Edit it in the session's terminal.`);
      if (!(shown ? untracked(modified) : isModified(k!.text, k!.base))) return { path: p, saved: false };
      const changedOnDisk = shown
        ? (await readChange(p, () => ({ base: base(), text: text(), writing }))) === "stale"
        : await loadFile(p).then((n) => !n.ok || n.text !== k!.base);
      if (changedOnDisk) {
        if (shown) stale.set(true);
        else k!.stale = true;
        throw new Error(`${nameOf(p)} changed on disk since it was read: nothing was written. Pick which version to keep in its Files tab (or press ctrl+r there), then save again.`);
      }
      if (!(await saveOne(p))) {
        const f = shown ? untracked(failed) : undefined;
        throw new Error(f ? `${f.why} ${f.fix}` : `${nameOf(p)} was not saved: see the notice in Orrery, then run it again.`);
      }
      return { path: p, saved: true };
    }),
  );

  // ── The pane's items: the app draws their strip, closes them (asking first for unsaved edits) and saves them ──

  /** Close the items of `paths`; the app asks first for one with unsaved edits, and its answer stands. */
  const closeFiles = (paths: string[]) => {
    const pane = untracked(me);
    if (!pane) return;
    for (const p of paths) {
      const id = itemOf(p);
      if (id !== undefined) void desk.closeItem(pane.id, id);
    }
  };
  // An item gone from the pane (closed in its strip, or the pane's tab closed): its file's text and place go too.
  effect(() => {
    const pane = me();
    if (!pane) return;
    const open = new Set(pane.items.map((i) => openOf(i).path));
    const shown = untracked(target)?.path;
    untracked(() => {
      const gone = session().open.filter((p) => !open.has(p));
      if (!gone.length) return;
      for (const p of gone) kept.delete(p);
      // The file the app shows next stays shown, not the neighbour this list would pick.
      session.update((s) => {
        const n = gone.reduce(closeIn, s);
        return shown && n.open.includes(shown) ? { ...n, active: shown } : n;
      });
    });
  });
  /** The file shown here, shown in the pane's strip too; one back or forward reopened (no item any more) is opened again. */
  function syncShown() {
    const p = untracked(path);
    const pane = untracked(me);
    if (!p || !pane) return;
    const id = itemOf(p);
    if (id === undefined) return void openInPane(p, roots.get(p));
    if (pane.item !== id) void desk.showItem(pane.id, id);
  }

  /** The folder that holds `p` of a session in this tab, running or not (nothing runs after a restart), else of a running one. */
  const folderOf = (p: string) => {
    const tab = me()?.tab;
    const beside = tab === undefined ? [] : desk.panes(tab).flatMap((x) => desk.sessionOf(x.id) ?? []);
    return ownerOf(p, beside.map((s) => ({ cwd: s.dir, state: "" })))?.cwd ?? ownerOf(p, agents())?.cwd;
  };
  // A tab restored after a restart is opened before the sessions are known, so with no folder that holds it: once a
  // session's folder does, that is its folder (its crumb, its comments' session).
  effect(() => {
    // Read here too: with no file yet the loop reads nothing, and the effect would never run again.
    void [agents(), me(), desk.panes(), desk.sessions()];
    let found = false;
    for (const [p, r] of roots) {
      const own = r && inside(r, p) ? undefined : folderOf(p);
      if (own) (roots.set(p, own), (found = true));
    }
    if (found) untracked(() => rootsFound.update((n) => n + 1));
  });

  effect(() => {
    if (!asked()) return;
    const t = untracked(target)!;
    // Sessions already known when the tab is restored: the effect above will not run again for it.
    roots.set(t.path, t.root && inside(t.root, t.path) ? t.root : (untracked(() => folderOf(t.path)) ?? t.root));
    pendingCaret = t.line ? { line: t.line - 1, column: 0 } : undefined;
    pendingForm = t.form;
    // The file already shown: its caret moves; another: it is shown, then placed.
    if (untracked(path) === t.path && pendingCaret) placeCaret(pendingCaret);
    if (untracked(path) === t.path && t.form) {
      pendingForm = undefined;
      showForm(t.form);
    }
    void keepView().then(() => session.update((s) => openIn(s, t.path)));
  });

  /** The file whose text is up here. */
  let up: string | undefined;
  /** A viewer drew the item in front when the effect last ran. */
  let viewed = false;
  effect(() => {
    const p = path();
    const byViewer = drawn();
    // To a viewer's file or from one, `drawn` changes before `path`, which waits for the place left (`asked`): the file
    // `path` still names is not to be read here for that moment.
    if ((byViewer || viewed) && untracked(target)?.path !== p) return void (viewed = true);
    viewed = byViewer;
    if (byViewer) {
      const same = up === p;
      up = undefined;
      // Its place is read off the Editor before that goes; another file's was, on the way here.
      const place = same ? keepView() : undefined;
      ed = dv = undefined;
      // Cleared, so the file left is not shown for the next one; what it held is in `kept`.
      if (!place) return doc.set(undefined);
      return void place.then(() => untracked(() => path() === p && drawn()) && doc.set(undefined));
    }
    up = p;
    if (!p) return;
    // Another file: its changes are placed on their first one again (the last file's scroll is past a shorter one's end).
    placed = false;
    ed = dv = undefined;
    const k = kept.get(p);
    if (k) {
      kept.delete(p);
      batch(() => {
        // A new object: the Editor is made again, although a viewer had this file for a moment only.
        doc.set(k.doc && { ...k.doc });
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
      // Still a tab: what it holds is kept for when it is shown again. One not read yet holds nothing: it opens anew
      // then, not in the form the file before it had.
      if (!untracked(session).open.includes(p) || !untracked(doc)) return;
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
      saver.left(p);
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
    // File shows again where it was left.
    void keepView().then(() => {
      if (untracked(mode) === m) return;
      ed = dv = undefined;
      placed = false;
      batch(() => {
        bar.set(null);
        at.set(0);
        mode.set(m);
      });
    });
  };

  /** An agent's `files.show-*` for the file shown: its changes, its preview, or the blame or history panel. */
  function showForm(f: Form) {
    if (f === "changes") return setMode("changes");
    if (f === "preview") {
      if (!isMarkdown(untracked(path) ?? "")) return;
      if (untracked(mode) !== "file") setMode("file");
      return md.set("preview");
    }
    aside.set(f);
  }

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
  // The shown file's place is kept first: the Editor goes with the switch.
  const move = (to: (s: Session) => Session) =>
    void keepView().then(() => {
      session.update(to);
      syncShown();
    });

  /** alt+m: a comment on the preview's selection while the preview shows, else on the caret's line or the selected lines. */
  const commentKey = async () => {
    const p = path();
    if (!p || showing() !== "file" || untracked(doc)?.ok !== true || untracked(commenting)) return;
    const form = isMarkdown(p) ? untracked(md) : "source";
    if (form !== "source" && untracked(picked)?.path === p && askPicked(untracked(text))) return;
    if (form === "preview") return notify("Select text in the preview, then press Comment at it or alt+m.");
    const s = (await ed?.selections())?.at(-1);
    if (!s) return;
    // Under the caret, as the Editor says where it is.
    const box = (await ed.rangeBounds({ start: s.head, end: s.head }))?.[0]?.pageBounds;
    ask({ path: p, root: untracked(root), ...selectedLines(s) }, untracked(text), box && { x: box.origin.x, y: box.origin.y + box.size.height });
  };
  /** The shown file's threads where they stand now: looked for at a save, and as the pointer comes over the + column. */
  const over = signal(0);
  /** The shown file as threads name it: asked of git once the session has a thread. */
  const named = signal<{ path: string; file: string } | undefined>(undefined);
  effect(() => {
    const p = path();
    if (!p || named()?.path === p) return;
    const a = { path: p, root: root() };
    if (threadsAt(a).length) void threadFile(a).then((file) => p === untracked(path) && named.set({ path: p, file }));
  });
  const mine = computed(() => {
    const p = path();
    const n = named();
    return p && n?.path === p ? openOn(threadsAt({ path: p, root: root() }), n.file) : [];
  });
  const spots = computed(() => {
    base();
    over();
    return mine().length && doc()?.ok ? spotsIn(mine(), named()!.file, () => untracked(text)) : [];
  });
  const size = signal({ width: 0, height: 0 });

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
    if (p) closeFiles([p]);
  });
  key("ctrl+alt+w", () => {
    const p = path();
    if (p) closeFiles(untracked(session).open.filter((x) => x !== p));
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
  key("alt+m", () => void commentKey());
  effect(() => {
    if (!restoring()) return;
    cleanup(keymap.bind({ enter: () => answerRestore(true), escape: () => answerRestore(false) }, { when: "always" }));
  });
  // Not while a field has the keys: there the arrows are the text's.
  key("up", () => scrollBy(-1), "notEditing");
  key("down", () => scrollBy(1), "notEditing");
  key("pageup", () => scrollBy(-scroll.page), "notEditing");
  key("pagedown", () => scrollBy(scroll.page), "notEditing");

  // Made once per change, whoever reads it: nsh runs a child expression twice and mounts one of the two results,
  // and a ref kept from the other one (the Editor's, the DiffView's) answers nothing.
  const view = computed(body);
  return (
    <View onLayout={(e: { bounds?: { size?: { width: number; height: number } } }) => e?.bounds?.size && size.set(e.bounds.size)} style={{ flexGrow: 1, flexDirection: "column", ...(desktop ? { backgroundColor: ds.bg, fontFamily: ds.ui } : {}) }}>
      {view()}
      {reading() && reading()!.path === path() ? <Reading path={path()!} root={root()} spots={spots} size={size} /> : null}
      {recentShown() ? recentModal() : null}
      {restoring() ? restoreModal() : null}
      {commenting() ? <CommentDialog /> : null}
    </View>
  );

  function restoreModal() {
    const r = restoring()!;
    return (
      <Modal
        title={`Restore ${name()}?`}
        size="sm"
        width={56}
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

  // ── Recent files ──────────────────────────────────────────────────────────

  function recentModal() {
    const list = session().recent;
    const pick = (p: string) => {
      recentShown.set(false);
      move((s) => openIn(s, p));
    };
    return (
      <Modal title="Recent files" size="sm" width={60} onClose={() => recentShown.set(false)}>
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
        <ViewBar style={{ gap: 8, paddingHorizontal: 10, backgroundColor: ds.panel }}>
          <Text style={{ fontSize: 12, color: palette.d }}>{label}</Text>
          <View style={{ width: width * 9 }}>{field}</View>
          {says}
          <View style={{ flexGrow: 1 }} />
          <Text style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, fontSize: 11, fontFamily: ds.mono, color: palette.d }}>{keys}</Text>
        </ViewBar>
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
      <Text onPress={() => flip(o)} focusVisibleStyle={focusRing()} style={{ color: tone(options()[o] ? "ac" : "d"), fontWeight: options()[o] ? "700" : "400" }}>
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
    // Where the preview was left; a line handed over opens it at its top, as before it was kept.
    const place = { path: t.path, y: pendingCaret ? 0 : (views.get(t.path)?.preview ?? 0) };
    if (isMarkdown(t.path)) previewAt = place;
    // Made once, outside JSX (a child expression runs twice), and hidden by `display`: built in a child expression
    // on `form()`, as it was, the wheel did not move it.
    const preview = isMarkdown(t.path) ? (
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, minHeight: 0, flexDirection: "column", display: form() === "source" ? "none" : "flex" }}>
        {/* The page keys are the preview's only while it shows alone and no find or line row has the keys. */}
        <Preview text={text} path={t.path} root={t.root} shown={() => form() !== "source"} keys={() => form() === "preview" && !bar()} y={place.y} onY={(y) => (place.y = y)} spots={spots} />
      </View>
    ) : null;
    // Made once, outside JSX, as the preview is: nsh runs a child expression more than once, each run making
    // another Editor, and keeps one. Built in the expression, a find or line row opening made the Editor anew.
    const source = (
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", display: form() === "preview" ? "none" : "flex" }}>
        {/* The desktop's + beside the line numbers: press, drag over lines, release to comment (`comment.tsx`). */}
        {desktop ? <PlusColumn editor={() => ed} path={t.path} root={t.root} text={() => untracked(text)} spots={spots} onOver={() => over.update((n) => n + 1)} /> : null}
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
        <Editor
          // Typed into at once: the tab has the keys when a file opens. nsh drops a focus asked for before the
          // editor is laid out, so it is asked again after the next layouts.
          // Off while the preview shows alone, which takes the focus for its page keys; on again (Source shown) it
          // takes the focus back. A focus() from here does not reach the Editor's field.
          autoFocus={form() !== "preview"}
          ref={(r: any) => {
            // Of the Editors nsh made, only the one it kept answers: that one is the tab's (its calls answer, the
            // others' never do, or fail when nsh drops them).
            void r?.canUndo?.().then(() => {
              ed = r;
              // Not while the preview shows alone: it has the focus for its page keys, as `autoFocus` above says.
              if (untracked(form) !== "preview") focused(r);
              // A line handed over (Search, a comment, `open-file`) wins over where the file was left.
              const c = pendingCaret;
              pendingCaret = undefined;
              if (c) placeCaret(c);
              else restoreView(r, t.path);
            }, () => {});
          }}
          style={{ flexGrow: 1 }}
          accessibilityLabel={`Text of ${baseName(t.path)}`}
          value={text()}
          readOnly={large() || lossy() || form() === "preview"}
          language={plain() ? undefined : baseName(t.path)}
          onChange={({ value }: { value: string }) => {
            text.set(value);
            saver.edited(t.path);
          }}
          onFocus={() => (edFocused = true)}
          onBlur={() => {
            edFocused = false;
            saver.left(t.path);
          }}
          onSelectionChange={({ selections }: { selections?: { head: Caret }[] }) => caret.set(selections?.at(-1)?.head)}
          search={bar() === "find" && query() ? { query: query(), ...options() } : undefined}
          onSearchChange={({ result }: { result?: Found }) => found.set(result ?? { count: 0 })}
          // The commented lines' gutter bars, and the lines dragged over: the text read untracked, so typing does not
          // set them anew (the Editor carries them through edits until they change).
          // A JSON file's keys in the attribute colour (`syntax.ts`): read from the text as it is typed.
          decorations={isJson(t.path) && !plain() ? [...decorationsOf(t.path, () => untracked(text), spots()), ...jsonKeyDecorations(text())] : decorationsOf(t.path, () => untracked(text), spots())}
          softWrap
        />
        </View>
        </View>
    );
    return (
      // minHeight 0 down to the preview's Scroll: a flex box's least height is otherwise its content's.
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        {rowShown()}
        {threads ? <kit.ThreadsLost of={mine()} found={spots().map((s) => s.of.thread)} onPress={(e) => void threads?.open(undefined, e, sessionFor(t))} /> : null}
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "row" }}>
        {source}
        {preview}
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
    if (m === "file") return `${caretText(caret())}  ctrl+s save · ctrl+shift+s all · ctrl+f find · ctrl+g line · alt+m comment${differs() ? " · f7 next change · f8 changes" : ""}${side}${tabs}${why}`;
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

  /**
   * An image (the desktop): fitted to the tab and never drawn larger than its own pixels, on the page's background
   * as the old ADE showed it; its pixel size (once decoded) and file size in the header. No editor.
   */
  function imageForm(t: Open, src: string, bytes: number) {
    const px = signal<{ width: number; height: number } | null>(null);
    const broken = signal(false);
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, height: 28, gap: 8, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
          {crumbLine(t)}
          <View style={{ flexGrow: 1 }} />
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{px() ? `${px()!.width} × ${px()!.height} px · ${sizeText(bytes)}` : sizeText(bytes)}</Text>
        </View>
        {broken() ? (
          <View style={{ flexGrow: 1, justifyContent: "center" }}>
            <Empty text="Cannot show this image" icon="file" body={`${relative(t.root, t.path)} did not decode: it may be damaged. Open it in the system's app.`} />
          </View>
        ) : (
          <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, alignItems: "center", justifyContent: "center", padding: 24, backgroundColor: ds.bg }}>
            <Image
              testID="file-image"
              src={src}
              accessibilityLabel={baseName(t.path)}
              onLoad={(e: { size?: { width: number; height: number } }) => (e?.size?.width && e.size.height ? px.set(e.size) : broken.set(true))}
              onError={() => broken.set(true)}
              style={px() ? { width: "100%", height: "100%", maxWidth: px()!.width, maxHeight: px()!.height, objectFit: "contain" } : { width: 1, height: 1, opacity: 0 }}
            />
          </View>
        )}
      </View>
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
          <Empty text="No file open" icon="file" body="Pick a file in Files, beside a session, to edit it here. ctrl+e lists the recent ones." />
        </View>
      ) : (
        <Text>Pick a file in Files, beside a session, to edit it here. ctrl+e lists the recent ones.</Text>
      );
    // The folder read tracked only through `rootsFound`: it changes once, when a restored tab's folder is found.
    rootsFound();
    const t: Open = { path: file, root: untracked(root) };
    const n = relative(t.root, t.path);
    const d = doc();
    if (!d) return desktop ? <Text style={{ padding: 16, color: palette.d }}>{`Reading ${n}…`}</Text> : <Text>{`Reading ${n}…`}</Text>;
    const deleted = gone();
    if (d.ok && d.image) return imageForm(t, d.image.src, d.image.bytes);
    if (!d.ok && !deleted && desktop && cannotShow(d))
      return (
        <View style={{ flexGrow: 1, justifyContent: "center" }}>
          <Empty
            text={cannotShow(d)!}
            icon="file"
            body={`${n}: ${d.why}`}
            action={
              <Button
                text="Show in file manager"
                icon="folder-open"
                onPress={() => void revealPath(file).then((r) => (r.ok ? undefined : notify(`${r.why} ${r.fix}`)))}
              />
            }
          />
        </View>
      );
    if (!d.ok && !deleted)
      return <Empty tone="error" text={`${n}: ${d.why}`} body={d.fix} action={<Button text="Close" size="sm" onPress={() => closeFiles([file])} />} />;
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
        {desktop && m === "file" ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{caretText(caret())}</Text> : null}
        {/* The terminal has these on keys (the hint line): its header has no room. */}
        {desktop && m === "file" && isMarkdown(file) ? (
          <Toggle options={Object.values(MD_LABEL)} value={MD_LABEL[md()]} onChange={(v) => md.set((Object.keys(MD_LABEL) as MdMode[]).find((k) => MD_LABEL[k] === v) ?? "source")} />
        ) : null}
        {desktop
          ? (Object.keys(ASIDE_TITLE) as Aside[]).map((a) => <Chip text={ASIDE_TITLE[a]} on={aside() === a} onPress={() => flipAside(a)} />)
          : null}
      </View>
    );
    // Made once, outside JSX: a child expression runs more than once, and each run would make another Editor,
    // whose ref then answers nothing (its view is never made).
    const shown = m === "file" ? fileForm(t) : changesForm(t, d.ok ? lf(untracked(text)) : "");
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        {header}
        {large() ? <Notice kind="info" text={`${n} is over 2 MB: it opens read only. Edit it with another program.`} /> : null}
        {lossy() ? <Notice kind="info" text="Not UTF-8: shown read-only so saving does not damage it" /> : null}
        {stale() ? staleNotice(n) : null}
        {failed() ? <Notice kind="er" text={`${failed()!.why} ${failed()!.fix}`} /> : null}
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "row" }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, minHeight: 0, flexDirection: "column" }}>
            {shown}
          </View>
          {asideView()}
        </View>
        {desktop ? null : <Muted numberOfLines={1}>{hints(m, deleted)}</Muted>}
      </View>
    );
  }
}
