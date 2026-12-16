// The shell's right-click menus, as data: which items a session, a folder, a tab or a pane's tab offers, in order, with
// their icon (the house rule: an icon, then the text) and whether they can be chosen now. No drawing and no
// imports (node runs it as it is, `menus.test.ts`); `bits.tsx` opens a list as the kit's drawn menu (`openMenu`).

export interface Item {
  id: string;
  label: string;
  /** A kit icon's name (`ICON_PATHS`). */
  icon: string;
  /** Its shortcut, shown dim at the right. */
  keys?: string;
  /** It removes or stops something: in the error colour. */
  danger?: boolean;
  disabled?: boolean;
  /** A check mark: the choice that holds now. */
  checked?: boolean;
  /** Its items: a submenu. */
  sub?: Entry[];
  /** Greyed but pressable: an added item whose extension is stopped (it says how to start it). */
  dim?: boolean;
  /** An item an extension added (decision 0190): what choosing it runs; `bits.tsx`'s `popup` runs it. */
  run?: Run;
}
export type Entry = Item | "sep";

// ── Named menus (decision 0190) ────────────────────────────────────────────────────────────────────────────────
// Every app menu has a name and a subject: the typed thing pressed, whose fields an added item's action is given
// (only the ones it takes). `?` marks a field a subject may lack. Mirrors `APP_SUBJECTS` in app/src/menus.rs, which
// checks each `[[menu]]` item against it; a change lands in both.

/** The app's menus by name, each with its subject's fields. */
export const MENUS = {
  /** A session, on its tab's menu (decision 0179): its name, state, folder, directory, launcher id, machine. */
  "app.session": ["session", "state", "folder?", "dir?", "agent?", "machine?"],
  /** A folder of sessions: a sidebar row, a top-bar tab. */
  "app.folder": ["folder"],
  /** A tab of the strip: its id, title, what it holds (`session`, `group`, `view`), its session when it is one alone. */
  "app.tab": ["tab", "name", "kind", "session?"],
  /** A view's tab in a side or bottom pane: its key (`<ext>:<surface>`), extension and title. */
  "app.pane-tab": ["view", "ext", "title"],
  /** A strip's overflow: the ids it lists, the one shown. */
  "app.overflow": ["items", "shown?"],
  /** The caret beside New session: nothing pressed. */
  "app.caret": [],
} as const;
export type MenuName = keyof typeof MENUS;
export type Subject = Record<string, unknown>;

/** An item an extension adds to a named menu (`[[menu]]`), as the host lists it (`orrery.menuItems`). */
export interface Added {
  menu: string;
  ext: string;
  extTitle: string;
  title: string;
  icon: string;
  action: string;
  /** The input fields its action takes: the ones filled from the subject. */
  input: string[];
  when?: string | null;
  /** Its extension is turned off. */
  stopped?: boolean;
}
/** What choosing an added item runs: its action, with the subject's fields it takes, for a menu caller. */
export interface Run {
  action: string;
  input: Subject;
  menu: string;
  ext: string;
  extTitle: string;
  stopped: boolean;
}

const added: { items: Added[]; stopped: Set<string> } = { items: [], stopped: new Set() };
/** The items the host lists (`orrery.menuItems`), and the extensions whose views all stopped. */
export function setAdded(items: Added[] | null, stopped?: string[]) {
  if (items) added.items = items;
  if (stopped) added.stopped = new Set(stopped);
}

/**
 * A fixed `when` (decision 0190 §3) holds when a text field of the subject is it, or is a path ending in `.<when>`
 * (a file type). No `when`: always.
 * shortcut: one word matched against every text field; a `field=value` form if two fields ever clash.
 */
export function whenHolds(when: string | null | undefined, subject: Subject): boolean {
  if (!when) return true;
  return Object.values(subject).some((v) => typeof v === "string" && (v === when || v.toLowerCase().endsWith(`.${when.toLowerCase()}`)));
}

/**
 * The added group of `menus` (each a name and its subject, drawn as one menu): one rule, then every item extensions
 * add to them, icon then text, in the order the host lists the extensions; an item on two of them (`app.*`) once.
 * Nothing when none.
 */
