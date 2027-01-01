// The actions `orrery.session.list`, `open`, `focus`, `rename`, `create` and `remove`, run by an agent in a session or
// by an extension's view (`src/session_actions.rs`): the host asks the shell here, since the shell alone knows what is
// open, what has the keys and whether a key was just pressed. The host sends
// `session.act { id, what, input, caller, ask? }`; the answer is `orrery.sessionActions { op: "answer", id, ok: true, value }`
// or `{ op: "answer", id, ok: false, refused: { why, fix }, declined? }` (`declined`: the person said no to a question),
// and `{ op: "asker" }` says once that this window listens. The rules are `session-acts.ts`'s.
//
// Limits: no question is asked before a rename, a start or a create, nor before a stopped session is deleted, unless
// the host says a limit was reached or a create names another account than the one it would get (`ask: { n, per }`); "who" is what the caller says, not a proof; typing is a guess
// (a key in the last 5 s, or keys where the shell cannot see); one line shows at a time, the rest is in the notices.
// One caller's question shows at a time: a second caller is refused, not queued. A yes counts from half a second
// after a question shows. A no pressed after its caller stopped waiting holds every caller's question off for ten
// minutes; a restart of the window forgets it.
// A caller is never told why a start, a save or git failed, only that it did: those words can name a path, a launcher,
// a shell, a folder or a machine, so they are said in the window and the caller is sent to the person.
// `create`: a launcher's id only, never a shell, never a launcher an extension of the repository declares (nor does
// `open` start one); a folder of the sidebar that exists; its defaults from the person's own `[new-session]`
// (`ownDefaults`), never a repository's; no other machine; nothing made while the list shown is a repository's. A
// worktree it adds runs that repository's own hooks. A create whose save fails after the worktree was added leaves the
// worktree, as does the app closing in between. Model and effort hold for that start only. Its first prompt goes with
// no press only where a running session of the same agent, in the same directory, is working or has finished a turn
// (what is stopped is no evidence); never when it starts with `!` or `/` or holds a character that is not seen.
// Several creates whose prompts need the Send question show one; the others say so in their `note`. A create
// answers once its prompt is sent, asked or given up: up to 10 s after its start. Undo pressed before that removes it
// and the answer says so.
// `remove`: never a worktree or a branch; a session's terminal is its name on its machine. A session that starts
// while the person is asked is kept (`CHANGED`).
import { effect, untracked } from "nsh";
import { call, explain, on, post } from "app/orrery.js";
import { LOCAL, alive, current, popup, say, screen, tabs, viewFocus, type Tab } from "app/state.js";
import { effortsOf, modelsOf, nameProblem, pendingSend, renaming, sendText, type Launcher } from "app/panels.js";
import { windowActive } from "app/caret.js";
import { launchers, question } from "./bits.js";
import { addWorktree, git, startSaved, type NoWorktree } from "./create.js";
import { feedbackOpen } from "./feedback-dialog.js";
import { confirm, endAll, keepFound, liveStates, remove, settled, startSession, stateOf, tabsOf, takenNames, undoOffer } from "./lifecycle.js";
import { ASK_MS, DECLINED, FAILED, LATE, LOOK, MAX_STARTS, NOT_RENAMED, NOT_SAVED, NOT_SAVED_WORKTREE, NOT_STARTED_NOTE, NO_HOLDS_MS, PROMPT_NOTE, QUESTION_WAITS, RUNS_ELSEWHERE, UNANSWERED, UNDONE_NOTE, WORKSPACE_LIST, accountWords, createQuestion, createdLine, deletedLine, forCaller, halfRenamed, late, limitWords, listOf, markProblem, nameRefusal, noFolder, notRead, notRemoved, notStarted, ours, promptAsks, removedLine, renamedLine, repositoryAgent, resolve, showLine, showsOver, takenNote, tooLate, typing, undoRefusal, undoneLine, whoOf, workedThere, workspaceRefusal, worktreeRefused, type Asking, type Limit, type Made, type Refused } from "./session-acts.js";
import type { PaneOpts } from "./arrange.js";
import { plainLine } from "./lines.js";
import { sessionsWord } from "./menus.js";
import { renameRow, renamingSession } from "./session-menu.js";
import { accounts, folderOf, folders, home, load, loaded, ownDefaults, removeFolder, removeSession, savePlace, saveSession, sessionFolders, sessionOfId, sessions, setFolderOpen, setFolderPinned, unasked, type Session } from "./sessions.js";
import { BRANCHES, HEAD, REMOTES, accountName, accountNames, accountPick, accountProblem, accountTag, agentProblem, usualName, defaultName, parseBranches, parseHead, parseOrigin, pickProblem, uniqueName, worktreePlan } from "./spawn.js";
import { callerOffer } from "./statusbar.js";
import { addPlace, kindOf, openBehind, paneHooks, placeOf, placeWith, sessionFront, showFolder, showSession, shownTab, whereOpen } from "./tabs.js";
import { saveRefusal } from "./trouble.js";

