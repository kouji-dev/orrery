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
//   version asks first, and keeps the file and any unsaved edits in local history before it writes.
// - A comment for the session's agent (`comment.tsx`): on the desktop, press the + beside a line number and drag over
//   lines, or select text in the preview and press Comment at it; alt+m comments on the caret's line or the selected
//   lines (the preview's selection while it shows). The app's box takes the words and keeps them as a thread.
//
// A change on disk reads again by itself while nothing is edited; with edits it is never read over them: a notice
// asks which to keep (Keep mine saves over it, Use the disk's reloads). Every save goes through `write`, which reads the
// file first: one that changed or was deleted since is asked about, whoever saves it (ctrl+s, Save all, autosave,
// `files.save`). Keep mine and a restore put the disk's version in local history before they write. A binary file, or one the node will not read,
// shows why instead; a text over 2 MB opens read only, with a notice.
//
// Over the 4 MB one call reads (`parts.ts`), the parts are read one after the other, the header's place saying how much:
// up to 20 MB they are joined and shown whole; over it one part shows at a time, under a row with First, Previous, Next
// and Last (alt+home, alt+pageup, alt+pagedown, alt+end). Such a file is never read again by itself: a notice says it
// changed, with Read again.
//
// A file a viewer draws (Tables, for a CSV) is an item here all the same: the app shows the viewer in this view's place
// (`desk.pane().drawnBy`), and Text, in the file strip, shows it here, where it was left.
//
// On the desktop an image (png, jpg, jpeg, gif, webp, svg) shows as itself, fitted and never drawn larger than its
// pixels, with its pixel and file size in the header; no editor. A png or jpg takes comments (`image.tsx`). Autosave (`[extensions.files] autosave`): off, focus
// (the text or its tab loses the focus) or delay (a second after the last edit); quiet when it works.
//
// Limits:
// - ctrl+pagedown (or alt+←→, ctrl+e) onto a file a viewer draws asks for its text once: the app says who draws it
//   only after. That text is dropped.
// - No undo across a reload, a switch of tab, nor a switch to Changes and back: the text is kept, its edit history
//   is not. After a reload of the view (dark/light, a new version of Files) a file with unsaved edits shows as its text.
// - That reload hands the unsaved text to the next view in memory (`drafts@<pane>`), nothing on disk: a crash of the app
//   loses it. A view that hung or crashed hands nothing over, and over about 10 MB of unsaved text may take longer than
//   the 220 ms nsh waits: a notification names the files. Every open Files pane is sent the handed-over text, so one
//   discarded with its pane stays in the others' memory, shown nowhere, until they reload.
// - A file shown again (its tab, alt+←→, ctrl+e, f8 back to File, a reload) opens where it was left: scroll and
//   selections, and a Markdown preview's scroll, kept in memory for the last 200 files (`viewstate.ts`); a line
//   handed over wins (the preview then opens at its top). Not kept: the place a tab is closed at, anything after the
//   app closes. The Editor and the preview may draw the file's top for a frame first, and a scroll in the preview's
//   first 200 ms is put back: nsh takes a scroll only once a view is laid out. The preview's place is in points: an
//   edit made elsewhere above it, or a narrower tab, leaves it on other text.
// - Only the shown tab is watched: a tab shown again is read again then, and asks if it changed under edits.
// - The check and the write are two calls: a change that lands between them is overwritten.
// - Outside the session's folder there is no local history: Keep mine drops the disk's version, and the notice says so.
//   A file that is no longer text on disk is not written over, as no copy of it could be kept.
// - Two Files panes on one file hold a text each: the second save asks. A symlink, a short (8.3) name, and on a Mac
//   another case of the name, are files of their own here; two Windows folders whose names differ by case only are one.
// - Closing a file, the pane or the app: the app asks first (Discard or Cancel), it does not save.
// - An app from before the tabs API (no `desk.openItem`) opens no file: a notice says to update it.
// - A file with mixed line endings is saved with CRLF throughout.
// - On a remote machine the save goes through that machine's node, which checks `[requires] write`.
// - Changes compares with the last commit (`HEAD`), staged or not; a file no commit holds, a folder that is no
//   repository, or no `git`: there is nothing to compare, and the tab has File only.
// - Changes is not drawn when too many lines changed (`tooMany`, changed lines times the file's over 400 million: 3,000 in
//   a file of 130,000): nsh's diff has no time limit and would hold the view. The file opens in File, and Changes sends to
//   the Changes dialog, which draws git's patch. Unsaved edits count on top.
// - Changes is read only: edit in File. It shows the text as it is in the tab, saved or not.
// - In File, f7 goes by the changed lines of the file as it is saved: after edits above a change, save first.
// - A commit made elsewhere is seen at the next save, change on disk or ctrl+r.
// - The words changed inside a row are not marked: nsh's terminal backend does not draw them.
// - Without colour the matches of a search have no mark (a tint is all nsh draws): the count and the caret say where.
// - No syntax colours in File with a line over 10,000 characters (`LONG_LINE`), nor in Changes with one over 2,000
//   (`LONG_DIFF_LINE`), now or in the last commit: nsh's diff did not come back from a changed line of 40,000, and every
//   file opened next drew empty.
// - A file read in parts (over 4 MB) is read only, with no Changes, comments, blame nor history: each reads the whole text
//   again. By parts (over 20 MB), line numbers, ctrl+g and Find are of the part shown, and f7 has nothing to go to; a line
//   handed over (Search, `files.open`) is found in the first part only. A machine or an app from before parts says to
//   update it. Replace across files is in Search.
// - Of the texts over 2 MB only the one in front is in memory: another is read again when its tab is shown. A view has
//   256 MB, and a text is held twice while its parts are joined.
// - An image over 5 MiB is not shown: its size and why. A remote image comes whole over the relay or SSH. Its size
//   is in points: on a screen scaled over 100% a small image is drawn at its pixel count in points, not upscaled
//   beyond that. A terminal shows an image as a binary file. Comments on a png or jpg are on points, with a pointer;
//   there is no zoom: a wider pane shows a large picture larger.
// - Autosave never writes a file read lossy (not UTF-8), over 2 MB, changed on disk since it was read or deleted (the
//   tab asks which to keep, as for any change on disk), and reads the file once before each write to know. Each autosave
//   is a local history copy (30 kept). The setting is read when the view starts: reload it after changing it. A
//   window losing the focus saves only when nsh tells the text it lost it; closing the file or the app
//   within the delay asks about it, as any unsaved one.

