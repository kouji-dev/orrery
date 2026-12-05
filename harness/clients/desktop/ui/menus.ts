// The shell's right-click menus, as data: which items a row, a tab or a pane's tab offers, in their order, with
// their icon (the house rule: an icon, then the text) and whether they can be chosen now. No drawing and no
// imports (node runs it as it is, `menus.test.ts`); `bits.tsx` turns a list into the system's menu.

export interface Item {
  id: string;
  label: string;
  /** A kit icon's name (`ICON_PATHS`). */
  icon: string;
  disabled?: boolean;
}
export type Entry = Item | "sep";

/** An open agent's row (the rail): `asks` = closing it stops a working agent, so the word is Stop. */
export function agentMenu(a: { asks: boolean; local: boolean }): Entry[] {
  const away = !a.local;
  return [
    { id: "goto", label: "Go to", icon: "arrow-right" },
    { id: "rename", label: "Rename", icon: "rename" },
    "sep",
    { id: "new-here", label: "New agent in this folder", icon: "plus", disabled: away },
    { id: "terminal", label: "Open a terminal here", icon: "terminal", disabled: away },
    "sep",
    { id: "copy", label: "Copy folder path", icon: "copy" },
    { id: "reveal", label: "Reveal in the file manager", icon: "folder-open", disabled: away },
    "sep",
    a.asks ? { id: "stop", label: "Stop", icon: "stop" } : { id: "stop", label: "Close", icon: "close" },
  ];
}

/** A saved agent that is not open: its folder may be gone (`missing`), then only copying and removing are left. */
export function savedMenu(s: { missing: boolean }): Entry[] {
  return [
    { id: "open", label: "Open", icon: "play", disabled: s.missing },
    { id: "fresh", label: "Open as new session", icon: "spark", disabled: s.missing },
    "sep",
    { id: "copy", label: "Copy folder path", icon: "copy" },
    "sep",
    { id: "remove", label: "Remove from saved", icon: "trash" },
  ];
}

/** A project's group header. */
export function projectMenu(): Entry[] {
  return [
    { id: "new-here", label: "New agent here", icon: "plus" },
    { id: "copy", label: "Copy path", icon: "copy" },
    "sep",
    { id: "remove", label: "Remove project", icon: "trash" },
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

export function selfCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  const items = (l: Entry[]) => l.filter((e): e is Item => e !== "sep");
  const off = (l: Entry[]) => items(l).filter((e) => e.disabled).map((e) => e.id);
  // Every item leads with an icon.
  for (const l of [agentMenu({ asks: true, local: true }), savedMenu({ missing: false }), projectMenu(), tabMenu(0, 1), paneTabMenu()])
    for (const e of items(l)) if (!e.icon || !e.label) throw new Error(`no icon or label: ${e.id}`);
  eq(items(agentMenu({ asks: true, local: true })).at(-1)!.label, "Stop", "a working agent stops");
  eq(items(agentMenu({ asks: false, local: true })).at(-1)!.label, "Close", "an idle one closes");
  eq(off(agentMenu({ asks: false, local: true })), [], "local: all on");
  eq(off(agentMenu({ asks: false, local: false })), ["new-here", "terminal", "reveal"], "another machine: this computer's acts off");
  eq(items(agentMenu({ asks: false, local: false })).map((e) => e.id).slice(0, 2), ["goto", "rename"], "rename, on any machine");
  eq(off(savedMenu({ missing: true })), ["open", "fresh"], "folder gone: no open");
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
  eq([agents(1), agents(3)], ["1 agent", "3 agents"], "plural");
  eq([closeAsks("agent", "working"), closeAsks("agent", "idle"), closeAsks("orrery", "working"), closeAsks("view", "running")], [true, false, false, false], "who asks first");
}