/** What the host asks. `caller`: an agent's terminal id (`session`), or an extension's id and listing title. `ask`: the limit that was reached, so the person is asked first. */
interface Act {
  id: number;
  what: "list" | "open" | "focus" | "rename" | "create" | "remove";
  input?: Record<string, unknown> | null;
  caller?: { kind?: string; session?: string; ext?: string; title?: string } | null;
  ask?: Limit | null;
}
/** Who asks: for a line, and (an agent) its session's name, its terminal's directory and the account it runs on. */
interface Who {
  label: string;
  session?: string;
  cwd?: string;
  account?: string;
  /** The extension's id, when one asks. */
  ext?: string;
}

/** When a key last reached a terminal of this window (`Date.now()`); 0: none yet. */
let lastKey = 0;
/** A key pressed in a terminal (`main.tsx`'s `onInput`, for a key and not for a paste or a program's answer). No signal: nothing draws from it. */
export const keyed = () => {
  lastKey = Date.now();
};

/** Thrown in the shape a host's or a node's refusal comes in (`explain` reads it), marked as written here. */
const refuse = (r: Refused): never => {
  throw ours(r);
};
/** A rejection as the caller's answer: one of ours as it is; anything else is said in the window, and the caller gets the fixed sentence. */
function refusedOf(e: unknown): Refused {
  const r = forCaller(e, FAILED);
  if (r.why === FAILED) say(`✗ A session action failed: ${explain(e)}`);
  return r;
}

/** The caller as the shell knows it: an agent's session is one of this computer's tabs (only its node takes the call), by the tab's id, a terminal's own or Orrery's own agent's. */
function whoIs(caller: Act["caller"]): Who {
  const c = caller ?? undefined;
  if (c?.kind === "extension") return { label: whoOf(c, undefined), ext: c.ext };
  const tab = c?.session ? tabs().find((t) => t.kind !== "view" && t.machine === LOCAL && t.id === c.session) : undefined;
  return { label: whoOf(c, tab?.name), session: tab?.name, cwd: tab?.cwd, account: tab?.account };
}

function found(id: string): Session {
  const r = resolve(sessions(), id);
  return "session" in r ? r.session : refuse(r.refused);
}

/** Show or Open pressed, or `focus` with nobody typing: by id, since the name may have changed since. */
function show(id: string) {
  const s = sessionOfId(id);
  if (s) showSession(s.name);
  else say("✗ That session is gone: nothing to show.");
}

function focus(id: string, who: Who, webFocused: () => boolean) {
  const s = found(id);
  // The caller's own view: the press in it that asks gave it the keys (`<ext>:<surface>`, a pane's copy with `@<pane>`).
  // Not its dialog: that would stay over the session.
  const own = !!who.ext && viewFocus()?.split(":")[0] === who.ext && !popup();
  // Keys the shell cannot see: a dialog or a screen, a name field, a view, a web pane, Orrery's own agent.
  const held = !!(screen() || question() || feedbackOpen() || renamingSession() || renaming() || (viewFocus() && !own) || webFocused() || current()?.kind === "orrery");
  if (!typing({ now: Date.now(), lastKey, held, active: windowActive() })) {
    showSession(s.name);
    // The session was in front already: nothing else takes the keys back from the view beside it.
    if (own) (viewFocus.set(null), post("viewFocus", { key: null }));
    return { id, shown: true, keys: true };
  }
  if (whereOpen(s.name)?.tab === shownTab()) return { id, shown: true, keys: false, note: "the person is typing: the session is on screen, and the keys stay where they are" };
  const offered = callerOffer(showLine(who.label, s.name), "Show", () => show(id));
  return { id, shown: false, keys: false, note: offered ? "the person is typing: a line in the window offers Show" : "the person is typing: the request is in the window's notices" };
}

/** The starts asked through `open` that are on their way, by the session's id: a second call for one joins the first, and counts once. */
const opening = new Map<string, Promise<{ id: string; state: string }>>();
async function open(id: string) {
  const s = found(id);
  const going = opening.get(id);
  if (going) return going;
  // By id: it may have been renamed while it started.
  const answer = () => ({ id, state: stateOf(sessionOfId(id)?.name ?? s.name) });
  if (stateOf(s.name) !== "stopped") return (openBehind(s.name), answer());
  // Its tab opens all the same, behind: the person finds its Start there.
  if (s.workspace) return (openBehind(s.name), refuse(workspaceRefusal(s.name)));
  if (opening.size >= MAX_STARTS) refuse({ why: `${MAX_STARTS} sessions are starting`, fix: "run it again when they have started" });
  openBehind(s.name);
  const start = (async () => {
    // Asked as a caller, before the start probes its launcher: a repository's launcher is not run, nor its `detect`.
    // Not named by its id: `list` never says what a session runs.
    if (s.run && theirs(await launchersFor(s.run), s.run)) refuse(repositoryAgent(`the agent of ${s.name}`, "ask the person to press Start"));
    // `startSession`, not `start`: its rejection is known here. The person reads why, as for their own start; the caller does not.
    return startSession(s).then(answer, (e) => (say(`✗ ${notStarted(s.name)}: ${explain(e)}`), refuse({ why: notStarted(s.name), fix: LOOK })));
  })().finally(() => opening.delete(id));
  opening.set(id, start);
  return start;
}

