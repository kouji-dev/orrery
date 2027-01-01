// A session's terminal (decision 0167, plan 61): its state, start, continue, stop and delete. It knows nothing of
// tabs (`tabs.ts`): a session and its terminal are matched by name. The pure rules are `spawn.ts`'s.
import * as nsh from "nsh";
import { signal, untracked } from "nsh";
import { ask, call, explain, on, params, refusal as refusedOf } from "app/orrery.js";
import { LOCAL, alive, machines, notice, say, tabs, type MachineInfo, type Tab } from "app/state.js";
import { closeTab, endTab, openAgent, type Launcher } from "app/panels.js";
import { deleting, launchers, loadLaunchers, machineAway, question, type Question } from "./bits.js";
import { queueOf } from "./asking.js";
import { UNDO_MS, deleteAsks, nextInFolder } from "./notices.js";
import { CHANGED, LOOK, NOT_SAVED, WORKTREE_STAYS, deleteAsksFor, deleteQuestion, neverSent, notRead, notStopped, ours, showsOver, workspaceKept, type Asking, type By, type DeleteWhy } from "./session-acts.js";
import { accounts, addAccount, defaultShell, home, load, loaded, moveSession, odd, removeSession, saveSession, sessions, shells, type Session } from "./sessions.js";
import { plainLine } from "./lines.js";
import { terminalSize } from "./shell.js";
import { entryFor } from "./thread-store.js";
import { plural } from "./threads.js";
import { saveRefusal } from "./trouble.js";
import { COMMON_DIR, LOOSE, STATUS, SUBMODULES, asksBeforeStop, continueArgs, branchGone, dropWorktreeArgs, parseStatus, repoTopOf, resumeArgs, runOf, systemShells, uniqueName, unmergedOf, withoutLine, worktreeWords, type Look, type Run } from "./spawn.js";

export type { Run };

const windows = () => String((nsh as any).platform?.os ?? "") === "windows" || /^[A-Za-z]:[\\/]/.test(home() || params.cwd);
const sessionOf = (name: string) => sessions().find((s) => s.name === name);
/** Its terminal, or Orrery's own agent's tab, while it runs. */
const liveTab = (name: string): Tab | undefined => tabs().find((t) => t.kind !== "view" && t.name === name && alive(t.status()));
/** Every tab of `s`'s own: its name on its machine. A terminal of the same name on another machine is another one's. */
export const tabsOf = (s: Session): Tab[] => tabs().filter((t) => t.kind !== "view" && t.name === s.name && t.machine === (s.machine ?? LOCAL));
/** The names a new session cannot take: every session's and every tab's (a terminal that is no saved session too). */
export const takenNames = (): string[] => [...sessions().map((s) => s.name), ...tabs().filter((t) => t.kind !== "view").map((t) => t.name)];
/** The launcher a session runs, with the `continue` the host answers. */
const launcherOf = (s: Session) => (s.run ? (launchers().find((l) => l.id === s.run) as (Launcher & { continue?: string[] }) | undefined) : undefined);

/** A list where not every launcher was probed (`found` null), over what was known: another's `found` stays as it was. */
export function keepFound(fresh: Launcher[] | null): Launcher[] {
  const was = new Map(launchers().map((l) => [l.id, l.found]));
  return (fresh ?? []).map((l) => (l.found == null && was.has(l.id) ? { ...l, found: was.get(l.id)! } : l));
}

/** Reactive: read inside a computed or a component, it follows the terminal. */
export function stateOf(session: string): Run {
  const t = liveTab(session);
  return t ? runOf(t.status()) : "stopped";
}

/** `machineAway` of the machine `session` runs on, or would start on. */
export const awayOf = (session: string): MachineInfo | undefined => machineAway(liveTab(session)?.machine ?? sessionOf(session)?.machine);
const notReached = (m: MachineInfo) => `${m.name} is not connected: Reconnect it first`;
/** Something typed in `t`, whose machine is away, goes nowhere: said while the typing lasts, and not again for each key. */
export function notTyped(t: Tab) {
  const line = `✗ ${t.machine} is not connected: what you type does not reach ${t.name}. Press Reconnect in its header.`;
  if (untracked(notice) !== line) say(line, "mistake");
}

