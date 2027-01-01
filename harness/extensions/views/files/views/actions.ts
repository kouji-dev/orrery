// The Files actions an agent runs: `orrery command run files.<id>` (decision 0188). Each is described here and, the
// same word for word, as `[action.<id>]` in orrery.toml (test/actions.test.ts compares the two). Served by the tree
// (`serveActions`, called from tree.tsx) because that surface is loaded with the app; the editor pane is not, until a
// file is open. What only the pane knows (the text of an unsaved file) is asked of it with `files.pane-save`, which
// the pane describes in code and does not expose. Not exposed either: `files.write`, what another extension's view writes
// a file with (Search's Replace), which must ask for `ui = ["run:files.write"]`.
//
// The session is the asking terminal's (`caller.session`): its folder, never the focused one's. A path is relative to
// that folder, or absolute inside it; one outside it is refused, and so is a session on another machine than the tree
// reads (the one in front's). A refusal throws what went wrong and what to do.
//
// Limits:
// - A file opens in the Files pane of the tab in front, not of the asking session's tab.
// - `files.save` asks the Files pane that holds the file; with two tabs each holding a Files pane, the one that
//   registered its command last answers, and says so when the file is not its own or its edits are in the other.
// - `files.reveal-in-tree` selects the row in the tree, which follows the focused session: for another session it is refused.

import { agents, desk, focused, listDir, run, type Action, type Agent, type Caller, command } from "@getorrery/app";
import {
  badName,
  baseName,
  copyText,
  createFile,
  createFolder,
  EDITOR,
  inside,
  join,
  loadCommitted,
  openInPane,
  openOf,
  parentOf,
  problem,
  removePath,
  renamePath,
  revealPath,
  samePath,
  relative,
  type Done,
  type Form,
  type Problem,
} from "./files";
import { writeOver } from "./history";
import { isMarkdown } from "./markdown";

const TREE = "files.reveal-in-tree";