/** Jobs one after the other, each seeing what the one before left. No count here: the host lets 16 calls wait at most, and the person's Undo is never refused for a count. */
function turns() {
  let chain: Promise<unknown> = Promise.resolve();
  return <T>(job: () => Promise<T>): Promise<T> => {
    const r = chain.then(job);
    chain = r.catch(() => undefined);
    return r;
  };
}
/** Renames, and an Undo's rename back. */
const inTurn = turns();
/**
 * A create's save, a delete's removal and the Undo of deletes: two never pick one name. A turn is short: no question,
 * no worktree, no start and no prompt is in one, so a call behind it is not kept past the host's wait.
 */
const inMaking = turns();

const inUse = (name: string, id: string | undefined): Refused => ({ why: `a session named ${name} exists already`, fix: `pass another name; that session's id is ${id}` });

/** `arrived`: when the call came. Who asks is read now, in its turn: the caller may have been renamed by the one before. */
async function rename(id: string, typed: unknown, caller: Act["caller"], arrived: number) {
  // The host gave up on the answer: a name that changes after the caller was told "no answer" would be a surprise.
  if (late(arrived, Date.now())) refuse(LATE);
  const who = whoIs(caller);
  const s = found(id);
  const name = typeof typed === "string" ? typed.trim() : "";
  // A person's rules, then a caller's own: its name is shown in the app's line.
  const problem = nameProblem(name) ?? markProblem(name);
  if (problem) refuse(nameRefusal(problem));
  const was = s.name;
  if (name === was) return { id, name, was };
  if (saveRefusal()) refuse(notRead("name"));
  // Said with the other's id; the host's save is the guard when two callers want one name at once.
  const taken = sessions().find((x) => x.name === name);
  if (taken) refuse(inUse(name, taken.id));
  await renameRow(was, name).catch((e: { half?: boolean; node?: boolean } | null) => {
    // Another one took the name while this waited for the host: said as the check above says it.
    const other = sessions().find((x) => x.name === name && x.id !== id);
    if (other) refuse(inUse(name, other.id));
    // Why, to the person; that it failed, to the caller.
    say(`✗ ${who.label} could not rename “${was}”: ${explain(e)}`);
    refuse({ why: e?.half ? halfRenamed(was, name) : e?.node ? NOT_RENAMED : NOT_SAVED, fix: LOOK });
  });
  callerOffer(renamedLine(who.label, who.session === was, was, name), "Undo", () => undo(id, was, name), "Dismiss · the name stays", "undo");
  return { id, name, was };
}

/** Undo pressed: the person's act, so it offers no line of its own. `was` comes back only while the name is still `name`. */
function undo(id: string, was: string, name: string) {
  const back = async () => {
    const not = undoRefusal(sessionOfId(id), name);
    if (not) return say(not);
    await renameRow(name, was);
    say(undoneLine(name, was));
  };
  void inTurn(back).catch((e) => say(`✗ ${explain(e)}`));
}

// ── A caller's question (a limit was reached; a delete with no Undo) ────────────────────────────────────────────────

/** A caller's question shows, or shows still after its caller was refused: one at a time, so a loop cannot stack them. */
let asking = false;
/** When the person said no to a question whose caller had been refused already (`Date.now()`); null: never. The host never heard that no. */
let saidNo: number | null = null;
const declined = () => ({ ...ours(DECLINED), declined: true as const });
/**
 * Asks the person in the confirm dialog and resolves on their yes. A no (Cancel, Esc, a press outside, Enter) rejects
 * with `DECLINED`, marked `declined` for the host (it then refuses callers over a limit for ten minutes, with no
 * question). No press in `ASK_MS`: rejects with `UNANSWERED`; the dialog stays, and a yes after that does nothing but
 * say `late`, while a no after that is held here for `NO_HOLDS_MS`: every caller's question is refused as declined
 * meanwhile, which tells the host too. Another question showing: `QUESTION_WAITS`, never a second one behind it. One
 * timer per question, cleared on a press.
 */
function askPerson(q: Asking, late: string): Promise<void> {
  if (saidNo !== null && Date.now() - saidNo < NO_HOLDS_MS) throw declined();
  if (asking) refuse(QUESTION_WAITS);
  asking = true;
  return new Promise((yes, no) => {
    let waited = false;
    const timer = setTimeout(() => ((waited = true), no(ours(UNANSWERED))), ASK_MS);
    const pressed = (ok: boolean) => {
      clearTimeout(timer);
      asking = false;
      if (waited) return void (ok ? say(late) : (saidNo = Date.now()));
      if (ok) yes();
      else no(declined());
    };
    confirm({ ...q, caller: true, act: () => pressed(true), no: () => pressed(false) });
  });
}

