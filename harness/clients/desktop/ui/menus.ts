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

/** Why an item is off on what a repository's file sets, in the item's dim text. */
export const REPO_OFF = "set by the repository";
const theirs = (workspace?: boolean) => (workspace ? { disabled: true, keys: REPO_OFF } : {});

/** Start and Continue, or Stop. `away`: its machine, while it is not connected: they are off, under Reconnect. */
export function runEntries(s: { stopped: boolean; canContinue?: boolean; away?: string }): Entry[] {
  const off = s.away ? { disabled: true, keys: "not connected" } : {};
  return [
    ...(s.away ? [{ id: "reconnect", label: `Reconnect ${s.away}`, icon: "refresh" }] : []),
    ...(s.stopped
      ? [{ id: "start", label: "Start session", icon: "play", ...off }, ...(s.canContinue ? [{ id: "continue", label: "Continue last conversation", icon: "history", ...off }] : [])]
      : [{ id: "stop", label: "Stop session", icon: "stop", danger: true, ...off }]),
  ];
}

/**
 * A session's row (the rail, a folder's popover): `folder` is the one it is in, `folders` every folder; `stopped` its
 * terminal does not run; `canContinue` its launcher picks up its last conversation (an agent session only);
 * `workspace`: a session a repository's config-ade.toml sets, whose line the window cannot write; `agent`: the
 * person's agent can describe it (`describeItem`).
 */
export function sessionMenu(s: { folder?: string; folders: string[]; stopped: boolean; canContinue?: boolean; away?: string; workspace?: boolean; agent?: { first: boolean; why?: string } }): Entry[] {
  return [
    { id: "open", label: "Open in a new tab", icon: "plus" },
    { id: "beside", label: "Open beside the current one", icon: "columns" },
    "sep",
    { id: "rename", label: "Rename", icon: "edit", keys: "F2" },
    { id: "line", label: "Description…", icon: "chat", ...theirs(s.workspace) },
    ...(s.agent ? [describeItem(s.agent.first, s.agent.why)] : []),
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
    ...runEntries(s),
    { id: "delete", label: "Delete session…", icon: "trash", danger: true },
  ];
}

/** The person's agent writes the description now (decision 0223). `first`: they never said yes, so the press asks (…). `why` it is off. */
const describeItem = (first: boolean, why?: string): Item => ({ id: "write", label: `Describe it with your agent${first ? "…" : ""}`, icon: "bot", ...(why ? { disabled: true, keys: why } : {}) });
/** Why a description by the person's agent is off here; "": it is not. `off`: its folder's switch, `own`: theirs would hide it. */
export const describeOff = (f: { workspace?: boolean; off: boolean; own: boolean }): string => (f.workspace ? REPO_OFF : f.off ? "off here" : f.own ? "you described it" : "");

/**
 * `app.folder`: a folder's row. Deleting it leaves its sessions, in no folder. Given the folder's name, what
 * extensions add follows (without it, the owner's items alone). A pinned folder unpins here, and is not deleted
 * until it is: Delete says so in its dim text. `workspace`: a folder a repository's config-ade.toml sets, which the
 * window cannot change: Pin and Description… are off and say so (the host never answers such a folder pinned).
 * `agent`, only while an agent here can describe it (decision 0213): `first` before the person's yes, `off` its switch
 * is off for this folder, `own` the person described it, so a written description would never show.
 */
export function folderMenu(folder?: string, f: { pinned?: boolean; workspace?: boolean; agent?: { first: boolean; off: boolean; own: boolean } } = {}): Entry[] {
  const pinned = !!f.pinned;
  return [
    { id: "new-here", label: "New session here…", icon: "plus" },
    { id: "rename", label: "Rename", icon: "rename", keys: "F2" },
    { id: "describe", label: "Description…", icon: "chat", ...theirs(f.workspace) },
    ...(f.agent ? [describeItem(f.agent.first, describeOff({ workspace: f.workspace, ...f.agent }))] : []),
    ...(f.agent && !f.agent.first ? [{ id: "lines", label: "Descriptions by your agent", icon: "refresh", checked: !f.agent.off, ...theirs(f.workspace) }] : []),
    pinItem(f),
    { id: "dedupe", label: "Remove duplicate sessions", icon: "copy" },
    "sep",
    deleteItem(pinned),
    ...(folder === undefined ? [] : addedGroup(["app.folder", { folder }])),
  ];
}
// The app's icons have no crossed pin: Unpin keeps the pin (its words tell them apart).
const pinItem = (f: { pinned?: boolean; workspace?: boolean }): Item => (f.pinned ? { id: "unpin", label: "Unpin", icon: "pin" } : { id: "pin", label: "Pin", icon: "pin", ...theirs(f.workspace) });
const deleteItem = (pinned?: boolean): Item => ({ id: "delete", label: "Delete folder", icon: "trash", danger: true, ...(pinned ? { disabled: true, keys: "unpin first" } : {}) });

/**
 * A folder an extension fills (decision 0215): nothing about sessions, and nothing extensions add to `app.folder`. Its
 * `only` folder would be made again if it were deleted, so the whole extension (`title`) is turned off instead.
 */
export function placeMenu(f: { title: string; only: boolean; pinned?: boolean; workspace?: boolean }): Entry[] {
  return [
    { id: "rename", label: "Rename", icon: "rename", keys: "F2" },
    pinItem(f),
    "sep",
    f.only ? { id: "turn-off", label: `Turn off ${f.title}`, icon: "x-circle" } : deleteItem(f.pinned),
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

/** `app.overflow`: a strip's overflow button: every tab, in order, the shown one checked; an entry's id is its tab's. `icon`: its own, over its kind's. */
export function overflowMenu(tabs: { id: string; name: string; kind: "file" | "view" | "group" | "session" | "folder" | "pinned"; icon?: string }[], shown: string | null): Entry[] {
  // `pinned`: a pinned folder, in the top bar's Every folder list.
  const icon = { file: "file", view: "panel", group: "columns", session: "terminal", folder: "folder", pinned: "pin" } as const;
  return [
    ...tabs.map((t) => ({ id: t.id, label: t.name, icon: t.icon ?? icon[t.kind], checked: t.id === shown })),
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
export const closeAsks = (kind: string, status: string) => kind !== "view" && ["running", "working", "needs-you"].includes(status);

/** "1 agent" / "3 agents". */
export const agents = (n: number) => `${n} agent${n === 1 ? "" : "s"}`;
/** "1 session" / "3 sessions". */
export const sessionsWord = (n: number) => `${n} session${n === 1 ? "" : "s"}`;
