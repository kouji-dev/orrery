/**
 * The one model behind every changed-file list (working tree, a commit, a compare, a session): rows
 * for a tree or a flat list. Folders carry the aggregate of everything below them (±lines, and the
 * state when every descendant shares one), single-child folder chains collapse into one row
 * (`src/webhooks`), folders sort before files, both alphabetically.
 */

/** A changed file. `status` is the VCS letter: A M D R C U ? ! (M when unset; `""` = unchanged, no letter: a file browser). */
export interface ChangedFile {
  path: string;
  status?: string;
  add?: number;
  del?: number;
  /** R: the path before the move. */
  from?: string;
}

export type FileListMode = "tree" | "flat";

/** Same file row data (path, letter, counts, rename source). */
export function sameChangedFile(a: ChangedFile, b: ChangedFile): boolean {
  return a === b || (a.path === b.path && a.status === b.status && a.add === b.add && a.del === b.del && a.from === b.from);
}

/**
 * Two file lists with the same rows, in the same order. A host that rebuilds its list on every
 * poll or stream frame hands the list an equal array: with this as a signal's `equal`, nothing
 * downstream recomputes and no row re-renders.
 */
export function sameChangedFiles(a: readonly ChangedFile[], b: readonly ChangedFile[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (!sameChangedFile(a[i]!, b[i]!)) return false;
  return true;
}

/** Same visible rows (what `fileRows` gives): the list's `@for` then has nothing to update. */
export function sameRows(a: readonly FileRow[], b: readonly FileRow[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const x = a[i]!;
    const y = b[i]!;
    if (x.kind !== y.kind || x.path !== y.path || x.name !== y.name || x.depth !== y.depth || x.dir !== y.dir || x.state !== y.state || x.add !== y.add || x.del !== y.del) return false;
    if ((x.file || y.file) && !(x.file && y.file && sameChangedFile(x.file, y.file))) return false;
  }
  return true;
}

export interface FileRow {
  kind: "dir" | "file";
  /** Folder rows: the deepest folder of a collapsed chain. */
  path: string;
  /** What the row shows: a file name, a folder chain (`src/webhooks`), or in flat mode the file name. */
  name: string;
  depth: number;
  /** Files: the parent folder (flat mode shows it after the name). */
  dir: string;
  file?: ChangedFile;
  /** Files: their letter (M when unset). Folders: the uniform letter of everything below, or "". */
  state: string;
  add: number;
  del: number;
}

interface Dir {
  name: string;
  path: string;
  dirs: Map<string, Dir>;
  files: { name: string; f: ChangedFile }[];
}

const parentOf = (p: string) => {
  const i = p.lastIndexOf("/");
  return i > 0 ? p.slice(0, i) : "";
};

/** The visible rows: folders collapsed in `collapsed` hide what is under them. */
export function fileRows(files: readonly ChangedFile[], mode: FileListMode = "tree", collapsed: ReadonlySet<string> = new Set()): FileRow[] {
  if (mode === "flat") {
    return files.map((f) => ({
      kind: "file",
      path: f.path,
      name: f.path.slice(f.path.lastIndexOf("/") + 1),
      depth: 0,
      dir: parentOf(f.path),
      file: f,
      state: f.status ?? "M",
      add: f.add ?? 0,
      del: f.del ?? 0,
    }));
  }
  const root: Dir = { name: "", path: "", dirs: new Map(), files: [] };
  for (const f of files) {
    const parts = f.path.split("/");
    let node = root;
    parts.slice(0, -1).forEach((p, i) => {
      if (!node.dirs.has(p)) node.dirs.set(p, { name: p, path: parts.slice(0, i + 1).join("/"), dirs: new Map(), files: [] });
      node = node.dirs.get(p)!;
    });
    node.files.push({ name: parts[parts.length - 1]!, f });
  }
  const out: FileRow[] = [];
  const all = (n: Dir): ChangedFile[] => [...n.files.map((x) => x.f), ...[...n.dirs.values()].flatMap(all)];
  const walk = (node: Dir, depth: number) => {
    for (const d of [...node.dirs.values()].sort((a, b) => a.name.localeCompare(b.name))) {
      let dd = d;
      let name = d.name;
      while (dd.files.length === 0 && dd.dirs.size === 1) {
        dd = dd.dirs.values().next().value!;
        name += "/" + dd.name;
      }
      const below = all(dd);
      const states = new Set(below.filter((x) => x.status !== "").map((x) => x.status ?? "M"));
      out.push({
        kind: "dir",
        path: dd.path,
        name,
        depth,
        dir: parentOf(d.path),
        state: states.size === 1 ? [...states][0]! : "",
        add: below.reduce((t, x) => t + (x.add ?? 0), 0),
        del: below.reduce((t, x) => t + (x.del ?? 0), 0),
      });
      if (!collapsed.has(dd.path)) walk(dd, depth + 1);
    }
    for (const x of [...node.files].sort((a, b) => a.name.localeCompare(b.name))) {
      out.push({ kind: "file", path: x.f.path, name: x.name, depth, dir: parentOf(x.f.path), file: x.f, state: x.f.status ?? "M", add: x.f.add ?? 0, del: x.f.del ?? 0 });
    }
  };
  walk(root, 0);
  return out;
}

/** The files in the order the tree shows them (all folders open): what next / previous file walk. */
export function fileOrder(files: readonly ChangedFile[], mode: FileListMode = "tree"): string[] {
  return fileRows(files, mode).filter((r) => r.kind === "file").map((r) => r.path);
}

export type TreeKey = "ArrowDown" | "ArrowUp" | "Home" | "End" | "ArrowRight" | "ArrowLeft" | "Enter" | " ";

/** What a key does on the focused row: move the focus, toggle a folder, or open a file. */
export type TreeMove = { focus: string } | { toggle: string } | { open: string } | null;

/** The tree's keyboard model, pure: ↑ ↓ Home End move, → opens / steps in, ← closes / goes to the parent, Enter / Space opens. */
export function treeKey(rows: readonly FileRow[], focus: string | null, key: string, collapsed: ReadonlySet<string>): TreeMove {
  if (!rows.length) return null;
  const i = Math.max(0, rows.findIndex((r) => r.path === focus));
  const r = rows[i]!;
  const at = (j: number) => (j >= 0 && j < rows.length ? { focus: rows[j]!.path } : null);
  switch (key) {
    case "ArrowDown":
      return at(focus === null ? 0 : i + 1);
    case "ArrowUp":
      return at(i - 1);
    case "Home":
      return at(0);
    case "End":
      return at(rows.length - 1);
    case "ArrowRight":
      return r.kind === "dir" && collapsed.has(r.path) ? { toggle: r.path } : at(i + 1);
    case "ArrowLeft":
      if (r.kind === "dir" && !collapsed.has(r.path)) return { toggle: r.path };
      for (let j = i - 1; j >= 0; j--) if (rows[j]!.kind === "dir" && rows[j]!.depth < r.depth) return at(j);
      return null;
    case "Enter":
    case " ":
      return r.kind === "dir" ? { toggle: r.path } : { open: r.path };
    default:
      return null;
  }
}