/**
 * A caller's line that stands for several of its acts while it shows: its next act of the same kind joins it, and the
 * line's Undo undoes them all. One line is held, the last.
 */
export function joining<T>() {
  let line: { who: string; text: string; items: T[] } | null = null;
  const joins = (who: string) => !!line && line.who === who && untracked(undoOffer)?.text === line.text;
  /** The acts the line now stands for, `item` last; `text`: the line for them. */
  const add = (who: string, item: T, text: (items: T[]) => string): T[] => {
    const items = joins(who) ? [...line!.items, item] : [item];
    line = { who, text: text(items), items };
    return items;
  };
  return { joins, add };
}

// ── `create` ────────────────────────────────────────────────────────────────────────────────────────────────────────

/** A caller's create, checked: what to make. Its name is picked later, in its turn. */
interface Plan {
  who: Who;
  launcher: Launcher;
  model: string;
  effort: string;
  folder: string;
  dir: string;
  /** The name the caller passed ("": none), and the one to number when it is taken. */
  typed: string;
  base: string;
  /** The directory's repository; null: none, or git could not be asked. */
  repo: { top: string; branch: string } | null;
  worktree: { branch: string; making: boolean } | null;
  prompt: string;
  /** The person's account ("": the usual one), and the words of the question when the caller named another than it would get. */
  account: string;
  payer?: string;
}
/**
 * A session a create made: its id, the worktree added for it, its start (the tab it opened; none: it did not start)
 * and whether the person pressed Undo, read before its prompt goes.
 */
type MadeRow = Made & { id: string; worktree: string | null; start?: Promise<Tab | undefined>; undone?: boolean };

/**
 * The launchers as a caller may have them: only `id` is probed, and never a row an extension of the repository
 * declares (`caller`: the host runs no `detect` of one, and marks it `workspace`).
 */
async function launchersFor(id: string): Promise<Launcher[]> {
  const list = keepFound(await call<Launcher[]>("launchers", { id, caller: true }));
  launchers.set(list);
  return list;
}
/** Any row of that id is a repository's: two extensions can declare one id, and the repository's may be the one that starts. */
const theirs = (list: Launcher[], id: string) => list.some((x) => x.id === id && x.workspace);