import { agents, command, desk, notify, setShared, settings, shared, watch, type Unwatch } from "@getorrery/app";
import { Application } from "nsh/desktop";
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
  ds,
  effect,
  Editor,
  Empty,
  Field,
  focusRing,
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
  apart,
  baseName,
  cannotShow,
  checkDisk,
  EDITOR,
  foundText,
  isDeleted,
  isImage,
  isKept,
  isModified,
  lf,
  hasLongLine,
  LONG_DIFF_LINE,
  inside,
  lineAt,
  loadChangedLines,
  loadCommitted,
  loadFile,
  loadPicture,
  losesEdits,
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
  toDisk,
  tooLarge,
  tooMany,
  type Big,
  type Changed,
  type Doc,
  type Form,
  type Found,
  type Open,
  type Problem,
} from "./files";
import { PANE_SAVE } from "./actions";
import { caretText, closeIn, crumbs, cycle, dirtyOf, editable, EMPTY, goBack, goForward, isLarge, openIn, type Session } from "./session";
import { ASIDE_TITLE, BlamePanel, Diff, HistoryPanel, LocalPanel, Preview, type Aside, type PanelProps } from "./aside";
import { keepFirst, snapshot } from "./history";
import { isMarkdown, MD_LABEL, nextMd, openingForm, type MdMode } from "./markdown";
import { autosaveOf, autosaver } from "./autosave";
// `commenting`: the comment dialog's question, named apart from the other questions here.
import { isJson, jsonKeyDecorations } from "./syntax";
import { ask, askPicked, asking as commenting, CommentDialog, decorationsOf, picked, PlusColumn, Reading, reading } from "./comment";
import { marking, Picture, toggleMarking } from "./image";
import { PICTURE, pinsOn } from "./picture";
import { openOn, selectedLines, session as sessionFor, spotsIn, threadFile, threads, threadsAt } from "./review";
import { fitted, remember, type ViewState } from "./viewstate";
import { canTurn, loadLarge, loadPart, mb, movedOn, partText, type Turn } from "./parts";

type Mode = "file" | "changes";
type Option = "caseSensitive" | "wholeWord" | "regex";
type Caret = { line: number; column: number };

/** A file's text, as this tab holds it. */
interface Held {
  doc: Doc | undefined;
  base: string;
  text: string;
  stale: boolean;
}

/** A tab not shown: what it held when it was left. */
interface Kept extends Held {
  committed: string | undefined;
  gone: boolean;
  mode: Mode;
  changes: number[];
  counted: number | undefined;
  caret: Caret | undefined;
  /** Whether its text differs from what was read: asked for every tab at each key, and found by reading the whole text. */
  unsaved: boolean;
}

/** An unsaved file on its way through a reload of this view, under `drafts@<pane>` of the extension's shared values. */
interface Draft {
  root: string;
  base: string;
  text: string;
  stale: boolean;
  caret?: Caret;
}
type Drafts = Record<string, Draft>;

