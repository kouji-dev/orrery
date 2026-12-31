// What the sidebar's session row offered, now on a session's tab (decision 0179): its menu items, what they do, and
// the name typed in the tab; and a session's line. The items are `menus.ts`'s `sessionMenu`; a tab is already open, so Open items go.
import { signal } from "nsh";
import { ask, explain, refusal } from "app/orrery.js";
import { say, screen, tabs, type Tab } from "app/state.js";
import { nameProblem, named } from "app/panels.js";
import { titleSays } from "app/terminal.js";
import { launchers } from "./bits.js";
import { lineOf, titleLine } from "./lines.js";
import { sessionMenu, type Entry, type Subject } from "./menus.js";
import { draft, folderOf, folders, moveSession, saveLine, saveSession, sessions, type Session } from "./sessions.js";
import { canContinue, continueLast, remove, settled, start, stateOf, stop } from "./lifecycle.js";
import { termOf } from "./shell.js";
import { showSession } from "./tabs.js";

/** The session whose name is being typed in its tab. */
export const renamingSession = signal<string | null>(null);
/** The session whose line is being typed in its pane's header. */
export const liningSession = signal<string | null>(null);

/** What a title of `name`'s program may only repeat: its agent, its own name, its folder's, its directory's. */
function namesOf(name: string, s: Session | undefined): (string | undefined)[] {
  const l = launchers().find((x) => x.id === s?.run);
  const last = (path?: string) => path?.split(/[\\/]/).filter(Boolean).pop();
  return [name, s?.folder, last(s?.dir), s?.run, l?.title, l?.command, last(l?.command), l?.glyph ?? undefined];
}
const rowOf = (name: string) => sessions().find((x) => x.name === name);
titleSays.of = (tab, title) => titleLine(title, namesOf(tab.name, rowOf(tab.name))) !== "";

/** What `name` is for (`lineOf`): the person's line, else its agent's title; `""`: nothing to say. Reactive. */
export const sessionLine = (name: string): string => lineWith(name, rowOf(name), termOf(name), stateOf(name));
/** `sessionLine` for whoever has the session, its terminal and its state: it searches no list of sessions or tabs (Go to asks for every session). */
export const lineWith = (name: string, s: Session | undefined, term: Tab | undefined, state: string): string =>
  lineOf({ line: s?.line, run: s?.run, state, title: term?.title?.() ?? "", names: namesOf(name, s) });

/** Saves a line typed in place over `was` (empty clears it): null once saved, or why not (said, and the field stays). */
export function typeLine(at: Parameters<typeof saveLine>[0], was: string, typed: string): Promise<string | null> {
  if (typed.trim() === was) return Promise.resolve(null);
  return saveLine(at, typed).then(
    () => null,
    (e) => {
      const why = explain(e);
      say(`✗ ${why}`);
      return why;
    },
  );
}

const fail = (e: unknown) => say(`✗ ${explain(e)}`);

/**
 * The one rename, for the person and for a caller (`orrery.session.rename`): the session's row, its tab and its
 * terminal on its node take `typed`, so a running session keeps running under the new name (a session and its terminal
 * are matched by name). Says nothing: it rejects with why, a host's or a node's refusal as it came.
 * - A start of that session on its way is waited for: its terminal would open under the old name.
 * - The tab takes the name in the batch that takes the host's answer: no frame shows the session as stopped.
 * - The node refuses the terminal's name: the row and the tab go back, and its refusal is passed on. When the way back
 *   fails too, the refusal says so and is marked `half`: the row has the new name, the terminal the old one.
 *   Passed on, the node's refusal is marked `node`, with its words as they were: a caller is told which of the two failed.
 * Limit: the window closed between the row and the terminal leaves the terminal under the old name.
 */
export async function renameRow(was: string, typed: string): Promise<void> {
  const name = typed.trim();
  const problem = nameProblem(name);
  if (problem) throw new Error(problem);
  if (name === was) return;
  await settled(was);
  const s = sessions().find((x) => x.name === was);
  const mine: Tab[] = [];
  // Every tab of that name: an ended terminal left under the old one would come back as a tab no session has.
  const take = (from: string, to: string) => {
    for (const t of tabs()) {
      if (t.kind === "view" || t.name !== from) continue;
      if (!mine.some((x) => x.id === t.id)) mine.push(t);
      named(t.id, to);
    }
  };
  await saveSession({ ...(s ?? { name: was }), name }, was, () => take(was, name));
  // A start pressed while the host wrote the row opened its terminal under the old name: it takes the new one too.
  await settled(was);
  take(was, name);
  const onNode = (to: string) => Promise.all(mine.filter((t) => t.kind === "agent" && t.terminal).map((t) => ask(t.machine, { t: "terminal.rename", terminal: t.terminal, name: to })));
  try {
    await onNode(name);
  } catch (e) {
    // With several terminals of that name, those the node did rename go back with the row (best effort).
    void onNode(was).catch(() => undefined);
    await saveSession({ ...(s ?? { name: was }), name: was }, name, () => take(name, was)).catch((back) => {
      throw { half: true, refused: { why: `the session is saved as “${name}” but its terminal is still “${was}” (${explain(e)}), and the name could not go back (${explain(back)})`, fix: `open Edit session on “${name}” and save its name again` } };
    });
    throw { ...refusal(e), node: true };
  }
}

/** Saves a name typed in the tab: null once saved, or why not (said, and the field stays). */
export function renameSession(was: string, typed: string): Promise<string | null> {
  const name = typed.trim();
  // An emptied field, or the same name: the field closes, as Esc.
  if (!name || name === was) return Promise.resolve(null);
  return renameRow(was, name).then(
    () => null,
    (e) => {
      const why = explain(e);
      say(`✗ ${why}`);
      return why;
    },
  );
}

/** The session's items for its tab's menu: no Open items, and no New folder… (the sidebar's field makes one). */
export function sessionEntries(name: string): Entry[] {
  return sessionMenu({ folder: folderOf(name), folders: folders().map((f) => f.name), stopped: stateOf(name) === "stopped", canContinue: canContinue(name), workspace: sessions().some((s) => s.name === name && s.workspace) })
    .slice(3)
    .map((e) => (e !== "sep" && e.sub ? { ...e, sub: e.sub.filter((x) => x !== "sep" && x.id !== "move-new") } : e));
}

/** The session `name` as `app.session`'s subject (`menus.ts` `MENUS`): what an added item's action is given. */
export function sessionSubject(name: string): Subject {
  const s = sessions().find((x) => x.name === name);
  return { session: name, state: stateOf(name), folder: folderOf(name), dir: s?.dir, agent: s?.run, machine: s?.machine };
}

/** Runs the item `id` of `sessionEntries` on the session `name`. */
export function sessionAct(name: string, id: string) {
  if (id === "start") void start(name);
  else if (id === "continue") void continueLast(name);
  else if (id === "stop") void stop(name);
  else if (id === "delete") void remove(name);
  else if (id === "rename") renamingSession.set(name);
  else if (id === "line") {
    // Typed in its pane's header: its tab comes in front first.
    showSession(name);
    liningSession.set(name);
  }
  else if (id === "edit") {
    draft.set({ edit: name });
    screen.set("new-agent");
  } else if (id.startsWith("move:")) moveSession(name, id.slice(5), null).then(() => undefined, fail);
}