/** Checks a create's input (the host checked its shape, the name's fit and where `path` points) and reads what it left out. */
async function planCreate(input: Record<string, unknown>, caller: Act["caller"]): Promise<Plan> {
  const who = whoIs(caller);
  const given = (k: string) => (typeof input[k] === "string" ? (input[k] as string).trim() : "");
  if (sessions().some((s) => s.workspace)) refuse(WORKSPACE_LIST);
  if (saveRefusal()) refuse(notRead("session"));

  // A launcher's id only: a shell's name is refused here, since a repository's own file can write a shell's command;
  // and never a launcher of the repository's. Its own launcher alone is probed, as a start does: the ids the refusal
  // names are the ones the window knows as installed (it probes them all when it opens).
  const agent = given("agent");
  const list = await launchersFor(agent);
  if (theirs(list, agent)) refuse(repositoryAgent(agent, "pass another agent, or ask the person to make the session"));
  const usable = list.filter((x) => x.found && !x.workspace);
  const no = agentProblem(agent, [...new Set(usable.map((x) => x.id))]);
  if (no) refuse(no);
  const launcher = usable.find((x) => x.id === agent)!;

  // Only a listed value reaches the command line. Left out: the person's own `[new-session]` value, when this is its
  // agent and the launcher lists it, as New session picks it; never a repository's (`ownDefaults`).
  const [models, efforts] = [modelsOf(launcher, LOCAL), effortsOf(launcher, LOCAL)];
  const unlisted = pickProblem(launcher.title, "model", given("model"), models) ?? pickProblem(launcher.title, "effort", given("effort"), efforts);
  if (unlisted) refuse(unlisted);
  const own = ownDefaults();
  const mine = (v: string | undefined, listed: string[]) => (own.run === agent && v && listed.includes(v) ? v : "");
  const model = given("model") || mine(own.model, models);
  const effort = given("effort") || mine(own.effort, efforts);

  // An existing folder of the sidebar: none is made. Left out: an agent's own session's, else the one in front (the
  // person may be in another folder than the agent that asks).
  const all = sessionFolders().map((f) => f.name);
  if (given("folder") && !all.includes(given("folder"))) refuse(noFolder(given("folder"), all));
  const folder = given("folder") || (who.session && sessions().some((s) => s.name === who.session) ? folderOf(who.session) : (sessionFront() ?? ""));

  // The account: named, or the caller's own when it runs the same agent, the folder's, the usual one. Another than
  // that one is asked: which one pays is the person's to say, and Undo gives nothing back. One that cannot be used is
  // never replaced by another.
  const rows = accounts();
  const theirRun = who.session && sessions().find((s) => s.name === who.session)?.run === agent;
  const kept = (theirRun ? who.account : folders().find((f) => f.name === folder)?.account?.[agent]) ?? "";
  const would = kept === usualName(rows, agent) ? "" : kept;
  const lost = given("account") ? null : accountProblem(rows, agent, launcher.title, !!launcher.account, would);
  if (lost) refuse({ why: `${theirRun ? "your own session" : `the folder ${folder}`} is on ${would}, which cannot be used. ${lost}`, fix: launcher.account ? `ask the person to put it right, or pass account, one of: ${accountNames(rows, agent)}` : "ask the person to update that extension in Add-ons" });
  const pick = given("account") ? accountPick(launcher.account ? rows : [], agent, launcher.title, given("account")) : { account: would };
  if ("refused" in pick) return refuse(pick.refused);
  const account = pick.account;
  const payer = account === would ? undefined : accountWords(accountName(rows, agent, account), accountName(rows, agent, would));

  // `path`: the stored folder the host matched. Left out: an agent's own terminal's directory; an extension's: home.
  // Its branch is saved with the row, as New session does. `why`: git could not be asked (an older host, no git).
  const dir = given("path") || who.cwd || "";
  let why: string | undefined;
  const head: Plan["repo"] = await git(LOCAL, dir || home(), HEAD).then((h) => (h.code === 0 ? parseHead(h.out) : null), (e) => ((why = explain(e)), null));
  let worktree: Plan["worktree"] = null;
  if (given("worktree")) {
    // The name first: no git for one that is no branch.
    const named = worktreePlan(given("worktree"), { branches: [], origin: [] });
    if ("refused" in named) refuse(named.refused);
    if (why !== undefined) (say(`✗ ${who.label} asked for a worktree, and git could not be asked: ${why}`), refuse(worktreeRefused("none")));
    const read = (args: string[]) => git(LOCAL, head!.top, args).then((r) => (r.code === 0 ? r.out : ""), () => "");
    const branches = head ? parseBranches(await read(BRANCHES)) : [];
    const plan = worktreePlan(given("worktree"), head ? { branches, origin: parseOrigin(await read(REMOTES), branches) } : null);
    if ("refused" in plan) refuse(plan.refused);
    else worktree = plan;
  }

  const typed = given("name");
  const unfit = typed ? (nameProblem(typed) ?? markProblem(typed)) : null;
  if (unfit) refuse(nameRefusal(unfit));
  // As New session names it: the directory's last part, or the agent at home. A folder's name the line could not show
  // between its quotes gives way to the agent's id.
  const byDir = defaultName(dir, home(), agent, []);
  const base = typed || (nameProblem(byDir) || markProblem(byDir) ? agent : byDir);
  return { who, launcher, model, effort, folder, dir, typed, base, repo: head, worktree, prompt: given("prompt"), account, payer };
}

/** What may have changed since `p` was checked: a question was open, a worktree was added, others had their turn. */
function stillFits(p: Plan) {
  if (sessions().some((s) => s.workspace)) refuse(WORKSPACE_LIST);
  if (saveRefusal()) refuse(notRead("session"));
  const all = sessionFolders().map((f) => f.name);
  if (p.folder && !all.includes(p.folder)) refuse(noFolder(p.folder, all));
}

/**
 * Sends a created session's first prompt and resolves with what became of it, never waiting for a press: sent with no
 * question (`quiet`, and `sendText`'s own conditions hold), waiting in the Send question, or not sent (said in the
 * window, unless Undo took it back: its own line says what became of the session). A caller's text is never put on the
 * clipboard, as the dialog does for the person's own words: there it would be a planted command.
 */
function firstPrompt(who: Who, tab: Tab, m: MadeRow, text: string, quiet: boolean): Promise<keyof typeof PROMPT_NOTE> {
  return new Promise((told) =>
    sendText(
      who.label,
      tab,
      text,
      (r) => {
        if (r.ok) return told("sent");
        if (r.declined) return told("asked");
        if (!m.undone) say(`✗ The first prompt of “${m.name}” was not sent: ${r.refused.why}. ${r.refused.fix}`);
        told("not");
      },
      quiet ? "created" : true,
      { asked: () => told("asked"), stopped: () => !!m.undone },
    ),
  );
}

/** `workedThere`'s rows: every running terminal of this computer's sessions but `but`, with its launcher, its directory, its state and its account. */
const others = (but: string) =>
  sessions()
    .filter((s) => s.id !== but && (s.machine ?? LOCAL) === LOCAL)
    .flatMap((s) => tabsOf(s).filter((t) => alive(t.status())).map((t) => ({ run: s.run, dir: t.cwd, state: t.status() as string, account: t.account })));