/**
 * Starts `s`'s terminal (an agent through its launcher, else its shell, in its directory or the home folder) and
 * answers its tab's place; rejects with what to do. `extra`: New session's model and effort picks, or `continue`'s
 * arguments. One already running, or on its way, is answered as it is: a session never has two. The New session dialog
 * and `orrery.session.create` call this (`create.ts`'s `startSaved`); everything else calls `start`.
 */
export function startSession(s: Session, extra: Picks = {}): Promise<number> {
  const going = goingAway(s.name);
  if (going) return Promise.reject(new Error(going));
  const live = liveTab(s.name);
  if (live) return Promise.resolve(tabs().indexOf(live));
  const away = untracked(() => awayOf(s.name));
  if (away) return Promise.reject(new Error(notReached(away)));
  if (!starting.has(s.name)) {
    notStartedFor(s.name, null);
    const began = launch(s, extra).catch(async (e) => {
      const r = refusedOf(e);
      if (r.code?.startsWith("account-") && r.refused) {
        const code = r.code as AccountCode;
        // The host refused by the file as it is: read before it is what a later change is told by.
        await load().catch(() => undefined);
        notStartedFor(s.name, { code, ...r.refused, on: grounds(s.name, code) });
      }
      throw e;
    });
    starting.set(s.name, began.finally(() => starting.delete(s.name)));
  }
  return starting.get(s.name)!;
}
/** Why a session on an account did not start (it never starts on another one): the host's codes, and the shell's own three. */
export type AccountCode = "account-folder" | "account-unknown" | "account-key" | "account-service" | "account-launcher" | "account-machine" | "account-repository";
export interface Unstarted {
  code: AccountCode;
  why: string;
  fix: string;
  /** `grounds` when it was refused. */
  on: string;
}
/** Those sessions by name, until their next start. */
const unstarted = signal<Record<string, Unstarted>>({});
/** What a refusal of `name` rests on, as it is now. The service's is not here: its restart takes the reason away below. */
function grounds(name: string, code: AccountCode): string {
  const s = sessionOf(name);
  const at = code === "account-launcher" ? !!launchers().find((l) => l.id === s?.run)?.account : code === "account-folder" || code === "account-unknown" || code === "account-key" ? accounts().find((a) => a.agent === s?.run && a.name === s?.account) : null;
  return JSON.stringify([s?.run, s?.account, s?.machine, odd().sessions?.[name], at]);
}
/** Why its last start was refused, for its pane; undefined: it was not, or what the reason names is no longer so. Reactive. */
export const whyNotStarted = (name: string): Unstarted | undefined => {
  const r = unstarted()[name];
  return r && r.on === grounds(name, r.code) ? r : undefined;
};
on("boot", (h: { phase?: string; older?: boolean } | null) => {
  if (h?.phase === "ready" && !h.older) unstarted.update((l) => Object.fromEntries(Object.entries(l).filter(([, r]) => r.code !== "account-service")));
});
const notStartedFor = (name: string, why: Unstarted | null) => {
  if (why || name in untracked(unstarted)) unstarted.update(({ [name]: _, ...rest }) => (why ? { ...rest, [name]: why } : rest));
};
const noAccount = (code: AccountCode, why: string, fix: string) => ({ code, refused: { why, fix } });
/** The accounts whose taken away variables were said already. */
const saidWithout = new Set<string>();
/** Why nothing is done with a session being deleted; null: it is not. Its folder may be half gone, and a start would run in it. */
export const goingAway = (name: string): string | null => (name in untracked(deleting) ? `${name} is being deleted: wait until that is over` : null);
/** A start's picks: the arguments they add, and the model and effort by name for the tab (its pane's header shows them). */
export interface Picks {
  picked?: string[];
  model?: string;
  effort?: string;
}
/** The sessions whose tab is not there yet, by name. */
const starting = new Map<string, Promise<number>>();
/** Resolves once no start of `name` is on its way (at once when none is), whether it started or not: a rename waits for it. */
export const settled = (name: string): Promise<void> => starting.get(name)?.then(() => undefined, () => undefined) ?? Promise.resolve();
/** Each running session's state by its name, in one pass over the tabs (`stateOf` for every session at once). */
export function liveStates(): Map<string, Run> {
  const live = new Map<string, Run>();
  for (const t of tabs()) if (t.kind !== "view" && !live.has(t.name) && alive(t.status())) live.set(t.name, runOf(t.status()));
  return live;
}