export function addedGroup(...menus: [MenuName | string, Subject][]): Entry[] {
  const items: Item[] = [];
  for (const [menu, subject] of menus)
    for (const a of added.items) {
      if (a.menu !== menu || !whenHolds(a.when, subject) || items.some((i) => i.run!.action === a.action && i.label === a.title)) continue;
      const stopped = !!a.stopped || added.stopped.has(a.ext);
      const input = Object.fromEntries(a.input.filter((k) => subject[k] !== undefined && subject[k] !== null).map((k) => [k, subject[k]]));
      items.push({
        id: `added:${items.length}`,
        label: a.title,
        icon: a.icon || "puzzle",
        ...(stopped ? { keys: "stopped", dim: true } : {}),
        run: { action: a.action, input, menu, ext: a.ext, extTitle: a.extTitle || a.ext, stopped },
      });
    }
  return items.length ? ["sep", ...items] : [];
}

/**
 * A session's row (the rail, a folder's popover): `folder` is the one it is in, `folders` every folder; `stopped` its
 * terminal does not run; `canContinue` its launcher picks up its last conversation (an agent session only).
 */
export function sessionMenu(s: { folder?: string; folders: string[]; stopped: boolean; canContinue?: boolean }): Entry[] {
  return [
    { id: "open", label: "Open in a new tab", icon: "plus" },
    { id: "beside", label: "Open beside the current one", icon: "columns" },
    "sep",
    { id: "rename", label: "Rename", icon: "edit", keys: "F2" },
    { id: "edit", label: "Edit session…", icon: "settings" },
    {
      id: "move",
      label: "Move to folder",
      icon: "folder",
      sub: [
        ...s.folders.map((f) => ({ id: `move:${f}`, label: f, icon: "folder", checked: s.folder === f })),
        "sep",
        { id: "move-new", label: "New folder…", icon: "plus" },
      ],
    },
    "sep",
    ...(s.stopped
      ? [{ id: "start", label: "Start session", icon: "play" }, ...(s.canContinue ? [{ id: "continue", label: "Continue last conversation", icon: "history" }] : [])]
      : [{ id: "stop", label: "Stop session", icon: "stop", danger: true }]),
    { id: "delete", label: "Delete session…", icon: "trash", danger: true },
  ];
}

/**
 * `app.folder`: a folder's row. Deleting it leaves its sessions, in no folder. Given the folder's name, what
 * extensions add follows (without it, the owner's items alone).
 */
export function folderMenu(folder?: string): Entry[] {
  return [
    { id: "new-here", label: "New session here…", icon: "plus" },
    { id: "rename", label: "Rename", icon: "rename", keys: "F2" },
    { id: "dedupe", label: "Remove duplicate sessions", icon: "copy" },
    "sep",
    { id: "delete", label: "Delete folder", icon: "trash", danger: true },
    ...(folder === undefined ? [] : addedGroup(["app.folder", { folder }])),
  ];
}

/** `app.caret`: the caret beside New session: the one fast path, and a folder. */
export function caretMenu(): Entry[] {
  return [
    { id: "shell", label: "Shell in ~", icon: "terminal" },
    { id: "folder", label: "New folder", icon: "folder" },
    ...addedGroup(["app.caret", {}]),
  ];
}

/** `app.overflow`: a strip's overflow button: every tab, in order, the shown one checked; an entry's id is its tab's. */
export function overflowMenu(tabs: { id: string; name: string; kind: "file" | "view" | "group" | "session" | "folder" }[], shown: string | null): Entry[] {
  const icon = { file: "file", view: "panel", group: "columns", session: "terminal", folder: "folder" } as const;
  return [
    ...tabs.map((t) => ({ id: t.id, label: t.name, icon: icon[t.kind], checked: t.id === shown })),
    ...addedGroup(["app.overflow", { items: tabs.map((t) => t.id), shown: shown ?? undefined }]),
  ];
}

