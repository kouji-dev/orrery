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
}
export type Entry = Item | "sep";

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
        { id: "move:", label: "No folder", icon: "minus", checked: !s.folder },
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

/** A folder's row. Deleting it leaves its sessions, in no folder. */
export function folderMenu(): Entry[] {
  return [
    { id: "new-here", label: "New session here…", icon: "plus" },
    { id: "rename", label: "Rename", icon: "rename", keys: "F2" },
    "sep",
    { id: "delete", label: "Delete folder", icon: "trash", danger: true },
  ];
}

/** The caret beside New session: the one fast path, and a folder. */
export function caretMenu(): Entry[] {
  return [
    { id: "shell", label: "Shell in ~", icon: "terminal" },
    { id: "folder", label: "New folder", icon: "folder" },
  ];
}

/** The tab strip's overflow button: every tab, in order, the shown one checked; an entry's id is its tab's. */
export function overflowMenu(tabs: { id: string; name: string; kind: "file" | "view" | "group" | "session" }[], shown: string | null): Entry[] {
  const icon = { file: "file", view: "panel", group: "columns", session: "terminal" } as const;
  return tabs.map((t) => ({ id: t.id, label: t.name, icon: icon[t.kind], checked: t.id === shown }));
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

/** A side or bottom pane's view tab. */
export function paneTabMenu(): Entry[] {
  return [
    { id: "hide", label: "Hide this view", icon: "eye-off" },
    { id: "reload", label: "Reload", icon: "refresh" },
  ];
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
  eq(items(items(shell)[4].sub!).map((e) => [e.id, !!e.checked]), [["move:", false], ["move:pay", true], ["move:infra", false], ["move-new", false]], "the folder it is in, checked");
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
}
