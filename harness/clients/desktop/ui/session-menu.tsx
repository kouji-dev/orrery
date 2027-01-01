// What the sidebar's session row offered, now on a session's tab (decision 0179): its menu items, what they do, and
// the name typed in the tab; a session's line, and when the person's agent is asked to write one. The items are `menus.ts`'s `sessionMenu`; a tab is already open, so Open items go.
import * as nsh from "nsh";
import { effect, signal, untracked } from "nsh";
import { ask, call, explain, refusal } from "app/orrery.js";
import { LOCAL, alive, say, screen, tabs, type Tab } from "app/state.js";
import { reconnect } from "app/machines.js";
import { nameProblem, named } from "app/panels.js";
import { titleSays } from "app/terminal.js";
import { launchers } from "./bits.js";
import { answering, type Status } from "./agent-ask.js";
import { agentOffer, describeWith } from "./describe.js";
import { inOrder } from "./pins.js";
import { lineOf, moments, titleLine, writerOf, type Writes } from "./lines.js";
import { describeOff, sessionMenu, type Entry, type Subject } from "./menus.js";
import { accounts, draft, folderOf, folders, load, moveSession, saveLine, saveSession, sessionFolders, sessions, type Session } from "./sessions.js";
import { awayOf, canContinue, continueLast, goingAway, remove, settled, start, stateOf, stop } from "./lifecycle.js";
import { termOf } from "./shell.js";
import { accountTag, usualName } from "./spawn.js";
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

/** What `name` is for (`lineOf`): the person's line, else the written one, else its agent's title; `""`: nothing to say. Reactive. */
export const sessionLine = (name: string): string => lineWith(name, rowOf(name), termOf(name), stateOf(name));
/** `sessionLine` for whoever has the session, its terminal and its state: it searches no list of sessions or tabs (Go to asks for every session). */
export const lineWith = (name: string, s: Session | undefined, term: Tab | undefined, state: string): string =>
  lineOf({ line: s?.line, written: writtenFor(s, term), run: s?.run, state, title: term?.title?.() ?? "", names: namesOf(name, s) });

/**
 * The account a session of the person's is on, by its name; `""` while its agent has one account only. Running, it is
 * what its process was started on, whatever the row says since.
 */
export const accountOf = (s: Session | undefined, term: Tab | undefined, state: string): string =>
  s?.run && (s.machine ?? LOCAL) === LOCAL ? accountTag(accounts(), s.run, state === "stopped" ? s.account : term?.account) : "";
/** `accountOf` with its tooltip: its folder, and what was taken away for it. Reactive. */
export function sessionAccount(name: string): { name: string; tip: string } {
  const [s, term, state] = [rowOf(name), termOf(name), stateOf(name)];
  const tag = accountOf(s, term, state);
  const at = state === "stopped" ? s?.account : term?.account;
  const folder = at ? accounts().find((a) => a.agent === s?.run && a.name === at)?.folder : launchers().find((l) => l.id === s?.run)?.account?.usual;
  const without = state === "stopped" ? undefined : term?.without;
  return { name: tag, tip: `${[tag, folder].filter(Boolean).join(" · ")}${without?.length ? `, without ${without.join(", ")} from your environment` : ""}` };
}

/** The line its agent wrote, while `term` is the terminal it is about. */
const writtenFor = (s: Session | undefined, term: Tab | undefined) => (s?.written && s.writtenAt === term?.terminal ? s.written : undefined);
/** An agent by its launcher's title; one the host already gave by its title stays. */
export const agentTitle = (by: string | undefined) => launchers().find((l) => l.id === by)?.title ?? by;
/** `Written by Claude Code` while the line of `name` is one the person's agent wrote, for the end of a tooltip; else `""`. */
export const sessionWriter = (name: string): string => {
  const s = rowOf(name);
  return s?.written ? writerOf({ own: s.line, written: s.written, writtenBy: agentTitle(s.writtenBy) }, sessionLine(name)) : "";
};

// ── Lines the person's agent writes (decision 0213) ────────────────────────────────────────────────────────────
// The window says only the moment (`orrery.lineWrite`); what is sent, whether it is, and to whom is the host's.

/** `about.writes`; null: no call is made, and the menu says nothing of lines. */
export const writes = signal<Writes>(null);
let known = false;
/** Turned off, the host lists no written line; turned on, it lists them again. */
export function takeWrites(v: unknown) {
  const was = untracked(writes);
  writes.set(v === "finish" || v === "start" || v === "never" ? v : null);
  if (known && untracked(writes) !== was) void load().catch(() => undefined);
  known = true;
}

/** `why` and `refused` are Orrery's own words, never the agent's. */
type Wrote = { error?: string; text?: string; by?: string; why?: string; refused?: { code?: string; why: string; fix: string } } | null;
/** Asks for a line and puts it on its row; the line there was stays when none comes. The host may hold a call for a minute. */
async function write(at: { folder: string } | { session?: string; terminal?: string; machine: string }, when: "finish" | "start" | "menu"): Promise<Wrote> {
  const r = await call<Wrote>("lineWrite", { ...at, when });
  // Turned off meanwhile: the host does not list it either.
  if (!r?.text || writes() === null) return r;
  const line = { written: r.text, writtenBy: r.by };
  if ("folder" in at) folders.update((l) => l.map((f) => (f.name === at.folder ? { ...f, ...line } : f)));
  else sessions.update((l) => l.map((s) => (s.id === at.session ? { ...s, ...line, writtenAt: at.terminal } : s)));
  return r;
}

/** The folders asked for without a press since the window opened: once each, whatever the answer. */
const asked = new Set<string>();
/**
 * Follows the sessions and asks at their moment (`moments`), starting once. While the window is not seen nothing is
 * asked; shown again, each session that had its moment is asked for once, as it is then, one after the other.
 */