/** The top bar's tab `i` of `n` (IDE mode). */
export function tabMenu(i: number, n: number): Entry[] {
  return [
    { id: "close", label: "Close", icon: "close" },
    { id: "close-others", label: "Close others", icon: "x", disabled: n < 2 },
    { id: "close-right", label: "Close to the right", icon: "arrow-right", disabled: i >= n - 1 },
    "sep",
    { id: "move-left", label: "Move left", icon: "arrow-left", disabled: i <= 0 },
    { id: "move-right", label: "Move right", icon: "arrow-right", disabled: i >= n - 1 },
  ];
}

/** `app.pane-tab`: a side or bottom pane's view tab (`view` its key). */
export function paneTabMenu(v?: { view: string; ext: string; title: string }): Entry[] {
  return [
    { id: "hide", label: "Hide this view", icon: "eye-off" },
    { id: "reload", label: "Reload", icon: "refresh" },
    ...(v ? addedGroup(["app.pane-tab", v]) : []),
  ];
}

/**
 * The added group of a strip tab's menu (`app.tab`), with its session's (`app.session`) when it is one session
 * alone: one group under one rule, as the menu is one.
 */
export function tabAdded(tab: { tab: string; name: string; kind: string; session?: string }, session?: Subject): Entry[] {
  return addedGroup(["app.tab", tab], ...(session ? [["app.session", session] as [string, Subject]] : []));
}

/** The tabs Close others / Close to the right take, last first: closing one never moves the ones still to close. */
export function closeSet(n: number, i: number, which: "others" | "right"): number[] {
  const out: number[] = [];
  for (let k = n - 1; k >= 0; k--) if (which === "right" ? k > i : k !== i) out.push(k);
  return out;
}

/** Tab `i` moved by `by` (-1 or 1): the new order, and where the shown tab (`active`) is now; null at an end. */
export function move<T>(list: readonly T[], active: number, i: number, by: number): { list: T[]; active: number } | null {
  const j = i + by;
  if (i < 0 || i >= list.length || j < 0 || j >= list.length) return null;
  const out = list.slice();
  [out[i], out[j]] = [out[j], out[i]];
  return { list: out, active: active === i ? j : active === j ? i : active };
}

/** Closing the tab asks first: an agent that works, waits for the person or reports no state (`closeTab`'s rule). */
export const closeAsks = (kind: string, status: string) => kind === "agent" && ["running", "working", "needs-you"].includes(status);

/** "1 agent" / "3 agents". */
export const agents = (n: number) => `${n} agent${n === 1 ? "" : "s"}`;
/** "1 session" / "3 sessions". */
export const sessionsWord = (n: number) => `${n} session${n === 1 ? "" : "s"}`;

