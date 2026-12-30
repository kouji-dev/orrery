// The actions `orrery.session.list`, `open`, `focus` and `rename`, run by an agent in a session or by an extension's
// view (`src/session_actions.rs`): the host asks the shell here, since the shell alone knows what is open, what has the
// keys and whether a key was just pressed. The host sends `session.act { id, what, input, caller }`; the answer is
// `orrery.sessionActions { op: "answer", id, ok: true, value }` or `{ op: "answer", id, ok: false, refused: { why, fix } }`,
// and `{ op: "asker" }` says once that this window listens. The rules are `session-acts.ts`'s.
//
// Limits: no question is asked before a rename or a start; "who" is what the caller says, not a proof; typing is a
// guess (a key in the last 5 s, or keys where the shell cannot see); one line shows at a time, the rest is in the notices.
// A caller is never told why a start or a save failed, only that it did: those words can name a path, a launcher, a
// shell, a folder or a machine, so they are said in the window and the caller is sent to the person.
import { call, explain, on } from "app/orrery.js";
import { LOCAL, current, say, screen, tabs, viewFocus } from "app/state.js";
import { nameProblem, renaming } from "app/panels.js";
import { windowActive } from "app/caret.js";
import { question } from "./bits.js";
import { feedbackOpen } from "./feedback-dialog.js";
import { liveStates, startSession, stateOf } from "./lifecycle.js";
import { FAILED, LATE, LOOK, MAX_STARTS, NOT_RENAMED, NOT_SAVED, forCaller, halfRenamed, late, listOf, markProblem, nameRefusal, notStarted, ours, renamedLine, resolve, showLine, typing, undoRefusal, undoneLine, whoOf, workspaceRefusal, type Refused } from "./session-acts.js";
import { renameRow, renamingSession } from "./session-menu.js";
import { folders, load, loaded, sessionOfId, sessions, type Session } from "./sessions.js";
import { callerOffer } from "./statusbar.js";
import { openBehind, showSession, shownTab, whereOpen } from "./tabs.js";
import { saveRefusal } from "./trouble.js";

/** What the host asks. `caller`: an agent's terminal id (`session`), or an extension's id and listing title. */
interface Act {
  id: number;
  what: "list" | "open" | "focus" | "rename";
  input?: { id?: unknown; name?: unknown } | null;
  caller?: { kind?: string; session?: string; ext?: string; title?: string } | null;
}
/** Who asks: for a line, and (an agent) its session's name. */
interface Who {
  label: string;
  session?: string;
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

/** The caller as the shell knows it: an agent's terminal is one of this computer's tabs (only its node takes the call). */
function whoIs(caller: Act["caller"]): Who {
  const c = caller ?? undefined;
  if (c?.kind === "extension") return { label: whoOf(c, undefined) };
  const session = c?.session ? tabs().find((t) => t.kind !== "view" && t.machine === LOCAL && t.terminal === c.session)?.name : undefined;
  return { label: whoOf(c, session), session };
}

function found(id: string): Session {
  const r = resolve(sessions(), id);
  return "session" in r ? r.session : refuse(r.refused);
}

/** Show pressed, or `focus` with nobody typing: by id, since the name may have changed since. */
function show(id: string) {
  const s = sessionOfId(id);
  if (s) showSession(s.name);
  else say("✗ That session is gone: nothing to show.");
}

function focus(id: string, who: Who, webFocused: () => boolean) {
  const s = found(id);
  // Keys the shell cannot see: a dialog or a screen, a name field, a view, a web pane, Orrery's own agent.
  const held = !!(screen() || question() || feedbackOpen() || renamingSession() || renaming() || viewFocus() || webFocused() || current()?.kind === "orrery");
  if (!typing({ now: Date.now(), lastKey, held, active: windowActive() })) {
    showSession(s.name);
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
  // `startSession`, not `start`: its rejection is known here. The person reads why, as for their own start; the caller does not.
  const start = startSession(s)
    .then(answer, (e) => (say(`✗ ${notStarted(s.name)}: ${explain(e)}`), refuse({ why: notStarted(s.name), fix: LOOK })))
    .finally(() => opening.delete(id));
  opening.set(id, start);
  return start;
}

/** Renames, and an Undo's rename back, one after the other: each sees the names the one before left. */
let chain: Promise<unknown> = Promise.resolve();
/** No count here: the host lets 16 calls wait at most, and the person's Undo is never refused for a count. */
function inTurn<T>(job: () => Promise<T>): Promise<T> {
  const r = chain.then(job);
  chain = r.catch(() => undefined);
  return r;
}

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
  if (saveRefusal()) refuse({ why: "config-ade.toml is not read, so no name can be saved", fix: "the person fixes the file: the line at the bottom of the window says where" });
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
  callerOffer(renamedLine(who.label, who.session === was, was, name), "Undo", () => undo(id, was, name), "Dismiss · the name stays", "rename");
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

/** The first read of the sessions, on its way: the calls that come before it ends wait for the one. */
let reading: Promise<unknown> | undefined;

async function run(a: Act, webFocused: () => boolean): Promise<unknown> {
  const arrived = Date.now();
  // The window is starting: the sessions are read first.
  if (!loaded()) await (reading ??= load().finally(() => (reading = undefined)));
  const id = typeof a.input?.id === "string" ? a.input.id : "";
  if (a.what === "rename") return inTurn(() => rename(id, a.input?.name, a.caller, arrived));
  const who = whoIs(a.caller);
  if (a.what === "list") return listOf(sessions(), liveStates(), folders().map((f) => f.name), who.session);
  if (a.what === "focus") return focus(id, who, webFocused);
  if (a.what === "open") return open(id);
  return refuse({ why: `no session action ${String(a.what)}`, fix: "use list, open, focus or rename" });
}

/**
 * Carries out each session action the host asks for, and tells the host this window listens. `list` and `focus` answer
 * at once; a rename waits for the ones before it (20 s at most, then it is refused); an `open` answers when its
 * terminal is open, beside the others.
 * `webFocused`: the focused pane is no terminal (`main.tsx` knows).
 */
export function watchSessionActions(webFocused: () => boolean) {
  on("session.act", (a: Act) => {
    const answer = (r: { ok: true; value: unknown } | { ok: false; refused: Refused }) => void call("sessionActions", { op: "answer", id: a.id, ...r }).catch(() => undefined);
    void run(a, webFocused).then(
      (value) => answer({ ok: true, value }),
      (e) => answer({ ok: false, refused: refusedOf(e) }),
    );
  });
  void call("sessionActions", { op: "asker" }).catch(() => undefined);
}