/** The sessions a caller's line of creates stands for while it shows: the same caller's next create joins it. */
const creates = joining<MadeRow>();
function offerCreated(who: Who, m: MadeRow) {
  const made = creates.add(who.label, m, (all) => createdLine(who.label, all));
  callerOffer(createdLine(who.label, made), "Undo", () => unmake(made), made.length === 1 ? "Dismiss · the session stays" : "Dismiss · the sessions stay", "undo", made.length === 1 ? { label: "Open", act: () => show(m.id) } : undefined);
}

/**
 * Undo of a caller's creates, the person's act, in no turn (it waits for each start): a prompt not yet sent is taken
 * back at the press; then each is stopped and its row removed, by its id and the tab its create opened, never by a
 * name (a terminal of its name on this computer that it did not open is not ended, and the session is then kept; one
 * on another machine is another's). Its folder and its worktree stay on disk.
 */
function unmake(made: MadeRow[]) {
  for (const m of made) m.undone = true;
  const job = async () => {
    const gone: MadeRow[] = [];
    for (const m of made) {
      // Its start may be on its way: what it opens is what is ended.
      const tab = await m.start;
      const s = sessionOfId(m.id);
      if (!s) continue;
      try {
        await settled(s.name);
        // Its Send question, when it shows: closed with no answer.
        if (untracked(pendingSend)?.agent === s.name && untracked(screen) === "send") screen.set(null);
        await endAll(tabs().filter((t) => t.id === tab?.id));
        if (tabsOf(s).some((t) => alive(t.status()))) throw new Error(RUNS_ELSEWHERE);
        await removeSession(s.name);
        gone.push({ ...m, name: s.name });
      } catch (e) {
        say(notRemoved(s.name, explain(e)));
      }
    }
    if (gone.length) say(removedLine(gone.map((m) => m.name), gone.flatMap((m) => (m.worktree ? [m.worktree] : []))));
  };
  void job();
}

/**
 * A create's turn: the name is picked against the sessions and tabs as they are now, the row saved and its tab opened
 * behind. Nothing slow is in it (the worktree was added before, the start comes after), so the creates behind it are
 * not kept waiting past what the host allows.
 */
async function save(p: Plan, worktree: string | null): Promise<{ s: Session; m: MadeRow }> {
  const { who, launcher } = p;
  try {
    stillFits(p);
  } catch (e) {
    if (worktree) say(`✗ ${who.label} could not create “${p.base}”: the window changed meanwhile. Its worktree is kept: ${worktree}`);
    throw e;
  }
  let name = uniqueName(p.base, takenNames());
  const row = (): Session => {
    const dir = worktree ?? p.dir;
    const branch = p.worktree?.branch ?? p.repo?.branch;
    return { name, ...(p.folder ? { folder: p.folder } : {}), ...(dir ? { dir } : {}), ...(branch ? { branch } : {}), run: launcher.id, ...(p.account ? { account: p.account } : {}), ...(worktree ? { worktree: true as const } : {}) };
  };
  let s = row();
  await saveSession(s)
    .catch(async (e) => {
      // The person took the name at the same instant: once more, under the next number.
      await load().catch(() => undefined);
      const next = uniqueName(p.base, takenNames());
      if (next === name || !sessions().some((x) => x.name === name)) throw e;
      name = next;
      s = row();
      await saveSession(s);
    })
    .catch((e) => {
      // Never removed by the app: the person is told where it is.
      say(`✗ ${who.label} could not create “${name}”: ${explain(e)}${worktree ? ` Its worktree is kept: ${worktree}` : ""}`);
      refuse({ why: worktree ? NOT_SAVED_WORKTREE : NOT_SAVED, fix: LOOK });
    });
  const id = sessions().find((x) => x.name === name)?.id ?? "";

  // Behind: the tab in front and the keys stay. Its folder's tab in the top bar opens when it was closed, behind too.
  const folder = folderOf(name);
  if (folders().some((f) => f.name === folder && !f.open)) void setFolderOpen(folder, true).catch(() => undefined);
  openBehind(name);
  return { s, m: { id, name, agent: launcher.title, model: p.model, effort: p.effort, account: accountTag(accounts(), launcher.id, p.account), worktree } };
}

/**
 * After its turn, beside the other creates: the line with Undo, the start and the first prompt. The line shows from
 * the moment the row is saved: Undo pressed while it starts ends what started, and its prompt is not sent.
 */