export default function File() {
  /** This view's pane (decision 0184): its items are the open files, the one it shows is the file shown here. */
  const me = () => desk.pane();
  const target = computed<Open | undefined>(() => {
    const p = me();
    const it = p?.items.find((i) => i.id === p.item);
    return it ? openOf(it) : undefined;
  });
  /** The pane's item that holds `path`, whichever way it is written. */
  const itemAt = (path: string) => untracked(me)?.items.find((i) => samePath(openOf(i).path, path));
  const itemOf = (path: string) => itemAt(path)?.id;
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
  /** The file whose text is in the signals below; any other's is in `kept`. */
  let up: string | undefined;
  /** The line to put the caret on once the shown file is in the Editor (from 0): it wins over `views`. */
  let pendingCaret: Caret | undefined;
  /** Where each file was left in the Editor (`viewstate.ts`): back there when it shows again. */
  const views = new Map<string, ViewState>();
  /** The byte each file shown by parts was left at. */
  const partAt = new Map<string, number>();
  /** The shown Markdown file's preview: how far down it is (its `Preview` says each scroll). */
  let previewAt: { path: string; y: number } | undefined;

  const path = computed(() => session().active);
  /** A viewer (`[opens]`, decision 0212) draws the file shown, in this view's place: it is neither read nor watched here. */
  const drawn = computed(() => !!me()?.drawnBy);
  /** `p` is the file shown in the Editor, not one a viewer draws. */
  const inEditor = (p: string) => p === path() && !drawn();
  /** Bumped when a file's folder is found late (below): the shown file's crumb and comments follow. */
  const rootsFound = signal(0);
  const root = () => (rootsFound(), rootOf(path() ?? ""));
  const rootOf = (p: string) => roots.get(p) || parentOf(p);
  const nameOf = (p: string) => relative(rootOf(p), p);
  const name = () => nameOf(path() ?? "");
  /** What was read, or why not; the Editor is made again only when this (or the form shown) changes. */
  const doc = signal<Doc | undefined>(undefined);
  /** The shown file is one read in parts, and what that told of it. */
  const big = computed(() => {
    const d = doc();
    return d?.ok ? d.big : undefined;
  });
  const isBig = computed(() => !!big());
  /** How much of the shown file is read, in bytes, while its parts are. */
  const progress = signal<{ read: number; size: number } | undefined>(undefined);
  /** Bumped when another file is shown, or this one again: the parts still being read for the one before stop. */
  let shows = 0;
  /** The file whose next part is being read. */
  const turning = signal<string | undefined>(undefined);
  /** What the file holds as far as this tab knows: read or saved last. */
  const base = signal("");
  /** The Editor's text. */
  const text = signal("");
  /** The file changed on disk while edited. */
  const stale = signal(false);
  /** Why the last save failed. */
  const failed = signal<Problem | undefined>(undefined);
  /** What a save in flight writes to each file, so its own watch event is not taken for someone else's change. */
  const writing = new Map<string, string>();

  /** The file as the last commit has it (`\n` line ends); `undefined`: nothing to compare with. */
  const committed = signal<string | undefined>(undefined);
  /** The lines the file as it is saved differs from it by, as git counts them; `undefined`: not known. */
  const counted = signal<number | undefined>(undefined);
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

  const modified = computed(() => doc()?.ok === true && !isBig() && isModified(text(), base()));
  const keepTab = (p: string, k: Omit<Kept, "unsaved">) => kept.set(p, { ...k, unsaved: k.doc?.ok === true && isModified(k.text, k.base) });
  /** Bumped when a file not shown is saved: `kept` tells nobody. */
  const keptSaved = signal(0);
  const dirty = (p: string) => {
    // Read whichever file is asked about: it hears of a save, and of a file moving between the Editor and `kept`.
    keptSaved();
    const shown = modified();
    return kept.get(p)?.unsaved ?? (up === p && shown);
  };
  /** Where a file's text is now: by path, so a tab left halfway through a save is right. */
  const held = (p: string): Held | undefined =>
    kept.get(p) ?? (up === p ? untracked(() => ({ doc: doc(), base: base(), text: text(), stale: stale() })) : undefined);
  /** Change what `p` holds, wherever that is; a tab closed meanwhile holds nothing. */
  const put = (p: string, patch: Partial<Omit<Held, "doc">>) =>
    batch(() => {
      const k = kept.get(p);
      if (k) {
        keepTab(p, { ...k, ...patch });
        return keptSaved.update((n) => n + 1);
      }
      if (up !== p) return;
      if (patch.base !== undefined) base.set(patch.base);
      if (patch.text !== undefined) text.set(patch.text);
      if (patch.stale !== undefined) stale.set(patch.stale);
    });
  /** Why `p` was not written: over its text, or as a notice when another file is shown. */
  const fail = (p: string, why: Problem) => (up === p ? failed.set(why) : notify(`${nameOf(p)}: ${why.why} ${why.fix}`));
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
  const large = computed(() => isLarge(doc()));
  /** Not UTF-8: shown read only, so a save never re-encodes it. */
  const lossy = computed(() => {
    const d = doc();
    return d?.ok === true && !!d.lossy;
  });
  /** There is a commit to compare with, and the text differs from it. */
  const differs = () => committed() !== undefined && lf(text()) !== committed();
  /** In the Changes form, what the tab's text is compared with; `null` when that would hold the view (`tooMany`). */
  const against = computed<string | null | undefined>(() => {
    if (!gone() && mode() !== "changes") return undefined;
    const was = committed() ?? "";
    const now = doc()?.ok ? lf(text()) : "";
    // Git counted what the file held as it was read: another on disk is not that, and unsaved edits come on top.
    const n = stale() ? undefined : counted();
    return tooMany(was, now, n !== undefined && modified() ? n + apart(lf(base()), now) : n) ? null : was;
  });
  /** Shown without syntax colours: a line is too long for them in the editor, or in the Changes form (either text's). */
  const plain = computed(() => big()?.long ?? hasLongLine(text()));
  const plainDiff = computed(() => hasLongLine(text(), LONG_DIFF_LINE) || hasLongLine(committed() ?? "", LONG_DIFF_LINE));
  const lineCount = () => big()?.lines ?? lf(text()).split("\n").length;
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
    // One read in parts is not walked for it: the Editor clamps them itself, only less well.
    const sel = v.selections?.length ? (untracked(big) ? v.selections : fitted(v.selections, lf(untracked(text)))) : undefined;
    if (sel) e.setSelections(sel);
    if (!v.scroll) return;
    // After the selection's own reveal, and again after the next layouts: an offset past rows not laid out is cut short.
    e.setScrollOffset(v.scroll);
    for (const ms of [50, 200]) setTimeout(() => ed === e && e.setScrollOffset(v.scroll), ms);
  }

  /** What git knows of the file: its committed text, and where it differs as it is saved. */
  const askGit = (p: string) => Promise.all([loadCommitted(p), loadChangedLines(p)]);
  /** With the text it was asked for, in one batch: a count of another text would let a comparison hold the view. */
  const know = ([was, lines]: [string | undefined, Changed]) =>
    batch(() => {
      committed.set(was);
      counted.set(lines.count);
      changes = lines.at;
    });
  const compare = async (p: string) => {
    const said = await askGit(p);
    if (path() === p) know(said);
  };

  /** What reads or writes each file, one at a time: a second ctrl+s runs after the first, with the newer text. */
  const turns = new Map<string, Promise<unknown>>();
  const inTurn = <T,>(p: string, work: () => Promise<T>): Promise<T> => {
    const turn = (turns.get(p) ?? Promise.resolve()).then(work, work);
    turns.set(p, turn);
    void turn.finally(() => turns.get(p) === turn && turns.delete(p));
    return turn;
  };

  /** The read under way of each file. */
  const loads = new Map<string, Promise<void>>();
  /** Read `p` and show it, after a save of it under way: read before that one lands, the old text would come back. */
  const load = (p: string, opened = false): Promise<void> => {
    // A large text is never typed into: held here, it would be in memory with the one read in its place.
    const before = opened || untracked(big) ? "" : untracked(text);
    const run = inTurn(p, () => loadNow(p, opened, before));
    loads.set(p, run);
    return run.finally(() => loads.get(p) === run && loads.delete(p));
  };
  /** Read the shown file again, at the person's press; not when it is being opened, or a large one read again. */
  const reread = () => {
    const p = untracked(path);
    if (p && !(loads.has(p) && (!untracked(doc) || untracked(big)))) void load(p);
  };

  /** `p`'s text, in parts when one call does not read it: `undefined` when it was left meanwhile. */
  const readFile = async (p: string): Promise<Doc | undefined> => {
    const mine = shows;
    const live = () => inEditor(p) && mine === shows;
    const d = await loadFile(p);
    if (!tooLarge(d) || !live()) return d;
    progress.set({ read: 0, size: 0 });
    const all = await loadLarge(p, partAt.get(p) ?? 0, live, (read, size) => progress.set({ read, size }));
    if (mine === shows) progress.set(undefined);
    return all;
  };

  const loadNow = async (p: string, opened: boolean, before: string, tries = 0): Promise<void> => {
    if (inEditor(p) && untracked(big)) {
      // Read again: the text held goes first, so that it and the new one's parts are never in memory together.
      await keepView();
      if (!inEditor(p)) return;
      ed = dv = undefined;
      batch(() => {
        doc.set(undefined);
        base.set("");
        text.set("");
      });
    }
    // An image is shown, never compared nor edited (the desktop: a terminal shows why it cannot).
    const img = desktop && isImage(p);
    const [d, git] = await Promise.all([img ? loadPicture(p, untracked(() => sessionFor({ path: p, root: root() })), threads?.picture) : readFile(p), img ? undefined : askGit(p)]);
    if (!d || !inEditor(p)) return; // a file picked meanwhile wins, and a viewer's is not held here
    // A pane restored while the node restarts (after an update) reads too early: try again, up to 5 times.
    if (!d.ok && /not connected/.test(d.why) && tries < 5) {
      await new Promise((r) => setTimeout(r, 2000));
      return inEditor(p) ? loadNow(p, opened, before, tries + 1) : undefined;
    }
    const parts = d.ok ? d.big : undefined;
    const was = parts ? undefined : git?.[0];
    const lines: Changed = (parts?.part ? undefined : git?.[1]) ?? { at: [] };
    const deleted = !d.ok && was !== undefined && (await isDeleted(p));
    // Read again (ctrl+r, Use the disk's): the Editor is made anew, where it was.
    if (!opened) await keepView();
    if (!inEditor(p)) return;
    // Edits that came back from before a reload while it was read (`takeBack`), or were typed since it was asked:
    // kept, and held against the disk.
    if (untracked(modified) && (opened || lf(untracked(text)) !== lf(before))) return void changed(p);
    batch(() => {
      gone.set(deleted);
      if (parts) mode.set("file"); // it grew while its changes were shown
      know([was, lines]);
      show(d);
      // A Markdown file opens on its preview, another file with changes on them, a line asked for on the text; a
      // reload keeps the form shown.
      if (opened) {
        const form = openingForm(p, d.ok && was !== undefined && lf(d.text) !== was && !tooMany(was, lf(d.text), lines.count), !!pendingCaret);
        mode.set(form === "changes" ? "changes" : "file");
        if (isMarkdown(p)) md.set(form === "preview" && !parts ? "preview" : "source");
        bar.set(null);
        at.set(0);
        const asked = pendingForm;
        pendingForm = undefined;
        if (asked === "changes" && d.ok && was !== undefined) mode.set("changes");
        else if (asked === "preview" && isMarkdown(p)) (mode.set("file"), md.set("preview"));
        else if (asked === "blame" || asked === "history") aside.set(asked);
      }
    });
    if (parts?.part) partAt.set(p, parts.part.from);
    // What the watch said while its parts were read was not heard.
    if (parts) void changed(p);
  };

  /** Another part of the shown file, in place of the one shown. */
  const turnTo = async (turn: Turn) => {
    const p = path();
    const d = untracked(doc);
    const b = untracked(big);
    if (!p || !b?.part || untracked(turning) === p || !canTurn(b, turn)) return;
    failed.set(undefined);
    turning.set(p);
    const r = await loadPart(p, b, turn);
    if (untracked(turning) === p) turning.set(undefined);
    if (!inEditor(p) || untracked(doc) !== d) return;
    if (!r.ok) return failed.set(r);
    const now = r.big!;
    views.delete(p);
    partAt.set(p, now.part!.from);
    ed = undefined;
    batch(() => {
      const asks = stale() || now.size !== b.size || now.modified !== b.modified;
      show(r);
      stale.set(asks);
      caret.set(undefined);
    });
  };

  const changed = serialByKey(async (p) => {
    const loading = loads.get(p);
    if (loading) {
      // A second read of a large file would only wait behind the first.
      await loading;
      if (!inEditor(p)) return;
    }
    if (desktop && isImage(p)) return load(p);
    const d = doc();
    if (d?.ok !== true) return load(p);
    if (d.big) {
      // A log changes all the time: what it is on disk is asked, its text is read again by the person's press only.
      if (!stale() && (await movedOn(p, d.big)) && doc() === d) stale.set(true);
      return;
    }
    const git = askGit(p);
    const r = await readChange(p, () => ({ base: base(), text: text(), writing: writing.get(p) }));
    if (path() !== p || r === "same") return;
    const asks = r === "stale" || r === "base";
    if (asks) stale.set(r === "stale");
    else if (tooLarge(r)) return load(p); // it grew past what one call reads
    const was = base();
    const said = await git;
    if (!asks) await keepView();
    if (path() !== p || base() !== was) return; // left, or saved meanwhile: what was read is the text before
    batch(() => {
      know(said);
      if (asks) return;
      // Typed while the Editor said where it was.
      if (losesEdits(r, text(), base())) stale.set(true);
      else show(r);
    });
  });

  // ── Saving ────────────────────────────────────────────────────────────────

  /** `asked`: a file that changed on disk is asked about, never written over. `mine`: the person picked their text. */
  type How = "asked" | "mine";
  type Wrote = "saved" | "asks" | "refused";
  /** A version written in place of the tab's text, which was `was` when it was asked for. */
  type Restore = { version: string; was: string };

  /** The only write of an open file. It reads the disk first. */
  const write = (p: string, how: How, restore?: Restore) => inTurn(p, () => writeNow(p, how, restore));

  async function writeNow(p: string, how: How, restore?: Restore): Promise<Wrote> {
    saver.cancel(p);
    const h = held(p);
    if (!h || !editable(h.doc)) return "refused";
    if (!restore && !h.stale && !isModified(h.text, h.base)) return "saved";
    const disk = toDisk(restore?.version ?? h.text, h.base);
    const c = await checkDisk(p, h.base, disk);
    if (c.do === "refuse") {
      fail(p, c);
      return "refused";
    }
    if (c.do === "ask" && how !== "mine") {
      put(p, { stale: true });
      return "asks";
    }
    const there = c.do === "ask" ? c.there : restore && c.do === "write" ? h.base : undefined;
    // Outside the session's folder there is no history: the notice said so before the press.
    if (there !== undefined && inside(rootOf(p), p)) {
      const now = await keepFirst(rootOf(p), p, there, disk);
      if (now.do === "refuse") {
        fail(p, now);
        return "refused";
      }
      // Written again while its copy was made: the person has not seen that version.
      if (now.do === "ask") {
        put(p, { stale: true });
        return "asks";
      }
    }
    if (c.do !== "saved") {
      writing.set(p, disk);
      const r = await saveText(p, disk);
      writing.delete(p);
      if (!r.ok) {
        fail(p, r);
        return "refused";
      }
      keep(p, disk);
    }
    if (restore) {
      if (up === p) await keepView();
      // Typed since the restore was asked for: that stays, and asks.
      if (lf(held(p)?.text ?? restore.was) !== lf(restore.was)) {
        put(p, { stale: disk !== h.base });
        return "asks";
      }
    }
    if (up === p) counted.set(undefined); // of the file before this save
    if (restore && up === p) show({ ok: true, text: disk });
    else put(p, { base: disk, stale: false, ...(restore && { text: disk }) });
    if (up === p) {
      failed.set(undefined);
      void compare(p);
    }
    return "saved";
  }

  const save = async (how: How) => {
    const p = path();
    if (p && (await write(p, how)) === "saved") notify(`Saved ${nameOf(p)}`);
  };

  // Autosave: `[extensions.files] autosave` (off, focus, delay). It says nothing when it worked, and asks as ctrl+s does.
  // Read when it is asked: the settings come with the view's first answer from the app.
  const saver = autosaver(() => autosaveOf(untracked(settings).autosave), (p) => void write(p, "asked"));
  cleanup(saver.stop);

  /** A copy of what a save wrote, in local history; a copy that fails is said, the save stands. */
  function keep(p: string, disk: string) {
    void snapshot(rootOf(p), p, disk).then((r) => {
      if (!r.ok) notify(`${nameOf(p)} is saved, but no copy went to local history: ${r.why} ${r.fix}`);
    });
  }

  /** Write `version` over the file, after copies of unsaved edits and of the file went to local history: a restore loses nothing. */
  const restore = async (version: string) => {
    const p = path();
    const h = p ? held(p) : undefined;
    if (!p || !h || !editable(h.doc)) return;
    if (isModified(h.text, h.base)) {
      const copy = await snapshot(rootOf(p), p, toDisk(h.text, h.base));
      if (!copy.ok)
        return fail(p, { why: `Your edits could not be kept in local history first: ${copy.why}`, fix: "Save them, or copy them out, then restore again." });
    }
    // `mine`: the person said yes to this version already, so another one on the disk goes to the history unasked.
    if ((await write(p, "mine", { version, was: h.text })) === "saved") notify(`Restored ${nameOf(p)}`);
  };

  const saveAll = async () => {
    const list = dirtyOf(untracked(session).open, dirty);
    const said = await Promise.all(list.map((p) => write(p, "asked")));
    const ask = list.filter((_, i) => said[i] === "asks").map(nameOf);
    const count = list.length > 1 ? `Saved ${said.filter((s) => s === "saved").length} of ${list.length} files` : "";
    if (ask.length) notify(`${count && `${count}. `}${ask.join(", ")} changed on disk: show ${ask.length > 1 ? "their tabs" : "its tab"} to pick a version.`);
    else if (count) notify(count);
  };

  /** Another Files pane with unsaved edits of `p`, as the person finds it: each pane holds its own text of a file. */
  const unsavedElsewhere = (p: string) =>
    untracked(() => {
      const pane = desk.findPanes({ kind: EDITOR }).find((q) => q.id !== me()?.id && q.items.some((i) => i.dirty && samePath(openOf(i).path, p)));
      if (!pane) return undefined;
      const folder = desk.folderOf(pane.id)?.name;
      return `the tab "${desk.tabOf(pane.id)?.title ?? pane.title}"${folder ? ` of the folder ${folder}` : ""}`;
    });

  // `files.save` (views/actions.ts) asks this pane to write a file's text: only the pane holds it. It writes as ctrl+s
  // does, never over a change on disk. With nothing to save here, edits held by another pane are said: `saved: false`
  // would read as none.
  cleanup(
    command<{ path: string }, { path: string; saved: boolean }>(PANE_SAVE, async ({ path: asked }) => {
      const item = itemAt(asked);
      const p = item ? openOf(item).path : asked;
      const where = untracked(() => dirty(p)) ? undefined : unsavedElsewhere(p);
      if (where) throw new Error(`The unsaved edits of ${nameOf(p)} are in the Files pane of ${where}: nothing was written. Show that tab and press ctrl+s in the file.`);
      const d = held(p)?.doc;
      // Not read here (a viewer draws it, or it was never in front): nothing is unsaved.
      if (!d && item) return { path: p, saved: false };
      if (!d) throw new Error(`This pane does not hold ${nameOf(p)}. Open it with files.open, then save it.`);
      if (d.ok !== true) throw new Error(`${nameOf(p)} could not be read, so there is nothing to save. Open it again with files.open.`);
      if (!editable(d))
        throw new Error(`${nameOf(p)} is shown read only (an image, not UTF-8, or over 2 MB): saving would change its bytes. Edit it in the session's terminal.`);
      if (!untracked(() => dirty(p))) return { path: p, saved: false };
      const r = await write(p, "asked");
      if (r === "asks")
        throw new Error(`${nameOf(p)} changed on disk since it was read: nothing was written. Pick which version to keep in its Files tab (or press ctrl+r there), then save again.`);
      if (r === "refused") {
        const f = up === p ? untracked(failed) : undefined;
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
      for (const p of gone) (kept.delete(p), partAt.delete(p));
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

  // ── A reload of this view (dark/light, a new version of Files) keeps what was typed ──

  const paneId = computed(() => me()?.id);
  /** The extension's shared value this pane's drafts go through; the app forgets it when the pane closes. */
  const draftsKey = () => `drafts@${paneId()}`;
  // On its way out this view hands over its unsaved files; a `cleanup` is not called then. With none it says nothing: a
  // second reload before `takeBack` ran leaves what the first one left.
  Application.on("quit", () => {
    const list = untracked(() => dirtyOf(session().open, dirty));
    if (!list.length) return;
    const drafts: Drafts = {};
    for (const p of list) {
      const { base, text, stale } = held(p)!;
      // Typed on since a save under way: that save is this view's own, not a change the next one asks about.
      const saving = writing.get(p);
      drafts[p] = {
        root: rootOf(p),
        base: saving !== undefined && isModified(text, saving) ? saving : base,
        text,
        stale,
        caret: kept.has(p) ? kept.get(p)!.caret : untracked(caret),
      };
    }
    setShared(untracked(draftsKey), drafts);
  });
  /** The files whose text came back. */
  const back = new Set<string>();
  /** Each file as it was typed, unsaved, in the text form; one changed on disk meanwhile asks when it is shown. */
  const takeBack = (drafts: Drafts) => {
    for (const [p, d] of Object.entries(drafts)) {
      if (itemOf(p) === undefined) continue;
      back.add(p);
      if (!roots.has(p)) roots.set(p, d.root);
      // They came after this file was shown and typed into: nothing is replaced, the older text is one press away.
      if (dirty(p)) {
        if (lf(held(p)!.text) === lf(d.text)) continue; // told twice
        void snapshot(rootOf(p), p, toDisk(d.text, d.base)).then((r) =>
          notify(r.ok ? `${nameOf(p)}: what was typed before the reload is in its Local history` : `Unsaved edits dropped: ${nameOf(p)}. ${r.why} ${r.fix}`),
        );
        continue;
      }
      if (d.caret) remember(views, p, { selections: [{ anchor: d.caret, head: d.caret }] });
      const file: Doc = { ok: true, text: d.base, edited: true };
      if (up !== p) keepTab(p, { doc: file, base: d.base, text: d.text, stale: d.stale, committed: undefined, gone: false, mode: "file", changes: [], counted: undefined, caret: d.caret });
      else {
        batch(() => {
          gone.set(false);
          mode.set("file");
          show(file);
          put(p, { text: d.text, stale: d.stale });
        });
        void changed(p);
      }
    }
    session.update((s) => ({ ...s, open: [...s.open, ...[...back].filter((p) => !s.open.includes(p))] }));
    setShared(draftsKey(), null);
  };
  // Before the effect that shows a file: it then finds the text in `kept`, and does not read the disk over it.
  effect(() => {
    if (paneId() === undefined) return;
    const drafts = shared<Drafts | null>(draftsKey());
    if (drafts) untracked(() => takeBack(drafts));
  });
  // An item that said unsaved when this view started, with no text come back a second later: the view before could not
  // hand it over (it hung, or crashed). Its dot goes, and it is named.
  effect(() => {
    if (paneId() === undefined) return;
    const said = untracked(me)!.items.filter((i) => i.dirty).map((i) => ({ id: i.id, path: openOf(i).path }));
    if (!said.length) return;
    const t = setTimeout(() => {
      const lost = said.filter((i) => !back.has(i.path));
      if (!lost.length) return;
      for (const i of lost) if (!untracked(() => dirty(i.path))) void desk.self.updateItem(i.id, { dirty: false });
      notify(`Unsaved edits dropped: ${lost.map((i) => nameOf(i.path)).join(", ")}`);
    }, 1000);
    cleanup(() => clearTimeout(t));
  });

  effect(() => {
    if (!asked()) return;
    const t = untracked(target)!;
    // Sessions already known when the tab is restored: the effect above will not run again for it.
    roots.set(t.path, t.root && inside(t.root, t.path) ? t.root : (untracked(() => folderOf(t.path)) ?? t.root));
    pendingCaret = t.line ? { line: t.line - 1, column: 0 } : undefined;
    pendingForm = t.form;
    // The file already shown: its caret moves; another, or one with no Editor yet: it is shown, then placed.
    if (untracked(path) === t.path && ed && pendingCaret) {
      const c = pendingCaret;
      pendingCaret = undefined;
      handed(c);
    } else if (pendingCaret) partAt.delete(t.path); // its lines count from the first part
    if (untracked(path) === t.path && t.form) {
      pendingForm = undefined;
      showForm(t.form);
    }
    void keepView().then(() => session.update((s) => openIn(s, t.path)));
  });

  /** A viewer drew the item in front when the effect last ran. */
  let viewed = false;
  effect(() => {
    const p = path();
    const byViewer = drawn();
    // To a viewer's file or from one, `drawn` changes before `path`, which waits for the place left (`asked`): the file
    // `path` still names is not to be read here for that moment.
    if ((byViewer || viewed) && untracked(target)?.path !== p) return void (viewed = true);
    viewed = byViewer;
    shows++;
    progress.set(undefined);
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
    // Another file ends the comments on a picture, unless it was opened for them.
    marking.set(p && pendingForm === "comment" ? p : null);
    if (pendingForm === "comment") pendingForm = undefined;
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
        counted.set(k.counted);
        gone.set(k.gone);
        mode.set(k.mode);
        bar.set(null);
        caret.set(k.caret);
      });
      changes = k.changes;
      // It may have changed while it was not watched. Untracked: what it reads would run this effect again.
      untracked(() => void changed(p));
    } else {
      batch(() => {
        doc.set(undefined);
        // The text of the file before is in `kept`, or dropped: two large ones are never in memory together.
        base.set("");
        text.set("");
        caret.set(undefined);
      });
      void load(p, true);
    }
    let unwatch: Unwatch | undefined;
    let over = false;
    // The app's copy of a picture never changes, and the node watches no folder of the app's.
    if (!isKept(p))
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
      // A large text is read only: it is not held, and is read again then. Unsaved edits always are.
      const drop = untracked(large) && !untracked(modified);
      keepTab(p, {
        doc: drop ? undefined : untracked(doc),
        base: drop ? "" : untracked(base),
        text: drop ? "" : untracked(text),
        stale: untracked(stale),
        committed: drop ? undefined : untracked(committed),
        gone: untracked(gone),
        mode: untracked(mode),
        changes,
        counted: untracked(counted),
        caret: untracked(caret),
      });
      saver.left(p);
    });
  });

  // ── The two forms ─────────────────────────────────────────────────────────

  const setMode = (m: Mode) => {
    if (untracked(gone) || untracked(doc)?.ok !== true || untracked(mode) === m) return;
    if (m === "changes" && untracked(big)) return notify(`${name()} is over 4 MB: what changed in it is in Changes`);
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

  /** An agent's `files.show-*` for the file shown: its changes, its preview, or the blame or history panel; or its comments, for a picture. */
  function showForm(f: Form) {
    if (f === "comment") return marking.set(untracked(path) ?? null);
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
    if (untracked(big)?.part) return notify(`${name()} is shown by parts: what changed in it is in Changes`);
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

  /** A line handed over (Search, `open-file`): one of the whole file, which a part has only when it is the first. */
  function handed(c: Caret) {
    const b = untracked(big);
    if (!b?.part || (b.part.from === 0 && c.line < b.lines)) return placeCaret(c);
    // Untracked: the effect that hands it over must not follow the file shown.
    notify(`${untracked(name)} is shown by parts: line ${c.line + 1} is not in this one. Lines count from the first part (alt+home).`);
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
      isRead: () => !!doc(),
      big: isBig(),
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
    if (untracked(marking)) return marking.set(null);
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
    const r = lineAt(lineText(), lineCount(), big()?.part ? "part" : "file");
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

  /** alt+m: a comment on the preview's selection while the preview shows, else on the caret's line or the selected lines; on a picture, its Comment. */
  const commentKey = async () => {
    const p = path();
    const i = untracked(image);
    if (p && i) return toggleMarking({ path: p, root: untracked(root) }, i);
    if (!p || showing() !== "file" || untracked(doc)?.ok !== true || untracked(commenting)) return;
    if (untracked(big)) return notify("A file over 4 MB takes no comment: copy the lines into the session instead.");
    const form = isMarkdown(p) ? untracked(md) : "source";
    if (form !== "source" && untracked(picked)?.path === p && askPicked(untracked(text))) return;
    if (form === "preview") return notify("Select text in the preview, then press Comment at it or alt+m.");
    const s = (await ed?.selections())?.at(-1);
    if (!s) return;
    // Under the caret, as the Editor says where it is.
    const box = (await ed.rangeBounds({ start: s.head, end: s.head }))?.[0]?.pageBounds;
    ask({ path: p, root: untracked(root), ...selectedLines(s) }, untracked(text), box && { x: box.origin.x, y: box.origin.y + box.size.height });
  };
  /** The picture shown, when the file is one. */
  const image = computed(() => {
    const d = doc();
    return d?.ok ? d.image : undefined;
  });
  /** The shown file's threads where they stand now: looked for at a save, and as the pointer comes over the + column. */
  const over = signal(0);
  /** The shown file as threads name it: asked of git once the session has a thread. */
  const named = signal<{ path: string; file: string } | undefined>(undefined);
  effect(() => {
    const p = path();
    if (!p || isImage(p) || named()?.path === p) return;
    const a = { path: p, root: root() };
    if (threadsAt(a).length) void threadFile(a).then((file) => p === untracked(path) && named.set({ path: p, file }));
  });
  const mine = computed(() => {
    const p = path();
    const n = named();
    const i = image();
    // The app says what a picture's threads name it.
    if (i) return threads && i.file ? openOn(threads.of(i.session), i.file) : [];
    if (isBig()) return [];
    return p && n?.path === p ? openOn(threadsAt({ path: p, root: root() }), n.file) : [];
  });
  const spots = computed(() => {
    base();
    over();
    return mine().length && doc()?.ok && !image() ? spotsIn(mine(), named()!.file, () => untracked(text)) : [];
  });
  /** The shown picture's comments, by number. */
  const pins = computed(() => {
    const i = image();
    return threads && i?.id ? pinsOn(threads.of(i.session), i.id) : [];
  });
  effect(() => {
    const p = path();
    const i = image();
    if (!p || !i || i.id) return;
    const a = { path: p, root: root() };
    // Asked to open with comments on, and it takes none: say why.
    if (marking() === p) return untracked(() => (marking.set(null), toggleMarking(a, i)));
    // Its session was found after the picture was read (a restored tab, a session started since): asked again.
    const id = sessionFor(a);
    if (id && id !== i.session && PICTURE.test(p) && threads?.picture) untracked(() => void load(p));
  });
  const size = signal({ width: 0, height: 0 });

  const key = (keys: string, run: () => void, when: "always" | "notEditing" = "always") => cleanup(keymap.bind(keys, run, { when }));
  // With the "changed on disk" notice up, the key is its Keep mine.
  key("ctrl+s", () => void save(untracked(stale) ? "mine" : "asked"));
  key("ctrl+shift+s", () => void saveAll());
  // With ctrl, as the save: a bare r is typed into the Editor, which has the keys here.
  key("ctrl+r", reread);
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
  key("alt+pagedown", () => void turnTo("next"));
  key("alt+pageup", () => void turnTo("previous"));
  key("alt+home", () => void turnTo("first"));
  key("alt+end", () => void turnTo("last"));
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
      {reading() && reading()!.path === path() ? <Reading path={path()!} root={root()} session={image()?.session} spots={() => (image() ? pins().map((of) => ({ of })) : spots())} size={size} /> : null}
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
        {/* Takes the keys from the button that asked: enter would press that one again. */}
        {desktop ? <View focusable ref={focused} style={{ width: 1, height: 1, opacity: 0 }} /> : <Muted>enter restore · esc cancel</Muted>}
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
          <Empty text="No recent files" icon="file" />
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
          <Text tooltip={kit.tip(keys)} style={{ fontSize: 12, color: palette.d }}>{label}</Text>
          <View style={{ width: width * 9 }}>{field}</View>
          {says}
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
        <Text style={{ color: tone(said().bad ? "er" : "d2") }}>{said().text && big()?.part ? `${said().text} in this part` : said().text}</Text>
        <Text>{"   "}</Text>
        {option("Aa", "caseSensitive")}
        {option("word", "wholeWord")}
        {option(".*", "regex")}
      </Text>,
      "enter next · shift+enter previous · esc close",
    );
  }

  function lineRow() {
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
        {lineWhy() || `of ${lineCount()}${big()?.part ? " in this part" : ""}`}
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
        {desktop && !untracked(big) ? <PlusColumn editor={() => ed} path={t.path} root={t.root} text={() => untracked(text)} spots={spots} onOver={() => over.update((n) => n + 1)} /> : null}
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
              if (c) handed(c);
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
    const heavy = computed(() => against() === null);
    // Made once per change of `heavy`, as the body is: `dv` is the one shown.
    const form = computed(() => {
      dv = undefined;
      if (heavy())
        return (
          <View style={{ flexGrow: 1, justifyContent: "center" }}>
            <Empty
              text="Too many lines changed to compare the whole file"
              icon="diff"
              action={<Button text="Open in Changes" size="sm" onPress={() => setShared("changes", { path: t.path, at: Date.now() })} />}
            />
          </View>
        );
      return (
        <Diff
          ref={(r: any) => (dv = r)}
          style={{ flexGrow: 1 }}
          oldValue={against() ?? ""}
          newValue={now}
          language={plainDiff() ? undefined : baseName(t.path)}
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
      );
    });
    // A box of its own to fill: the DiffView is as tall as what holds it.
    return <View style={{ flexGrow: 1, flexBasis: 0 }}>{form()}</View>;
  }

  function counts() {
    const s = stats();
    if (!s || against() === null) return null;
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
    const why = (m === "changes" ? plainDiff() : plain()) ? " · no syntax colours: a line is too long" : "";
    const tabs = " · ctrl+w close · ctrl+e recent · alt+←→ back/forward";
    const side = `${isMarkdown(path() ?? "") ? ` · alt+p ${MD_LABEL[nextMd(md())].toLowerCase()}` : ""} · alt+b blame · alt+h history · alt+l local history`;
    if (m === "file" && big()?.part) return `${caretText(caret())}  alt+pgdn/pgup next/previous part · alt+home/end first/last · ctrl+f find · ctrl+g line${tabs}${why}`;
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

  /** Which part of the file is shown, and the way to the others. It wraps in a narrow pane. */
  function partRow(b: Big) {
    const busy = () => turning() === path();
    const to = (text: string, turn: Turn) => <Button text={text} size="sm" disabled={busy() || !canTurn(b, turn)} onPress={() => void turnTo(turn)} />;
    return (
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", flexShrink: 0, ...(desktop ? { gap: 6, paddingHorizontal: 12, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel } : {}) }}>
        <Text style={desktop ? { fontSize: 12, color: palette.d2 } : undefined}>{`${partText(b)}${desktop ? "" : "  "}`}</Text>
        {to("First", "first")}
        {to("Previous", "previous")}
        {to("Next", "next")}
        {to("Last", "last")}
        <Text style={desktop ? { fontSize: 11, color: palette.d } : { color: tone("d") }}>{`${desktop ? "" : "  "}${busy() ? "Reading…" : "Read only"}`}</Text>
      </View>
    );
  }

  /** A file read in parts changed on disk: nothing is edited, so there is nothing to keep. */
  function againNotice(n: string) {
    return (
      <View style={{ flexDirection: "column", flexShrink: 0, gap: desktop ? 6 : 0, padding: desktop ? 8 : 0 }}>
        <Notice kind="at" text={`${n} changed on disk since it was read`} />
        <View style={{ flexDirection: "row" }}>
          <Button text="Read again" size="sm" onPress={reread} />
        </View>
      </View>
    );
  }

  /** A change on disk under unsaved edits: which to keep. */
  function staleNotice(n: string) {
    return (
      <View style={{ flexDirection: "column", flexShrink: 0, gap: desktop ? 6 : 0, padding: desktop ? 8 : 0 }}>
        <Notice
          kind="at"
          text={`${n} changed on disk while you edited it: keep yours (saves over it, ctrl+s) or use the disk's (drops your edits, ctrl+r)${
            inside(root(), path()!) ? "" : ". The disk's version is not kept: it is outside the session's folder."
          }`}
        />
        <View style={{ flexDirection: "row", gap: desktop ? 8 : CW }}>
          <Button text="Keep mine" kind="primary" size="sm" onPress={() => void save("mine")} />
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
          <Empty text="No file open" icon="file" />
        </View>
      ) : (
        <Text>No file open</Text>
      );
    // The folder read tracked only through `rootsFound`: it changes once, when a restored tab's folder is found.
    rootsFound();
    const t: Open = { path: file, root: untracked(root) };
    const n = relative(t.root, t.path);
    const d = doc();
    if (!d) {
      const said = () => `Reading ${n}${progress()?.size ? `: ${mb(progress()!.read)} of ${mb(progress()!.size)} MB` : ""}…`;
      return desktop ? <Text style={{ padding: 16, color: palette.d }}>{said()}</Text> : <Text>{said()}</Text>;
    }
    const deleted = gone();
    if (d.ok && d.image) return <Picture path={t.path} root={t.root} of={d.image} crumb={() => crumbLine(t)} pins={pins} mine={mine} width={() => size().width} />;
    if (!d.ok && !deleted && desktop && cannotShow(d))
      return (
        <View style={{ flexGrow: 1, justifyContent: "center" }}>
          <Empty
            text={cannotShow(d)!}
            icon="file"
            body={`${n}: ${d.why}${tooLarge(d) ? ` ${d.fix}` : ""}`}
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
        {big()?.part ? partRow(big()!) : large() ? <Notice kind="info" text={`${n} is over 2 MB: read only`} /> : null}
        {lossy() ? <Notice kind="info" text="Not UTF-8: shown read-only so saving does not damage it" /> : null}
        {stale() ? (big() ? againNotice(n) : staleNotice(n)) : null}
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