export function selfCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  const items = (l: Entry[]) => l.filter((e): e is Item => e !== "sep");
  const off = (l: Entry[]) => items(l).filter((e) => e.disabled).map((e) => e.id);
  // Every item leads with an icon, a submenu's too.
  const shell = sessionMenu({ folder: "pay", folders: ["pay", "infra"], stopped: true });
  const ids = (l: Entry[]) => items(l).map((e) => e.id);
  for (const l of [shell, items(shell)[4].sub!, folderMenu(), caretMenu(), tabMenu(0, 1), paneTabMenu()])
    for (const e of items(l)) if (!e.icon || !e.label) throw new Error(`no icon or label: ${e.id}`);
  eq(items(items(shell)[4].sub!).map((e) => [e.id, !!e.checked]), [["move:pay", true], ["move:infra", false], ["move-new", false]], "the folder it is in, checked");
  eq(ids(shell), ["open", "beside", "rename", "edit", "move", "start", "delete"], "a stopped shell: Start, no Continue");
  const over = items(overflowMenu([{ id: "a", name: "a", kind: "session" }, { id: "f", name: "x.ts", kind: "file" }, { id: "g", name: "Git graph", kind: "view" }], "f"));
  eq(over.map((e) => [e.id, e.icon, !!e.checked]), [["a", "terminal", false], ["f", "file", true], ["g", "panel", false]], "the overflow: every tab, its icon, the shown checked");
  eq(ids(sessionMenu({ folders: [], stopped: true, canContinue: true })).slice(5), ["start", "continue", "delete"], "a stopped agent that can continue");
  eq(ids(sessionMenu({ folders: [], stopped: false, canContinue: true })).slice(5), ["stop", "delete"], "a running one: Stop");
  eq([items(shell).at(-1)!.label, items(shell).at(-1)!.danger, items(folderMenu()).at(-1)!.danger, items(shell)[2].keys], ["Delete session…", true, true, "F2"], "the removing items in the error colour; Rename's key");
  eq(off(tabMenu(0, 1)), ["close-others", "close-right", "move-left", "move-right"], "one tab");
  eq(off(tabMenu(1, 3)), [], "middle tab");
  eq(off(tabMenu(2, 3)), ["close-right", "move-right"], "last tab");
  eq(closeSet(4, 1, "others"), [3, 2, 0], "others, last first");
  eq(closeSet(4, 1, "right"), [3, 2], "to the right");
  eq(closeSet(4, 3, "right"), [], "nothing right of the last");
  eq(move(["a", "b", "c"], 0, 0, 1), { list: ["b", "a", "c"], active: 1 }, "the shown tab follows its move");
  eq(move(["a", "b", "c"], 1, 0, 1), { list: ["b", "a", "c"], active: 0 }, "the neighbour shown stays shown");
  eq(move(["a", "b", "c"], 2, 0, 1)!.active, 2, "another tab shown: unmoved");
  eq(move(["a", "b"], 0, 0, -1), null, "no move past the start");
  eq(move(["a", "b"], 0, 1, 1), null, "no move past the end");
  eq([agents(1), agents(3), sessionsWord(1), sessionsWord(0)], ["1 agent", "3 agents", "1 session", "0 sessions"], "plural");
  eq([closeAsks("agent", "working"), closeAsks("agent", "idle"), closeAsks("orrery", "working"), closeAsks("view", "running")], [true, false, false, false], "who asks first");

  // Named menus (decision 0190): the added group sits last, under one rule, icon then text, input from the subject.
  eq(Object.keys(MENUS), ["app.session", "app.folder", "app.tab", "app.pane-tab", "app.overflow", "app.caret"], "the six app menus");
  const was = { ...added };
  const pr = (o: Partial<Added>): Added => ({ menu: "app.folder", ext: "pr", extTitle: "Pull requests", title: "Open its pull requests", icon: "git", action: "pr.prs", input: ["folder"], ...o });
  setAdded([pr({}), pr({ title: "About", icon: "", action: "pr.about", input: [] }), pr({ menu: "app.caret", action: "pr.about", input: [] }), pr({ menu: "app.tab", action: "pr.rs", when: "rs", input: [] })], []);
  const f = folderMenu("infra");
  eq(ids(f).slice(-2), ["added:0", "added:1"], "the added items last");
  eq(f[f.length - 3], "sep", "under one rule");
  eq(items(f).slice(-2).map((e) => [e.label, e.icon, e.run!.input]), [["Open its pull requests", "git", { folder: "infra" }], ["About", "puzzle", {}]], "icon then text; a missing icon is a generic one; input from the subject");
  eq(ids(folderMenu()), ["new-here", "rename", "dedupe", "delete"], "no folder given: the owner's items alone");
  eq(ids(caretMenu()), ["shell", "folder", "added:0"], "the caret's");
  eq(ids(paneTabMenu()), ["hide", "reload"], "nothing added: no rule");
  eq(paneTabMenu().includes("sep"), false, "nothing added: no rule");
  eq(ids(tabAdded({ tab: "t1", name: "x.rs", kind: "view" })), ["added:0"], "`when` holds for a .rs");
  eq(tabAdded({ tab: "t1", name: "x.ts", kind: "view" }), [], "`when` holds not");
  setAdded(null, ["pr"]);
  eq([items(folderMenu("infra")).at(-1)!.keys, items(folderMenu("infra")).at(-1)!.dim, items(folderMenu("infra")).at(-1)!.run!.stopped], ["stopped", true, true], "a stopped extension's item says so");
  setAdded(was.items, [...was.stopped]);
}