export const OPEN: Action = {
  id: "files.open",
  title: "Open a file",
  description: "Opens a file of this session's folder in the Files pane, optionally with the caret on a line. The path is relative to the session's folder.",
  input: { path: "string", line: { type: "number", optional: true } },
  returns: { path: "string" },
  exposed: true,
};
export const REVEAL_IN_TREE: Action = {
  id: TREE,
  title: "Show a file in the tree",
  description: "Selects a file or folder in the Files tree and opens the folders above it. The tree must be showing this session's folder.",
  input: { path: "string" },
  returns: { path: "string" },
  exposed: true,
};
export const LIST_OPEN: Action = {
  id: "files.list-open",
  title: "List the open files",
  description: "Lists the files open in Files panes that belong to this session's folder, each with whether it has unsaved edits.",
  returns: { files: "array" },
  exposed: true,
};
export const CLOSE: Action = {
  id: "files.close",
  title: "Close an open file",
  description: "Closes a file open in the Files pane. A file with unsaved edits is refused: save it first.",
  input: { path: "string" },
  returns: { path: "string" },
  exposed: true,
};
export const SAVE: Action = {
  id: "files.save",
  title: "Save an open file",
  description: "Writes the unsaved edits of a file open in the Files pane to disk. Refused for a file changed on disk since it was read, not UTF-8 or too large; saved is false when there was nothing to write.",
  input: { path: "string" },
  returns: { path: "string", saved: "boolean" },
  exposed: true,
};
export const NEW_FILE: Action = {
  id: "files.new-file",
  title: "Create an empty file",
  description: "Creates an empty file in an existing folder of this session's folder. Refused when the name is taken or the folder does not exist.",
  input: { path: "string" },
  returns: { path: "string" },
  exposed: true,
};
export const NEW_FOLDER: Action = {
  id: "files.new-folder",
  title: "Create a folder",
  description: "Creates one folder inside an existing folder of this session's folder. Refused when the name is taken or the parent does not exist.",
  input: { path: "string" },
  returns: { path: "string" },
  exposed: true,
};
export const RENAME: Action = {
  id: "files.rename",
  title: "Rename a file or folder",
  description: "Renames a file or folder in place; name is the new name alone, without a folder. Refused when the name is taken.",
  input: { path: "string", name: "string" },
  returns: { path: "string" },
  exposed: true,
};
export const DELETE: Action = {
  id: "files.delete",
  title: "Delete a file or folder",
  description: "Deletes a file, or a folder with everything in it, for good (no recycle bin). Refused unless confirm is true.",
  input: { path: "string", confirm: "boolean" },
  returns: { path: "string" },
  exposed: true,
};
export const COPY_PATH: Action = {
  id: "files.copy-path",
  title: "Copy a path",
  description: "Puts the absolute path of a file or folder on the clipboard; with no path, the session's folder.",
  input: { path: { type: "string", optional: true } },
  returns: { path: "string" },
  exposed: true,
};
export const REVEAL_IN_MANAGER: Action = {
  id: "files.reveal-in-file-manager",
  title: "Show in the file manager",
  description: "Shows a file or folder in the system's file manager; with no path, the session's folder. Only for a session on this computer.",
  input: { path: { type: "string", optional: true } },
  returns: { path: "string" },
  exposed: true,
};
export const SHOW_CHANGES: Action = {
  id: "files.show-changes",
  title: "Show a file's changes",
  description: "Opens a file in the Files pane as its changes since the last commit. Refused when no commit holds the file.",
  input: { path: "string" },
  returns: { path: "string", view: "string" },
  exposed: true,
};
export const SHOW_PREVIEW: Action = {
  id: "files.show-preview",
  title: "Show a Markdown preview",
  description: "Opens a Markdown file in the Files pane as its rendered preview. Refused for a file that is not Markdown.",
  input: { path: "string" },
  returns: { path: "string", view: "string" },
  exposed: true,
};
export const SHOW_BLAME: Action = {
  id: "files.show-blame",
  title: "Show who changed each line",
  description: "Opens a file in the Files pane with the blame panel beside it: who last changed each line. Refused when no commit holds the file.",
  input: { path: "string" },
  returns: { path: "string", view: "string" },
  exposed: true,
};
export const SHOW_HISTORY: Action = {
  id: "files.show-history",
  title: "Show a file's history",
  description: "Opens a file in the Files pane with the list of the commits that changed it beside it. Refused when no commit holds the file.",
  input: { path: "string" },
  returns: { path: "string", view: "string" },
  exposed: true,
};
/** Every exposed action, in the order orrery.toml lists them. */
export const ACTIONS: Action[] = [
  OPEN, REVEAL_IN_TREE, LIST_OPEN, CLOSE, SAVE, NEW_FILE, NEW_FOLDER, RENAME, DELETE, COPY_PATH, REVEAL_IN_MANAGER,
  SHOW_CHANGES, SHOW_PREVIEW, SHOW_BLAME, SHOW_HISTORY,
];

/** What the pane answers `files.save` with: the pane holds the text, so only it can write it. Not exposed. */
export const PANE_SAVE: Action = {
  id: "files.pane-save",
  title: "Save an open file (the pane's half of files.save)",
  description: "Writes the text a Files pane holds for one open file.",
  input: { path: "string" },
  returns: { path: "string", saved: "boolean" },
};

/**
 * A file written for another view, with the check and the local history of a save. `base` is what that view read, `machine` where; with no
 * `text` nothing is looked at or written: the answer says Files is there. A file left alone answers `why` and `fix`.
 */
export const WRITE: Action = {
  id: "files.write",
  title: "Write a file another view changed",
  description: "Writes a file's whole text while it still holds base, after a copy of it went to local history.",
  input: { root: "string", path: "string", base: "string", text: { type: "string", optional: true }, machine: { type: "string", optional: true } },
  returns: { written: "boolean", why: { type: "string", optional: true }, fix: { type: "string", optional: true } },
};

// ── Helpers ─────────────────────────────────────────────────────────────────