/** Why a row of config-ade.toml is not run: a key with a slip in it (`machin`) may be what says where or how it runs. */
const oddLine = (what: string, keys: string[] | undefined) =>
  keys?.length ? `${what} has ${keys.join(", ")} in config-ade.toml, which Orrery does not know: fix or remove it, then start it again` : null;

/** Why `s` does not start for a key of its row or its shell's; null: nothing there stops it. */
function oddIn(s: Session): string | null {
  const shell = s.run ? null : (s.shell ?? defaultShell());
  return oddLine(s.name, odd().sessions?.[s.name]) ?? (shell ? oddLine(`the shell ${shell}`, odd().shells?.[shell]) : null);
}
/** `oddIn`, after the file was read again when it has one: a fix by hand counts at once. */
export const refusal = async (s: Session): Promise<string | null> => (oddIn(s) ? load().then(() => oddIn(sessionOf(s.name) ?? s)) : null);

async function launch(s: Session, extra: Picks): Promise<number> {
  if (oddIn(s)) {
    const why = await refusal(s);
    if (why) throw s.workspace && odd().sessions?.[s.name]?.includes("account") ? noAccount("account-repository", "The repository's file names an account. Only your own file does", `Take the account line of ${s.name} out of it, then start it again`) : new Error(why);
    // As fixed: its machine may be another.
    s = sessionOf(s.name) ?? s;
  }
  // A shell reads no account: opened all the same, it would look like one that does.
  if (s.account && !s.run) throw noAccount("account-unknown", `${s.name} names the account ${s.account} and no agent to use it`, "Add its run line in config-ade.toml, or take its account line out");
  const folder = s.dir || home() || params.cwd;
  const machine = s.machine ?? LOCAL;
  if (s.account && machine !== LOCAL) throw noAccount("account-machine", "Accounts are for this computer", "Save the session again in Edit session: that takes its account away");
  const size = terminalSize();
  // An exited terminal of the same name gives way to the new one: closed in the node too, or the next start of
  // the window brings it back as a second tab of that name, with its old screen.
  const ended = (t: Tab) => t.kind !== "view" && t.name === s.name && !alive(t.status());
  // Orrery's own agent whose open failed may still run on the node: a second one starts only once it is over.
  await Promise.all(tabs().filter((t) => t.kind === "orrery" && ended(t)).map((t) => endTab(t)));
  for (const t of tabs().filter(ended)) if (t.terminal) void ask(t.machine, { t: "terminal.close", terminal: t.terminal }).catch(() => undefined);
  tabs.update((l) => l.filter((t) => !ended(t)));
  if (s.run)
    // Its own launcher alone is probed (the host keeps a found one for a minute): the others keep what was known.
    return call<Launcher[]>("launchers", { id: s.run }).then((found) => {
      launchers.set(keepFound(found));
      const l = found.find((x) => x.id === s.run && (x.found || machine !== LOCAL));
      if (!l) throw new Error(`${s.run} is not installed on this computer: install its extension (Add-ons) or its CLI, then start ${s.name} again`);
      if (s.account && !l.account) throw noAccount("account-launcher", `${l.title}'s extension does not know accounts`, "Update it in Add-ons");
      return openAgent({ launcher: l, command: l.command, args: l.args, folder, machine, name: s.name, size, picked: extra.picked, model: extra.model, effort: extra.effort, account: s.account }).then((at) => {
        const without = tabs()[at]?.without;
        const key = `${s.run} ${s.account}`;
        if (without?.length && !saidWithout.has(key)) (saidWithout.add(key), say(withoutLine(s.name, s.account!, without)));
        return at;
      });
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

/**
 * Starts its terminal fresh; one already running is left as it is. A failure is said with its fix. Answers its tab's
 * place, or -1 when it does not run.
 */
export async function start(session: string): Promise<number> {
  const s = await find(session);
  if (!s) return -1;
  return startSession(s).catch((e) => (say(`✗ ${session} did not start: ${explain(e)}`), -1));
}

/** "Make it": the account's folder again, empty (the agent asks to sign in), and the session. */
export async function makeAccountFolder(session: string): Promise<void> {
  const s = await find(session);
  const row = s && accounts().find((a) => a.agent === s.run && a.name === s.account);
  if (!row?.folder) return void (s && start(session));
  await addAccount({ agent: row.agent, name: row.name, folder: row.folder, ...(row.key ? { key: row.key } : {}) }).then(
    () => start(session),
    (e) => say(`✗ ${row.folder} was not made: ${explain(e)}`),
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
  // Its arguments only: nothing is probed here, `startSession` probes its launcher.
  const found = await call<Launcher[]>("launchers", { probe: false }).catch(() => launchers());
  launchers.set(keepFound(found));
  const l = launcherOf(s);
  const args = l ? continueArgs(l.continue, l.resume, s.session) : [];
  if (!args.length) return say(`✗ ${s.run ? (l?.title ?? s.run) : "A shell"} cannot continue a conversation: start ${session} instead.`);
  await startSession(s, { picked: args }).then(
    () => {},
    (e) => say(`✗ ${session} did not continue: ${explain(e)}`),
  );
}

/** Closes its terminal through the tab's own close, and resolves once it is over; the session stays. */
async function close(name: string): Promise<void> {
  // An ended terminal of that name too: left in the node, it comes back as a tab at the next start of the window,
  // with no session to delete it from once the session is gone.
  await Promise.all(tabs().filter((t) => t.kind !== "view" && t.name === name).map((t) => closeTab(tabs().indexOf(t), false)));
}

/**
 * As `close`, for a caller that goes on to something its agent must not see (its folder removed, a second agent):
 * rejects when one could not be ended, whose tab stays. `gone`: `endAll`'s.
 */
export const closeForGood = (name: string, gone = false): Promise<void> => endAll(tabs().filter((t) => t.kind !== "view" && t.name === name), gone);
/**
 * Ends what each of these tabs runs, and resolves once all are over; rejects when one could not be ended, whose tab
 * stays. `gone`: their session is deleted, so what a program that ended by itself left running is named too: nothing
 * else in the window would say it any more.
 */
export async function endAll(mine: Tab[], gone = false): Promise<void> {
  // An ended terminal has nothing left to run; Orrery's own agent is asked of the host, which knows.
  const over = (t: Tab) => t.kind !== "orrery" && !alive(t.status());
  await Promise.all(mine.map((t) => (over(t) ? closeTab(tabs().indexOf(t), false, gone) : endTab(t))));
}

/** Every confirm question goes through here: one asked while another shows waits its turn (`asking.ts`). */
export const confirm = queueOf<Question>(() => untracked(question), (q) => question.set(q));

/** Stops its terminal and keeps the session; asks first while its agent works or waits for you (`asked`: a caller asked already). */
export function stop(session: string, asked = false): Promise<void> {
  if (!liveTab(session)) return Promise.resolve();
  const away = untracked(() => awayOf(session));
  if (away) return (say(`✗ ${notReached(away)}`, "mistake"), Promise.resolve());
  const run = stateOf(session);
  if (asked || !asksBeforeStop(run)) return close(session);
  return new Promise((done) =>
    confirm({
      title: `Stop ${session}?`,
      text: `${run === "needs-you" ? "Its agent is waiting for you: stopping ends what it was doing" : "Its agent is working: stopping ends what it is doing"}. The session stays in its folder, to start again.`,
      yes: "Stop",
      act: () => void close(session).then(done),
      no: done,
    }),
  );
}

/** The footer's Undo (UX A17): at window level, so it shows with the sidebar hidden; it goes after `UNDO_MS`. A view's
 *  notice with an action (`notify(text, { action })`) is the same line with its own label. */
export const undoOffer = signal<{ text: string; label: string; dismiss: string; by: By; act: () => void; also?: Also } | null>(null);
/** A second button of the line, drawn before the first (a created session's Open): pressed, the line stays. */
export interface Also {
  label: string;
  act: () => void;
}
let undoN = 0;
/**
 * Offers `undo` in the footer for `UNDO_MS`, over an earlier one; pressed, it goes at once. `label` is its button
 * (Undo), `dismiss` its ✕'s tooltip. `by`: who asked for the offer. One nobody pressed for (an agent's or an
 * extension's line) never replaces the person's own while it shows, and only a newer caller's Undo replaces a caller's
 * Undo (`showsOver`): it answers false and is not shown, and nothing waits for later. The one who offers keeps the
 * line in the notices.
 */
export function offerUndo(text: string, undo: () => void, label = "Undo", dismiss = "Dismiss · it stays deleted", by: By = "person", also?: Also): boolean {
  if (!showsOver(untracked(undoOffer)?.by ?? null, by)) return false;
  const mine = ++undoN;
  undoOffer.set({ text, label, dismiss, by, act: () => (undoOffer.set(null), undo()), ...(also ? { also } : {}) });
  setTimeout(() => mine === undoN && undoOffer.set(null), UNDO_MS);
  return true;
}

/** `sum` and `more`: `STATUS`' alone (`git_in`). */
type Ran = { code: number; out: string; err: string; sum?: string; more?: boolean };
const git = (folder: string, args: string[]) => call<Ran>("git", { folder, args });
/** Why git refused: its `error:` or `fatal:` line, which a warning may stand before, else its first (the others are hints), else its code. */
const words = (r: Ran) => {
  const lines = (r.err || r.out).trim().split("\n");
  return plainLine(lines.find((l) => /^(error|fatal): /.test(l)) ?? lines[0]) || `git ended with code ${r.code}`;
};

/**
 * What removing `s`'s worktree would take with it, read before Delete offers it and again before it does; it never
 * rejects. What the host would refuse to remove (`made`: its own reading of the person's file) is said here, before
 * anything stops.
 */
async function lookAt(s: Session): Promise<Look> {
  const look: Look = { dirty: 0, loose: 0, shared: 0, submodule: false, unseen: 0, holds: null, whole: true, files: 0, folders: 0, sample: "", more: false, sum: "", unmerged: null };
  const stays = (why: string): Look => ({ ...look, stays: why });
  const dir = s.dir!;
  if (s.machine && s.machine !== LOCAL) return stays(`Its worktree stays on ${s.machine}: remove it there with git worktree remove.`);
  if (!s.branch) return stays("Its worktree stays: its session names no branch.");
  if (s.workspace) return stays("Its worktree stays: a repository's own config-ade.toml sets its session.");
  const at = (d: string) => `${windows() ? d.replace(/\\/g, "/").toLowerCase() : d}/`.replace(/\/+$/, "/");
  look.shared = sessions().filter((o) => o.name !== s.name && o.dir && at(o.dir).startsWith(at(dir))).length;
  if (look.shared) return look;
  try {
    const unsaid = (r: Ran) => stays(`Its worktree stays: git could not say what is in it (${words(r)}).`);
    const holds = await call<{ made: boolean; keys: string[]; unseen: number; holds: string | null; whole: boolean }>("worktree", { folder: dir });
    if (holds.keys.length) return stays(`Its worktree stays: config-ade.toml has ${holds.keys.slice(0, 3).join(", ")}, which Orrery does not know. Fix or remove it first.`);
    if (!holds.made) return stays("Its worktree stays: config-ade.toml does not say that Orrery made it for this session alone. Remove it in a terminal with git worktree remove.");
    const [status, sub, common] = await Promise.all([STATUS, SUBMODULES, COMMON_DIR].map((args) => git(dir, args)));
    const failed = [status, sub, common].find((r) => r.code !== 0);
    if (failed) return unsaid(failed);
    const top = repoTopOf(common.out);
    if (!top) return stays("Its worktree stays: its repository is bare or a submodule. Remove it in a terminal with git worktree remove.");
    const { detached, ...held } = parseStatus(status.out);
    const loose = detached ? await git(dir, LOOSE) : null;
    if (loose && loose.code !== 0) return unsaid(loose);
    const unmerged = await git(top, unmergedOf(s.branch));
    if (unmerged.code !== 0 && !branchGone(unmerged.err, s.branch)) return unsaid(unmerged);
    const sample = [...plainLine(held.sample)];
    return { ...look, ...held, sample: sample.length > 40 ? `${sample.slice(0, 39).join("")}…` : sample.join(""), loose: Number(loose?.out ?? 0), submodule: !!sub.out.trim(), unseen: holds.unseen, holds: holds.holds && plainLine(holds.holds), whole: holds.whole, more: !!status.more, sum: status.sum ?? "", unmerged: unmerged.code === 0 ? Number(unmerged.out) : null };
  } catch (e) {
    return stays(refusedOf(e).code === "missing" ? "Its worktree is gone already." : `Its worktree stays: git could not say what is in it (${explain(e)}).`);
  }
}

/**
 * Removes a stopped session's worktree, then its `branch` when one is given, in the repository's top folder (audit
 * A18), and answers the line to say. Never forced. Rejects while the worktree is there: the caller keeps the session.
 * Once it is gone the session goes too, so a branch git keeps is only said.
 */
async function dropWorktree(session: string, dir: string, branch: string | undefined): Promise<string> {
  const top = repoTopOf((await git(dir, COMMON_DIR)).out);
  if (!top) throw new Error(`${session} is stopped and kept: ${dir} is no worktree of a repository any more. Delete it again without the tick`);
  const [remove, drop] = dropWorktreeArgs(dir, branch);
  const r = await git(top, remove).catch((e) => Promise.reject(new Error(`${session} is stopped and kept, and its worktree is whole: ${explain(e)}`)));
  if (r.code !== 0) throw new Error(`${session} is stopped and kept: git worktree remove refused (${words(r)}). Fix that, then delete the session again`);
  if (!drop) return "Removed the worktree";
  const d = await git(top, drop).catch((e): Ran => ({ code: -1, out: "", err: explain(e) }));
  if (d.code !== 0) return `Removed the worktree. Branch ${branch} stays: ${words(d)}`;
  // Git's own words, `Deleted branch fix (was 1a2b3c4).`: with it, `git branch fix 1a2b3c4` brings the branch back.
  const was = /\b([0-9a-f]{7,40})\)/.exec(d.out)?.[1];
  return `Removed the worktree and branch ${branch}${was ? ` (was ${was})` : ""}`;
}

/**
 * Undo of a delete: the row as it was listed, its `id` and its `worktree` mark too (the host keeps an id that fits and
 * is not in use, so whatever holds the id, an agent or a view, finds the session again), above `before` in its folder.
 * Its name taken meanwhile by a session or a tab: it comes back under the next number, and the line says so.
 */
export function putBack(s: Session, before: string | null): Promise<void> {
  const name = uniqueName(s.name, takenNames());
  return saveSession({ ...s, name })
    .then(() => moveSession(name, s.folder ?? null, before))
    .then(
      () => say(name === s.name ? `✓ ${s.name} is back in its folder` : `✓ ${s.name} is back in its folder as ${name}: its name was taken meanwhile`),
      (e) => say(`✗ ${s.name} could not come back: ${explain(e)}. Make it again with New session.`),
    );
}

/**
 * Who asks for a delete when it is not the person (`orrery.session.remove`): `who` for the words; `limit`, the
 * sentence of the limit the host says was reached (the person is then asked whatever the session's state); `ask` shows
 * a question and resolves on the person's yes, rejecting with the caller's refusal otherwise; `undoFree`: this
 * caller's line with Undo could show now; `offer` shows it, with what brings the session back; `turn` runs the
 * removal itself after the creates and deletes before it.
 */
export interface Asker {
  who: string;
  limit?: string;
  ask: (q: Asking) => Promise<void>;
  undoFree: () => boolean;
  offer: (name: string, back: () => Promise<void>) => void;
  turn: <T>(job: () => Promise<T>) => Promise<T>;
}
/**
 * A caller's delete of `session` (`id`: its id, to see that it is still the same one in its turn): at once with Undo
 * when stopped, as the person's own; asked in the window first when its terminal runs, when it was made with its own
 * worktree (which would be left with no session), when no line of this caller's could show (the person's own Undo, or
 * another's delete: there would be no way back), when its row has a key Orrery does not know, or when the host says a
 * limit was reached. The question has no tick: a caller's delete never removes a worktree or a branch. The question is
 * asked outside the turn, so one that waits holds back nothing; the turn reads everything again. Its terminal is its
 * name on its machine, in the check and in the close. Rejects with the fixed refusal the caller gets; what failed is
 * said in the window.
 */
async function removeFor(session: string, id: string | undefined, by: Asker): Promise<{ note?: string }> {
  const kept = (r: { why: string; fix: string }): never => {
    throw ours(r);
  };
  // A start on its way is no stopped session: its terminal is waited for.
  await settled(session);
  const leaving = () => goingAway(session) && kept({ why: `${session} is being deleted already`, fix: "list the sessions again in a moment" });
  leaving();
  const s = sessionOf(session);
  if (!s || s.id !== id) return kept(CHANGED);
  // Before anything stops: the host would refuse to take the row out after.
  if (s.workspace) kept(workspaceKept(session));
  if (saveRefusal()) kept(notRead("delete"));
  const running = () => tabsOf(s).find((t) => alive(t.status()));
  const was = running();
  const why: DeleteWhy = { run: was ? runOf(was.status()) : null, worktree: !!s.worktree, undoShown: !by.undoFree(), odd: !!odd().sessions?.[session], limit: by.limit, unsent: entryFor(s.id)?.toSend };
  if (deleteAsksFor(why)) await by.ask(deleteQuestion(by.who, session, why));
  return by.turn(async () => {
    // Read again: a question was open a while, and other creates and deletes had their turn.
    await settled(session);
    leaving();
    if (saveRefusal()) kept(notRead("delete"));
    if (sessionOf(session)?.id !== id) kept(CHANGED);
    // Started since it was read as stopped: ending it is not what the person said yes to, and has no Undo.
    if (!was && running()) kept(CHANGED);
    const before = nextInFolder(sessions(), session);
    await endAll(tabsOf(s), true).catch((e) => (say(`✗ ${notStopped(session)}: ${explain(e)}`), kept({ why: notStopped(session), fix: LOOK })));
    await removeSession(session).catch((e) => (say(`✗ ${by.who} could not delete “${session}”: ${explain(e)}`), kept({ why: NOT_SAVED, fix: LOOK })));
    // What ran cannot come back, and an Undo would lose a key Orrery does not know: no Undo for those, nor where its line could not show.
    if (!was && !why.odd && by.undoFree()) by.offer(session, () => putBack(s, before));
    return s.worktree ? { note: WORKTREE_STAYS } : {};
  });
}

/**
 * Deletes the session (UX A16, one rule): a stopped one at once, with Undo; a running one asks first, since its
 * terminal ends and no Undo brings it back. A session New session made a worktree for always asks: the question says
 * what is in it (`lookAt`) and holds the tick "also remove its worktree" (off; audit A18) when it may go. One with a comment never sent asks too (decision 0217); its
 * comments go and come back with it. With `by`, a caller's delete (`removeFor`): it answers what
 * the caller is told, or rejects with its refusal.
 */
export function remove(session: string): Promise<void>;
export function remove(session: string, by: Asker, id: string | undefined): Promise<{ note?: string }>;
export function remove(session: string, by?: Asker, id?: string): Promise<void | { note?: string }> {
  if (by) return removeFor(session, id, by);
  // Before its terminal is stopped or its worktree removed: the session could not leave the file after.
  const why = saveRefusal();
  if (why) return (say(`✗ ${session} is kept: ${why}`), Promise.resolve());
  const going = goingAway(session);
  if (going) return (say(`✗ ${going}`), Promise.resolve());
  const s = sessionOf(session);
  // From the yes: its pane and the lists say it, and nothing starts it or deletes it again meanwhile.
  const now = (what: string | null) => deleting.update(({ [session]: _, ...rest }) => (what ? { ...rest, [session]: what } : rest));
  // A start on its way is waited for: its terminal would come after the close.
  const over = () => (now("Stopping…"), settled(session)).then(() => closeForGood(session, true)).catch((e) => Promise.reject(new Error(`${session} did not stop, so it is kept: ${explain(e)}`)));
  const kept = entryFor(s?.id);
  // One with a key Orrery does not know asks: Undo would bring it back without the key.
  const undone = s && !s.worktree && !odd().sessions?.[session] && deleteAsks(!!liveTab(session)) === "undo" ? s : null;
  const takeOut = (was: Session) => {
    const before = nextInFolder(sessions(), session);
    // No live terminal here; an ended one of that name still goes (see `close`).
    return over().then(() => removeSession(session)).then(
      () => void offerUndo(`Deleted session ${session}${kept?.open ? ` and its ${plural(kept.open, "open comment")}` : ""}`, () => void putBack(was, before)),
      (e) => say(`✗ ${explain(e)}`),
    ).finally(() => now(null));
  };
  if (undone && !kept?.toSend) return takeOut(undone);
  // Its worktree, when New session made one: the look comes while the question is open, and Delete never waits for it.
  const own = s?.worktree && s.dir ? { ...s, dir: s.dir } : null;
  const asks = (known: Look | null): Promise<void> => {
    const look = signal(known);
    const about = () => (look() ? worktreeWords(look()!, own!.branch ?? "") : null);
    if (own && !known) void lookAt(own).then((l) => look.set(l));
    // What the tick said goes, and nothing else: read again once its agent is over ("A write knows what it replaces").
    const drop = async (seen: Look): Promise<string | Look> => {
      now("Looking at its worktree again…");
      const found = await lookAt(own!);
      if (JSON.stringify(found) !== JSON.stringify(seen)) return found;
      now("Removing its worktree…");
      return dropWorktree(session, own!.dir, worktreeWords(found, own!.branch!).dropBranch ? own!.branch : undefined);
    };
    return new Promise((done) =>
      confirm({
        title: `Delete session ${session}?`,
        text: [
          liveTab(session) ? "It stops, and it is removed from its folder. Stopping cannot be undone." : "It is removed from its folder.",
          ...(kept?.toSend ? [neverSent(kept.toSend)] : []),
        ].join(" "),
        yes: "Delete",
        no: done,
        ...(own ? { more: () => (look() ? about()?.line : "Looking at its worktree…"), tick: () => about()?.tick } : {}),
        act: (alsoWorktree) => {
          // The file may have broken while the question was open.
          const no = saveRefusal();
          if (no) return (say(`✗ ${session} is kept: ${no}`), done());
          // Asked twice, and the first yes is at work or done.
          const twice = goingAway(session) ?? (s && !sessionOf(session) ? `${session} is deleted already` : null);
          if (twice) return (say(`✗ ${twice}`), done());
          // Asked for its comments alone: it goes with Undo, as one with none does.
          if (undone && !liveTab(session)) return void takeOut(undone).then(done);
          const seen = alsoWorktree ? untracked(look) : null;
          // The terminal ends first: Windows keeps a folder a process runs in.
          void over()
            .then(() => (seen ? drop(seen) : ""))
            .then((dropped) => {
              if (typeof dropped !== "string") {
                now(null);
                say(`✗ ${session} is stopped. Its worktree changed meanwhile, so nothing was deleted: answer again`);
                return asks(dropped);
              }
              return removeSession(session).then(
                () => void (dropped && say(`✓ ${dropped}`)),
                (e) => Promise.reject(dropped ? new Error(`Its worktree is removed, but the session could not be: ${explain(e)}`) : e),
              );
            })
            .then(done, (e) => (say(`✗ ${explain(e)}`), done()))
            .finally(() => now(null));
        },
      }),
    );
  };
  return asks(null);
}