export function watchWritten() {
  call<{ writes?: unknown }>("about").then((a) => takeWrites(a?.writes), () => undefined);
  const look = moments();
  const due = new Set<string>();
  const seen = () => String((nsh as any).lifecycle?.() ?? "active") !== "background";
  /** One moment's sessions in turn. Another moment meanwhile has its own turn: it must not wait behind a held call. */
  const send = async () => {
    const ids = [...due];
    due.clear();
    for (const [i, id] of ids.entries()) {
      if (!seen()) return ids.slice(i).forEach((x) => due.add(x));
      const when = writes();
      if (!when || when === "never") return;
      const t = tabs().find((x) => x.id === id);
      // A question with words of its own is no moment.
      if (!t || !alive(t.status()) || (t.status() === "needs-you" && t.ask?.()?.text)) continue;
      const s = rowOf(t.name);
      const f = s && folders().find((x) => x.name === folderOf(s.name));
      if (!s?.run || s.workspace || f?.ask === false) continue;
      if (!s.line) await write({ session: s.id, terminal: t.terminal, machine: t.machine }, when).catch(() => null);
      if (!f || f.workspace || f.description || f.written || asked.has(f.name)) continue;
      // Kept from the start, so no other turn asks too; given back when nothing was asked.
      asked.add(f.name);
      const r = await write({ folder: f.name }, when).catch(() => null);
      if (!r || r.refused?.code === "busy") asked.delete(f.name);
    }
  };
  effect(() => {
    const now = tabs().filter((t) => t.kind !== "view").map((t) => ({ id: t.id, state: t.status() }));
    for (const id of look(now, writes())) due.add(id);
    // Read each time, so that the window shown again comes here. After this turn: a question's words are set just after its state.
    if (seen() && due.size) void Promise.resolve().then(() => untracked(() => send()));
  });
}

/** What is being described from its menu. */
const writing = new Set<string>();
/** "Describe it with your agent" on the folder or the session `name`: the person asked, so what comes of it is said. */
export async function writeAgain(name: string, at: Parameters<typeof write>[0] = { folder: name }) {
  const key = JSON.stringify(at);
  if (writing.has(key)) return;
  writing.add(key);
  // `check: false`: no program is started to say who answers.
  const s = await call<Status>("ask.status", { check: false }).catch(() => null);
  const who = s?.candidates?.find((c) => c.id === answering(s))?.title ?? "your agent";
  say(`Asking ${who} to describe ${name}…`);
  const r = await write(at, "menu").catch((e): Wrote => refusal(e));
  if (!r?.text) say(`✗ No description for ${name}: ${r?.why ?? explain(r ?? {})}`);
  writing.delete(key);
}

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
  const going = goingAway(was);
  if (going) throw new Error(going);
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

/** The person's agent's item in the menu of session `name`: none for a shell and Orrery's own agent, whose words it never gets. */
function describeOffer(name: string) {
  const s = rowOf(name);
  const offer = s?.run && s.run !== "orrery" ? agentOffer() : undefined;
  const off = folders().some((f) => f.name === folderOf(name) && f.ask === false);
  // The agent asked is on the usual account: the host refuses the words of another.
  const other = [s?.account, termOf(name)?.account].some((a) => a && a !== usualName(accounts(), s!.run!));
  return offer && { ...offer, why: describeOff({ workspace: s!.workspace, off, own: !!s!.line }) || (other ? "on another account" : stateOf(name) === "stopped" ? "not running" : undefined) };
}
/** The session's items for its tab's menu: no Open items, and no New folder… (the sidebar's field makes one). */
export function sessionEntries(name: string): Entry[] {
  return sessionMenu({ folder: folderOf(name), folders: inOrder(sessionFolders()).map((f) => f.name), stopped: stateOf(name) === "stopped", canContinue: canContinue(name), away: awayOf(name)?.name, workspace: sessions().some((s) => s.name === name && s.workspace), agent: describeOffer(name) })
    .slice(3)
    .map((e) => (e !== "sep" && e.sub ? { ...e, sub: e.sub.filter((x) => x !== "sep" && x.id !== "move-new") } : e !== "sep" && e.id === "edit" ? { ...e, keys: sessionAccount(name).name || undefined } : e));
}

/** The session `name` as `app.session`'s subject (`menus.ts` `MENUS`): what an added item's action is given. */
export function sessionSubject(name: string): Subject {
  const s = sessions().find((x) => x.name === name);
  return { session: name, state: stateOf(name), folder: folderOf(name), dir: s?.dir, agent: s?.run, machine: s?.machine };
}

/** Runs the item `id` of `sessionEntries` on the session `name`. */
export function sessionAct(name: string, id: string) {
  const going = goingAway(name);
  if (going) return say(`✗ ${going}`);
  if (id === "start") void start(name);
  else if (id === "continue") void continueLast(name);
  else if (id === "stop") void stop(name);
  else if (id === "reconnect") {
    // Back since the menu opened: nothing to do.
    const away = awayOf(name);
    if (away) reconnect(away.name);
  }
  else if (id === "delete") void remove(name);
  else if (id === "rename") renamingSession.set(name);
  else if (id === "line") {
    // Typed in its pane's header: its tab comes in front first.
    showSession(name);
    liningSession.set(name);
  }
  else if (id === "write") {
    const t = termOf(name);
    void describeWith(() => writeAgain(name, { session: rowOf(name)?.id, terminal: t?.terminal, machine: t?.machine ?? LOCAL }));
  }
  else if (id === "edit") {
    draft.set({ edit: name });
    screen.set("new-agent");
  } else if (id.startsWith("move:")) moveSession(name, id.slice(5), null).then(() => undefined, fail);
}