/** An error that says what went wrong and what to do. */
const said = (p: Problem) => new Error(`${p.why} ${p.fix}`.trim());
const must = (d: Done) => {
  if (!d.ok) throw said(d);
};

export interface Session {
  id: string;
  root: string;
  machine: string;
}

/** The session the call is for: the asking terminal's, else the focused one; an unknown or absent one is refused. */
export function sessionOf(caller: Caller, list: readonly Agent[] = agents(), front: Agent | null | undefined = focused()): Session {
  if (caller.session) {
    const a = list.find((x) => x.id === caller.session);
    if (!a) throw new Error(`No session ${caller.session} is open in this Orrery window. Run it from the terminal of a session this window shows.`);
    return { id: a.id, root: a.cwd, machine: a.machine };
  }
  if (!front) throw new Error("No session is focused. Run it from a session's terminal (it sets ORRERY_SESSION), or focus a session, then run it again.");
  return { id: front.id, root: front.cwd, machine: front.machine };
}

/** `sessionOf`, for what reads or writes the disk here: the tree's calls run on the machine of the session in front. */
function onDisk(caller: Caller): Session {
  const s = sessionOf(caller);
  const at = focused()?.machine;
  if (at && at !== s.machine) throw new Error(`Session ${s.id} runs on ${s.machine}, but Files reads on the focused session's machine (${at}). Focus a session on ${s.machine}, then run it again.`);
  return s;
}

const ABSOLUTE = /^([A-Za-z]:[\\/]|[\\/])/;

/** `path` as an absolute path inside `root`: relative ones start there. Outside (or `..`) is refused; `root` itself only when `rootOk`. */
export function resolvePath(root: string, path: string, rootOk = false): string {
  if (!path.trim() || path.includes("\0")) throw new Error("The path is empty. Pass a path relative to the session's folder.");
  const sep = root.includes("\\") && !root.includes("/") ? "\\" : "/";
  const clean = path.trim().replace(/[\\/]+$/, "");
  const abs = ABSOLUTE.test(clean) ? clean : join(root, clean.replace(/^\.([\\/]|$)/, "").replace(/[\\/]/g, sep));
  if (rootOk && samePath(abs, root)) return root;
  if (!inside(root, abs)) throw new Error(`${path} is outside the session's folder. Files works only inside ${root}: pass a path relative to it.`);
  return abs;
}

/** The entry `abs` is in its folder, or none; a folder that cannot be read is refused with why. */
async function entryOf(abs: string) {
  const r = await listDir(parentOf(abs));
  if (!r.ok) throw said(problem(r));
  const name = baseName(abs).toLowerCase();
  return r.value.find((e) => e.name.toLowerCase() === name);
}

/** The file `abs` is, or a refusal saying it is missing or a folder. */
async function fileAt(root: string, abs: string, path: string) {
  const e = await entryOf(abs);
  if (!e) throw new Error(`${relative(root, abs)} does not exist (${path}). Check the name, or list the folder from the session's terminal.`);
  if (e.kind === "dir") throw new Error(`${relative(root, abs)} is a folder. Pass a file.`);
  return e;
}

/** The open item for `path` in a Files pane, and its pane. */
function openItem(path: string) {
  for (const pane of desk.findPanes({ kind: EDITOR })) {
    const item = pane.items.find((i) => samePath(openOf(i).path, path));
    if (item) return { pane, item };
  }
  return undefined;
}

/** What the tree gives the actions: the folder it shows, and rows to select and read again. */
export interface TreeHooks {
  shown(): string | undefined;
  reveal(path: string): void;
  changed(dir: string): void;
}

const siblings = async (dir: string, what: string) => {
  const r = await listDir(dir);
  if (!r.ok) throw new Error(`${what}: ${problem(r).why} If the folder does not exist yet, make it first with files.new-folder.`);
  return r.value.map((e) => e.name);
};

// ── The handlers ────────────────────────────────────────────────────────────