async function begin(p: Plan, s: Session, m: MadeRow) {
  const { who, launcher } = p;
  offerCreated(who, m);
  m.start = startSaved(s, launcher, { model: p.model, effort: p.effort }).then((at) => (at >= 0 ? tabs()[at] : undefined));
  const tab = await m.start;
  let prompt: string | null = null;
  if (p.prompt && tab && !m.undone) {
    if (tab.kind === "agent") {
      // With no question only where this agent is known to have worked: in a folder new to its CLI (a new worktree,
      // or any folder nothing says it worked in) it may first ask whether to trust the folder, and the prompt and its
      // Enter would answer that. Nor a command of the CLI, nor text with a character that is not seen.
      const quiet = !m.worktree && !promptAsks(p.prompt) && workedThere(others(m.id), launcher.id, tab.cwd, p.account);
      prompt = PROMPT_NOTE[await firstPrompt(who, tab, m, p.prompt, quiet)];
    } else (say(`✗ The first prompt of “${m.name}” was not sent: Orrery's own agent takes no text sent this way. Write it in its tab.`), (prompt = PROMPT_NOTE.not));
  }
  const notes = m.undone ? [UNDONE_NOTE] : [p.typed && m.name !== p.typed ? takenNote(p.typed, m.name) : null, tab ? null : NOT_STARTED_NOTE, prompt].filter(Boolean);
  // By id: it may have been renamed while its prompt waited.
  const now = sessionOfId(m.id)?.name ?? m.name;
  return { session: m.id, name: now, state: stateOf(now), ...(notes.length ? { note: notes.join("; ") } : {}) };
}

async function create(input: Record<string, unknown>, caller: Act["caller"], limit: Limit | undefined) {
  const p = await planCreate(input, caller);
  // In no turn: a question that waits holds back no other create. It shows what the yes starts, and where.
  if (limit || p.payer) {
    const what = { name: p.base, agent: p.launcher.title, model: p.model, effort: p.effort, folder: p.folder, dir: p.dir, worktree: p.worktree?.branch, prompt: p.prompt, account: accountTag(accounts(), p.launcher.id, p.account) };
    await askPerson(createQuestion(p.who.label, [limit && limitWords("created", limit), p.payer].filter(Boolean).join(" "), what), tooLate("created"));
  }
  // Read again after the question, before a worktree is made for nothing.
  stillFits(p);
  // Before its turn too: a checkout takes seconds. The person's own `[new-session] worktrees` says where: a
  // repository's file never moves a caller's worktree.
  let worktree: string | null = null;
  if (p.worktree && p.repo)
    worktree = await addWorktree({ machine: LOCAL, top: p.repo.top, ...p.worktree, where: ownDefaults().worktrees }).catch((e: NoWorktree) => {
      say(`✗ ${p.who.label} could not create “${p.base}”: ${explain(e)}`);
      return refuse(worktreeRefused(e?.fault ?? "other"));
    });
  const { s, m } = await inMaking(() => save(p, worktree));
  return begin(p, s, m);
}

// ── `remove` ────────────────────────────────────────────────────────────────────────────────────────────────────────

/** What a caller's line of deletes stands for while it shows: the same caller's next delete joins it, and its Undo brings them all back. */
const deletes = joining<{ name: string; back: () => Promise<void> }>();
function offerDeleted(who: Who, name: string, back: () => Promise<void>) {
  const gone = deletes.add(who.label, { name, back }, (all) => deletedLine(who.label, all.map((d) => d.name)));
  // The last one deleted first: each comes back above the one that was under it. In a turn: a name is picked.
  const undo = () => void inMaking(async () => {
    for (const d of [...gone].reverse()) await d.back();
  });
  callerOffer(deletedLine(who.label, gone.map((d) => d.name)), "Undo", undo, gone.length === 1 ? "Dismiss · it stays deleted" : "Dismiss · they stay deleted", "delete");
}

/**
 * Who asks and the session are read now; the rule is `lifecycle.ts`'s `remove`, as for the person's own delete. Its
 * question is asked in no turn (a second delete meanwhile gets `QUESTION_WAITS`, not a question behind the first);
 * the removal itself is in the creates' and deletes' turn.
 */
async function removeById(id: string, caller: Act["caller"], limit: Limit | undefined) {
  const who = whoIs(caller);
  const s = found(id);
  const done = await remove(
    s.name,
    {
      who: who.label,
      limit: limit && limitWords("deleted", limit),
      ask: (q) => askPerson(q, tooLate("deleted")),
      // Over a delete's line only by joining it: another caller's, like the person's own Undo, would be lost.
      undoFree: () => {
        const shown = untracked(undoOffer)?.by ?? null;
        return shown === "delete" ? deletes.joins(who.label) : showsOver(shown, "delete");
      },
      offer: (name, back) => offerDeleted(who, name, back),
      turn: inMaking,
    },
    id,
  );
  return { id, name: s.name, removed: true, ...done };
}

// ── Places (`[[folders]] view`, 0215): a folder made for a view, and what the host did unasked ──────────────────────

/** One at a time: the name is read from the list the one before wrote. */
const inFolders = turns();
/**
 * A folder that `kind` fills, behind what is in front, with a line that opens it or takes it back. Without `many` the one
 * there is answers. Never pinned: nothing tells a press on a view's button from an agent's call, and only the person pins (0208).
 */
