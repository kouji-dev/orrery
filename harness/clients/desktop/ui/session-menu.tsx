// What the sidebar's session row offered, now on a session's tab (decision 0179): its menu items, what they do, and
// the name typed in the tab. The items are `menus.ts`'s `sessionMenu`; a tab is already open, so Open items go.
import { signal } from "nsh";
import { explain } from "app/orrery.js";
import { say, screen } from "app/state.js";
import { sessionMenu, type Entry, type Subject } from "./menus.js";
import { draft, folderOf, folders, moveSession, saveSession, sessions } from "./sessions.js";
import { canContinue, continueLast, remove, start, stateOf, stop } from "./lifecycle.js";

/** The session whose name is being typed in its tab. */
export const renamingSession = signal<string | null>(null);

const fail = (e: unknown) => say(`✗ ${explain(e)}`);

/** Saves a name typed in the tab: null once saved, or the host's words (said, and the field stays). */
export function renameSession(was: string, typed: string): Promise<string | null> {
  const name = typed.trim();
  if (!name || name === was) return Promise.resolve(null);
  const s = sessions().find((x) => x.name === was);
  return saveSession({ ...(s ?? { name: was }), name }, was).then(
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
  return sessionMenu({ folder: folderOf(name), folders: folders().map((f) => f.name), stopped: stateOf(name) === "stopped", canContinue: canContinue(name) })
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
  else if (id === "edit") {
    draft.set({ edit: name });
    screen.set("new-agent");
  } else if (id.startsWith("move:")) moveSession(name, id.slice(5), null).then(() => undefined, fail);
}