/** Described and served; the handlers read the call's session. Returns what stops them. */
export function serveActions(tree: TreeHooks): () => void {
  const on = <I extends Record<string, unknown>, R>(a: Action, h: (input: I, caller: Caller) => R | Promise<R>) => command<I, R>(a, h);
  const show = (a: Action, form: Form, view: string) =>
    on<{ path: string }, { path: string; view: string }>(a, async ({ path }, caller) => {
      const s = onDisk(caller);
      const abs = resolvePath(s.root, path);
      await fileAt(s.root, abs, path);
      if (form === "preview" && !isMarkdown(abs)) throw new Error(`${relative(s.root, abs)} is not a Markdown file (.md, .markdown). Open it with files.open instead.`);
      if (form !== "preview" && (await loadCommitted(abs)) === undefined)
        throw new Error(`No commit holds ${relative(s.root, abs)}: it is new, binary, over 4 MB or outside a git repository, so there is nothing to compare. Open it with files.open instead.`);
      const why = await openInPane(abs, s.root, undefined, form);
      if (why) throw new Error(why);
      return { path: abs, view };
    });

  const stops = [
    on<{ path: string; line?: number }, { path: string }>(OPEN, async ({ path, line }, caller) => {
      const s = onDisk(caller);
      const abs = resolvePath(s.root, path);
      await fileAt(s.root, abs, path);
      if (line !== undefined && !(Number.isInteger(line) && line >= 1)) throw new Error("line counts from 1. Pass a whole number, or leave it out.");
      const why = await openInPane(abs, s.root, line);
      if (why) throw new Error(why);
      return { path: abs };
    }),

    on<{ path: string }, { path: string }>(REVEAL_IN_TREE, async ({ path }, caller) => {
      const s = onDisk(caller);
      const abs = resolvePath(s.root, path);
      const shown = tree.shown();
      if (!shown || !samePath(shown, s.root))
        throw new Error(`The Files tree shows ${shown ?? "no folder"}, not ${s.root}. Focus this session's tab in the app, then run it again.`);
      if (!(await entryOf(abs))) throw new Error(`${relative(s.root, abs)} does not exist. Check the name, then run it again.`);
      tree.reveal(abs);
      return { path: abs };
    }),

    on<Record<string, never>, { files: { path: string; unsaved: boolean }[] }>(LIST_OPEN, (_input, caller) => {
      const s = sessionOf(caller);
      const files = desk
        .findPanes({ kind: EDITOR })
        .flatMap((p) => p.items.map((i) => ({ path: openOf(i).path, unsaved: !!i.dirty })))
        .filter((f) => inside(s.root, f.path));
      return { files };
    }),

    on<{ path: string }, { path: string }>(CLOSE, async ({ path }, caller) => {
      const s = sessionOf(caller);
      const abs = resolvePath(s.root, path);
      const found = openItem(abs);
      if (!found) throw new Error(`${relative(s.root, abs)} is not open in a Files pane. List the open files with files.list-open.`);
      if (found.item.dirty) throw new Error(`${relative(s.root, abs)} has unsaved edits. Save it first with files.save, then close it.`);
      const r = await desk.closeItem(found.pane.id, found.item.id);
      if (!r.ok) throw said(problem(r, "Close it in the pane's tab strip instead."));
      return { path: abs };
    }),

    on<{ path: string }, { path: string; saved: boolean }>(SAVE, async ({ path }, caller) => {
      const s = sessionOf(caller);
      const abs = resolvePath(s.root, path);
      if (!openItem(abs)) throw new Error(`${relative(s.root, abs)} is not open in a Files pane, so there is nothing unsaved. Open it with files.open first.`);
      const r = await run(PANE_SAVE.id, { path: abs });
      if (r.ok) return r.value as { path: string; saved: boolean };
      throw said(problem(r, "Open the file's tab in the app so its pane loads, then run it again."));
    }),

    on<{ root: string; path: string; base: string; text?: string; machine?: string }, { written: boolean; why?: string; fix?: string }>(WRITE, async ({ root, path, base, text, machine }) => {
      const abs = resolvePath(root, path);
      if (text === undefined) return { written: false };
      // The tree's calls run on the focused session's machine.
      const here = focused()?.machine;
      if (machine && here && machine !== here) return { written: false, why: `It is on ${machine}, and the session in front is on ${here}.`, fix: `Bring a session of ${machine} in front, then try again.` };
      const unsaved = desk.findPanes({ kind: EDITOR }).some((p) => p.items.some((i) => i.dirty && samePath(openOf(i).path, abs)));
      if (unsaved) return { written: false, why: "It has unsaved edits in Files.", fix: "Save or close it there first." };
      const r = await writeOver(root, abs, base, text);
      return r.ok ? { written: true } : { written: false, why: r.why, fix: r.fix };
    }),

    on<{ path: string }, { path: string }>(NEW_FILE, async ({ path }, caller) => {
      const s = onDisk(caller);
      const abs = resolvePath(s.root, path);
      const dir = parentOf(abs);
      const why = badName(baseName(abs), await siblings(dir, `Cannot read ${relative(s.root, dir)}`));
      if (why) throw new Error(why);
      must(await createFile(s.root, dir, baseName(abs)));
      tree.changed(dir);
      return { path: abs };
    }),

    on<{ path: string }, { path: string }>(NEW_FOLDER, async ({ path }, caller) => {
      const s = onDisk(caller);
      const abs = resolvePath(s.root, path);
      const dir = parentOf(abs);
      const why = badName(baseName(abs), await siblings(dir, `Cannot read ${relative(s.root, dir)}`));
      if (why) throw new Error(why);
      must(await createFolder(s.root, dir, baseName(abs)));
      tree.changed(dir);
      return { path: abs };
    }),

    on<{ path: string; name: string }, { path: string }>(RENAME, async ({ path, name }, caller) => {
      const s = onDisk(caller);
      const abs = resolvePath(s.root, path);
      if (!(await entryOf(abs))) throw new Error(`${relative(s.root, abs)} does not exist. Check the name, then run it again.`);
      const others = (await siblings(parentOf(abs), "Cannot read its folder")).filter((n) => n !== baseName(abs));
      const why = badName(name, others);
      if (why) throw new Error(why);
      must(await renamePath(s.root, abs, name));
      tree.changed(parentOf(abs));
      return { path: join(parentOf(abs), name.trim()) };
    }),

    on<{ path: string; confirm: boolean }, { path: string }>(DELETE, async ({ path, confirm }, caller) => {
      const s = onDisk(caller);
      const abs = resolvePath(s.root, path);
      if (confirm !== true)
        throw new Error(`Deleting ${relative(s.root, abs)} cannot be undone: a folder goes with everything in it, and there is no recycle bin. Run it again with confirm set to true if you mean it.`);
      if (!(await entryOf(abs))) throw new Error(`${relative(s.root, abs)} does not exist. Check the name, then run it again.`);
      must(await removePath(s.root, abs));
      tree.changed(parentOf(abs));
      return { path: abs };
    }),

    on<{ path?: string }, { path: string }>(COPY_PATH, async ({ path }, caller) => {
      const s = sessionOf(caller);
      const abs = path ? resolvePath(s.root, path, true) : s.root;
      must(await copyText(abs));
      return { path: abs };
    }),

    on<{ path?: string }, { path: string }>(REVEAL_IN_MANAGER, async ({ path }, caller) => {
      const s = sessionOf(caller);
      if (s.machine !== "local") throw new Error(`The file manager opens on this computer only, and this session runs on ${s.machine}. Use files.open to see the file in the app.`);
      onDisk(caller);
      const abs = path ? resolvePath(s.root, path, true) : s.root;
      must(await revealPath(abs));
      return { path: abs };
    }),

    show(SHOW_CHANGES, "changes", "changes"),
    show(SHOW_PREVIEW, "preview", "preview"),
    show(SHOW_BLAME, "blame", "blame"),
    show(SHOW_HISTORY, "history", "history"),
  ];
  return () => stops.forEach((stop) => stop());
}
