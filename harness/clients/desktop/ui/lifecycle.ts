// A session's terminal (decision 0167, plan 61): its state, start, continue, stop and delete. It knows nothing of
// tabs (`tabs.ts`): a session and its terminal are matched by name. The pure rules are `spawn.ts`'s.
import * as nsh from "nsh";
import { ask, call, explain, params } from "app/orrery.js";
import { LOCAL, alive, say, tabs, type Tab } from "app/state.js";
import { closeTab, openAgent, type Launcher } from "app/panels.js";
import { launchers, loadLaunchers, question } from "./bits.js";
import { defaultShell, home, load, loaded, removeSession, sessions, shells, type Session } from "./sessions.js";
import { terminalSize } from "./shell.js";
import { continueArgs, resumeArgs, runOf, systemShells, type Run } from "./spawn.js";

export type { Run };

const windows = () => String((nsh as any).platform?.os ?? "") === "windows" || /^[A-Za-z]:[\\/]/.test(home() || params.cwd);
const sessionOf = (name: string) => sessions().find((s) => s.name === name);
/** Its terminal, while it runs (Orrery's own agent is drawn natively: it runs while its tab is there). */
const liveTab = (name: string): Tab | undefined => tabs().find((t) => t.kind !== "view" && t.name === name && (t.kind === "orrery" || alive(t.status())));
/** The launcher a session runs, with the `continue` the host answers. */
const launcherOf = (s: Session) => (s.run ? (launchers().find((l) => l.id === s.run) as (Launcher & { continue?: string[] }) | undefined) : undefined);

/** Reactive: read inside a computed or a component, it follows the terminal. */
export function stateOf(session: string): Run {
  const t = liveTab(session);
  return t ? runOf(t.kind === "orrery" ? "running" : t.status()) : "stopped";
}

/**
 * Starts `s`'s terminal (an agent through its launcher, else its shell, in its directory or the home folder) and
 * answers its tab's place; rejects with what to do. `extra`: New session's model and effort picks, or `continue`'s
 * arguments. The New session dialog calls this; everything else calls `start`.
 */
export function startSession(s: Session, extra: { picked?: string[]; model?: string } = {}): Promise<number> {
  const folder = s.dir || home() || params.cwd;
  const machine = s.machine ?? LOCAL;
  const size = terminalSize();
  // An exited terminal of the same name gives way to the new one: closed in the node too, or the next start of
  // the window brings it back as a second tab of that name, with its old screen.
  const ended = (t: Tab) => t.kind !== "view" && t.kind !== "orrery" && t.name === s.name && !alive(t.status());
  for (const t of tabs().filter(ended)) if (t.terminal) void ask(t.machine, { t: "terminal.close", terminal: t.terminal }).catch(() => undefined);
  tabs.update((l) => l.filter((t) => !ended(t)));
  if (s.run)
    return call<Launcher[]>("launchers").then((found) => {
      launchers.set(found ?? []);
      const l = found.find((x) => x.id === s.run && (x.found || machine !== LOCAL));
      if (!l) throw new Error(`${s.run} is not installed on this computer: install its extension (Add-ons) or its CLI, then start ${s.name} again`);
      return openAgent({ launcher: l, command: l.command, args: l.args, folder, machine, name: s.name, size, picked: extra.picked, model: extra.model });
    });
  const named = s.shell ?? defaultShell() ?? null;
  if (named) {
    const sh = shells().find((x) => x.name === named);
    if (!sh) return Promise.reject(new Error(`${s.name} runs the shell ${named}, which Settings › Terminals does not list: add it there, or edit the session to pick another`));
    return openAgent({ launcher: null, command: sh.command, args: sh.args ?? [], folder, machine, name: s.name, size });
  }
  // The system's shell: the first one on PATH.
  const tried: string[] = [];
  const attempt = ([[command, args], ...rest]: [string, string[]][]): Promise<number> => {
    tried.push(command);
    return openAgent({ launcher: null, command, args, folder, machine, name: s.name, size }).catch((e) => {
      if (/PATH/.test(explain(e)) && rest.length) return attempt(rest);
      throw /PATH/.test(explain(e)) ? new Error(`No shell found: tried ${tried.join(", ")}. Install PowerShell or put one of them on PATH, or add a shell in Settings › Terminals`) : e;
    });
  };
  return attempt(systemShells(windows()));
}

/** Reads the sessions first when they are not yet; answers the session or says why there is none. */
async function find(name: string): Promise<Session | undefined> {
  if (!loaded()) await load().catch((e) => say(`✗ ${explain(e)}`));
  const s = sessionOf(name);
  if (!s) say(`✗ No session ${name}: it was removed. Make it again with New session.`);
  return s;
}

/** Starts its terminal fresh; one already running is left as it is. A failure is said with its fix. */
export async function start(session: string): Promise<void> {
  const s = await find(session);
  if (!s || liveTab(session)) return;
  await startSession(s).then(
    () => {},
    (e) => say(`✗ ${session} did not start: ${explain(e)}`),
  );
}

/** Its launcher can pick up its last conversation: `continue`, or `resume` with the CLI's session id. */
export function canContinue(session: string): boolean {
  loadLaunchers();
  const s = sessionOf(session);
  const l = s && launcherOf(s);
  return !!l && continueArgs(l.continue, l.resume, s!.session).length > 0;
}

/** Starts it with its launcher's `continue` arguments (or `resume` and its CLI session id). */
export async function continueLast(session: string): Promise<void> {
  const s = await find(session);
  if (!s || liveTab(session)) return;
  const found = await call<Launcher[]>("launchers").catch(() => launchers());
  launchers.set(found ?? []);
  const l = launcherOf(s);
  const args = l ? continueArgs(l.continue, l.resume, s.session) : [];
  if (!args.length) return say(`✗ ${s.run ? (l?.title ?? s.run) : "A shell"} cannot continue a conversation: start ${session} instead.`);
  await startSession(s, { picked: args }).then(
    () => {},
    (e) => say(`✗ ${session} did not continue: ${explain(e)}`),
  );
}

/** Closes its terminal through the tab's own close; the session stays. */
function close(name: string): Promise<void> {
  // An ended terminal of that name too: left in the node, it comes back as a tab at the next start of the window,
  // with no session to delete it from once the session is gone.
  for (const t of tabs().filter((t) => t.kind !== "view" && t.name === name)) closeTab(tabs().indexOf(t), false);
  return Promise.resolve();
}

/** Stops its terminal and keeps the session; asks first while its agent works (`asked`: a caller asked already). */
export function stop(session: string, asked = false): Promise<void> {
  if (!liveTab(session)) return Promise.resolve();
  if (asked || stateOf(session) !== "working") return close(session);
  return new Promise((done) =>
    question.set({
      title: `Stop ${session}?`,
      text: "Its agent is working: stopping ends what it is doing. The session stays in the sidebar, to start again.",
      yes: "Stop",
      act: () => void close(session).then(done),
    }),
  );
}

/** Asks, then stops its terminal and deletes the session. */
export function remove(session: string): Promise<void> {
  return new Promise((done) =>
    question.set({
      title: `Delete session ${session}?`,
      text: liveTab(session) ? "It stops, and it is removed from the sidebar." : "It is removed from the sidebar.",
      yes: "Delete",
      act: () => {
        void close(session)
          .then(() => removeSession(session))
          .then(
            () => done(),
            (e) => (say(`✗ ${explain(e)}`), done()),
          );
      },
    }),
  );
}