async function makeFolder(a: Record<string, unknown>): Promise<{ folder: string; pane: string }> {
  const kind = typeof a.kind === "string" ? a.kind : "";
  const k = untracked(() => kindOf(kind));
  if (!k?.folder) throw new Error(`${kind || "no kind"} fills no folder: pass the pane that [app.folder] of your orrery.toml names`);
  const rows = untracked(folders);
  if (rows.some((f) => f.workspace)) throw new Error("no folder made: this window shows the folders of the repository's config-ade.toml. Try again in a window opened elsewhere");
  const no = saveRefusal();
  if (no) throw new Error(`no folder made: ${no}`);
  const o: PaneOpts = typeof a.state === "string" ? { state: a.state } : {};
  const had = k.folder.many ? undefined : rows.find((f) => f.view === kind);
  if (had) return { folder: had.name, pane: untracked(() => placeOf(had.name))?.page?.id ?? addPlace(had.name, kind, o) };
  const label = k.extTitle ?? k.title;
  const typed = [...plainLine(typeof a.title === "string" ? a.title : "")].slice(0, 64).join("").trimEnd();
  const name = uniqueName(typed || k.title, rows.map((f) => f.name));
  await savePlace(name, kind, false);
  const pane = addPlace(name, kind, o);
  // By its page, not its name: the person may rename it while the line shows.
  const now = () => placeWith(pane);
  const undo = async () => {
    const at = now();
    if (at === undefined) return;
    if (untracked(folders).some((f) => f.name === at && f.pinned)) await setFolderPinned(at, false);
    await removeFolder(at);
  };
  callerOffer(`${label} made the folder “${name}”`, "Undo", () => void undo().catch((e) => say(`✗ ${explain(e)}`)), "Dismiss · the folder stays", "undo", { label: "Open", act: () => now() !== undefined && showFolder(now()!) });
  return { folder: name, pane };
}
/** Says what the host did to the folders unasked: made one for an extension, moved sessions out of one that became an extension's. */
function watchPlaces() {
  effect(() => {
    const { added = [], moved = [] } = unasked();
    untracked(() => {
      for (const m of moved) say(`“${m.folder}” is an extension's folder now: its ${sessionsWord(m.sessions)} moved to “${m.to}”`);
      if (added.length === 1) callerOffer(`${added[0]} has a folder now`, "Open", () => showFolder(added[0]));
      else if (added.length) say(`${added.length} extensions have a folder now`);
    });
  });
  // An extension installed, removed or switched: the host makes its folder as it answers this.
  on("extensions.changed", () => void load().catch(() => undefined));
}
/** The first read of the sessions, on its way: the calls that come before it ends wait for the one. */
let reading: Promise<unknown> | undefined;

async function run(a: Act, webFocused: () => boolean): Promise<unknown> {
  const arrived = Date.now();
  // The window is starting: the sessions are read first.
  if (!loaded()) await (reading ??= load().finally(() => (reading = undefined)));
  const id = typeof a.input?.id === "string" ? a.input.id : "";
  if (a.what === "rename") return inTurn(() => rename(id, a.input?.name, a.caller, arrived));
  const limit = a.ask && typeof a.ask === "object" ? a.ask : undefined;
  if (a.what === "create") return create(a.input ?? {}, a.caller, limit);
  if (a.what === "remove") return removeById(id, a.caller, limit);
  const who = whoIs(a.caller);
  if (a.what === "list") return listOf(sessions(), liveStates(), sessionFolders().map((f) => f.name), who.session);
  if (a.what === "focus") return focus(id, who, webFocused);
  if (a.what === "open") return open(id);
  return refuse({ why: `no session action ${String(a.what)}`, fix: "use list, open, focus, rename, create or remove" });
}

/**
 * Carries out each session action the host asks for, and tells the host this window listens. `list` and `focus` answer
 * at once; a rename waits for the ones before it (20 s at most, then it is refused); an `open` answers when its
 * terminal is open, beside the others; a create and a delete wait for the ones before them and, when asked, for the
 * person (20 s at most).
 * `webFocused`: the focused pane is no terminal (`main.tsx` knows).
 */
export function watchSessionActions(webFocused: () => boolean) {
  on("session.act", (a: Act) => {
    const answer = (r: { ok: true; value: unknown } | { ok: false; refused: Refused; declined?: true }) => void call("sessionActions", { op: "answer", id: a.id, ...r }).catch(() => undefined);
    void run(a, webFocused).then(
      (value) => answer({ ok: true, value }),
      (e) => answer({ ok: false, refused: refusedOf(e), ...((e as { declined?: boolean } | null)?.declined ? { declined: true as const } : {}) }),
    );
  });
  paneHooks.openFolder = (a) => inFolders(() => makeFolder(a));
  watchPlaces();
  void call("sessionActions", { op: "asker" }).catch(() => undefined);
}
