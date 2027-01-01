// The rules of the session actions (`orrery.session.list`, `open`, `focus`, `rename`, `create`, `remove`), with no
// import: node runs it as it is (`session-acts.test.ts`). `session-actions.ts` binds them to the shell; `lifecycle.ts`
// uses the offer's rule and a caller's delete's.

/** A refusal as the host passes it on (`CallError::refused`): why, and what to do next. */
export interface Refused {
  why: string;
  fix: string;
}
/** What the rules read of a `[[sessions]]` row. */
export interface Row {
  id?: string;
  name: string;
  folder?: string;
  /** Set in a repository's own config-ade.toml, not the person's. */
  workspace?: boolean;
  /** The person's account it is on; none: the usual one. */
  account?: string;
}

/** A key reached a terminal less than this ago: the person is typing. */
export const TYPING_MS = 5000;
/** The most starts asked through `open` on their way together. */
export const MAX_STARTS = 4;

/**
 * `list`'s answer: each session's id, name, state, folder's name and account (an added one), and nothing else of its row (never its directory,
 * branch, machine, launcher, shell or the agent CLI's own conversation id). `live`: each running session's state by
 * name; `folders`: the folders' names, in order (a session naming none that exists reads as the first one, as the
 * sidebar shows it). `caller`: the asking session's name; `current` is its id, absent when it is no saved session.
 */
export function listOf(sessions: Row[], live: Map<string, string>, folders: string[], caller: string | undefined) {
  const known = new Set(folders);
  const first = folders[0] ?? "";
  let current: string | undefined;
  const rows = sessions.map((s) => {
    if (s.name === caller) current = s.id;
    return { id: s.id, name: s.name, state: live.get(s.name) ?? "stopped", folder: s.folder && known.has(s.folder) ? s.folder : first, ...(s.account ? { account: s.account } : {}) };
  });
  return current === undefined ? { sessions: rows } : { sessions: rows, current };
}

/**
 * The person is typing in this window: a key reached one of its terminals less than `TYPING_MS` ago, or the keys are
 * `held` where the shell cannot see them (a dialog or a screen, a name field, a view, a web pane, Orrery's own agent).
 * Nobody types in a window that is not the active one.
 */
export const typing = (f: { now: number; lastKey: number; held: boolean; active: boolean }): boolean => f.active && (f.held || f.now - f.lastKey < TYPING_MS);

/** The session a caller means: its id first; a name is only read to say which id to pass. */
export function resolve<S extends Row>(sessions: S[], id: string): { session: S } | { refused: Refused } {
  const session = sessions.find((s) => s.id === id);
  if (session) return { session };
  const named = sessions.find((s) => s.name === id);
  if (named) return { refused: { why: `${id} is a session's name, not an id`, fix: `pass its id, ${named.id}` } };
  return { refused: { why: `no session ${id}`, fix: "run orrery.session.list for the ids" } };
}

const HIDDEN = /["\u201c\u201d]|[\p{Cf}\p{Zl}\p{Zp}\u00a0]/u;
/**
 * What is wrong with a name a caller gives, beyond a person's own rules; null: nothing. Its name is drawn between “ ”
 * in the footer's line, so it holds no quotation mark; and nothing that is not seen or that turns the text (by category:
 * format characters, so direction marks and zero-width ones, the line and paragraph separators, the no-break space),
 * which would let it read as the app's own words. A person may type any of them in their own rename.
 * Limit: a joiner is a format character, so an emoji made of several joined (a family) is refused too.
 */
export function markProblem(name: string): string | null {
  const m = HIDDEN.exec(name);
  if (!m) return null;
  return /["\u201c\u201d]/.test(m[0]) ? "it holds a quotation mark" : `it holds the hidden character U+${m[0].codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}`;
}
/** A name's problem, as a sentence, in a refusal. */
export const nameRefusal = (sentence: string): Refused => ({ why: `the name does not fit: ${sentence.replace(/\.$/, "")}`, fix: "pass another name" });

/**
 * Who asked for a line of the footer: the person (a press), a caller's delete with its Undo, a caller's other act that
 * carries an Undo (a rename, a create), or another line nobody pressed for (a caller's Show, a view's notice).
 */
export type By = "person" | "delete" | "undo" | "caller";
/**
 * A new offer shows over the one shown, but: nothing a caller sends shows over the person's own (a delete's Undo); a
 * caller's delete ranks as the person's own, since its Undo is the only way back to the row, and gives way only to the
 * person's and to a delete that joins it (the same caller's next one: `session-actions.ts` lets no other through);
 * only a newer caller's Undo shows over a caller's Undo (a Show line or a view's notice would take the Undo away).
 */
export const showsOver = (shown: By | null, next: By): boolean =>
  next === "person" || shown === null || shown === "caller" || (shown === "undo" && next !== "caller") || (shown === "delete" && next === "delete");

/** Why Undo of a rename to `name` does nothing, as said; null: `row` is still called `name`, it goes back. */
export function undoRefusal(row: { name: string } | undefined, name: string): string | null {
  if (!row) return `✗ “${name}” is gone: not undone`;
  return row.name === name ? null : `✗ “${name}” is called “${row.name}”: not undone`;
}
/** Said once Undo put the name back. */
export const undoneLine = (name: string, was: string): string => `✓ “${name}” is “${was}” again`;

/**
 * Who asks, for a line: a session by its name (`name`: its terminal's tab), an extension by the title the host sends,
 * else its id. Always with its kind first and the name between “ ”: a title cannot pass for the app's words, nor an
 * extension for a session. A terminal's name or a title that could not stand between the quotes (`markProblem`: a
 * quotation mark, a direction mark) is left out: the person named neither. What the caller says, not a proof.
 */
export function whoOf(caller: { kind?: string; ext?: string; title?: string } | undefined, name: string | undefined): string {
  const fit = (v: string | undefined) => (v && !markProblem(v) ? v : undefined);
  if (caller?.kind === "extension") {
    const title = fit(caller.title) ?? fit(caller.ext);
    return title ? `Extension “${title}”` : "An extension";
  }
  return fit(name) ? `Session “${name}”` : "A session";
}
/** The footer's line after a caller's rename. Names between “ ”, which a caller's name cannot hold (`markProblem`). */
export const renamedLine = (who: string, itself: boolean, was: string, name: string): string =>
  itself ? `Session “${was}” renamed itself to “${name}”` : `${who} renamed “${was}” to “${name}”`;
/** The footer's line when `focus` leaves the tab of someone typing. */
export const showLine = (who: string, name: string): string => `${who} asks to show “${name}”`;

// ── What a caller is told when something fails: a fixed sentence ────────────────────────────────────────────────────
/** The fix of every failure whose own words stay in the window. */
export const LOOK = "the Orrery window says why: ask the person to look";
const OURS = Symbol("a refusal these rules wrote");
/** A refusal written here, as thrown: the one kind whose words a caller gets as they are. */
export const ours = (r: Refused) => ({ refused: r, [OURS]: true });
/**
 * What a caller gets for the rejection `e`: a refusal written here as it is; for anything else (a start's, the host's,
 * a node's, an error's own words) the fixed `why` and `LOOK`. Those words can name a path, a launcher, a shell, a
 * folder or a machine, which `list` never gives: they are said in the window, to the person, by the one who calls this.
 */
export function forCaller(e: unknown, why: string): Refused {
  const o = e as { refused?: Refused; [OURS]?: boolean } | null;
  return o && typeof o === "object" && o[OURS] === true && o.refused ? o.refused : { why, fix: LOOK };
}
/** `open`: the start failed. */
export const notStarted = (name: string): string => `${name} did not start`;
/** `rename`: the host did not write the row. */
export const NOT_SAVED = "config-ade.toml could not be saved";
/** `rename`: the row was written, the node refused the terminal's name, and the row went back. */
export const NOT_RENAMED = "its terminal did not take the name, so the session is called as before";
/** `rename`: as `NOT_RENAMED`, but the row could not go back. */
export const halfRenamed = (was: string, name: string): string => `the session is saved as “${name}” but its terminal is still “${was}”`;
/** Anything else that fails in the window. */
export const FAILED = "the session action failed in the Orrery window";

/**
 * `open` never starts a session set in a repository's own config-ade.toml (the host marks its row `workspace`): what
 * it runs was written by whoever wrote the repository, not picked by the person, so only their press starts it.
 */
export const workspaceRefusal = (name: string): Refused => ({ why: `${name} is set in this repository's config-ade.toml, so only the person starts it`, fix: "ask the person to press Start" });
/**
 * No caller starts an agent whose launcher an extension of the repository declares (the host marks its row
 * `workspace`): its program was written by whoever wrote the repository, and it can take the id of a known one.
 * `name`: what the caller passed, an agent's id (`create`) or a session (`open`), never the launcher's own title.
 */
export const repositoryAgent = (name: string, fix: string): Refused => ({ why: `${name} is set in this repository, so only the person starts it`, fix });

/** A rename waited longer than this for its turn: the host stopped waiting for the answer (20 s), so it is not done. */
export const LATE_MS = 20_000;
export const late = (arrived: number, now: number): boolean => now - arrived > LATE_MS;
export const LATE: Refused = { why: "the window was busy", fix: "run it again" };

// ── `orrery.session.create` and `orrery.session.remove` (proposed decision 0209) ────────────────────────────────────
/** A session a caller made, as its line names it: its agent by its launcher's title. */
export interface Made {
  name: string;
  agent: string;
  model?: string;
  effort?: string;
  /** The account it is on, once its agent has more than one. */
  account?: string;
}
/** An agent with its model and effort, when picked: `Codex, gpt-5.3-codex, high`. */
export const agentWords = (m: { agent: string; model?: string; effort?: string }): string => [m.agent, m.model, m.effort].filter(Boolean).join(", ");
/**
 * The footer's line after a caller's creates, one line per caller while it shows: the one session with its agent, or
 * how many (its Undo then removes them all).
 */
export const createdLine = (who: string, made: Made[]): string => (made.length === 1 ? `${who} created “${made[0].name}” · ${agentWords(made[0])}${made[0].account ? ` · ${made[0].account}` : ""}` : `${who} created ${made.length} sessions`);
/** The footer's line after a caller's deletes of stopped sessions, one line per caller while it shows: its Undo brings them all back. */
export const deletedLine = (who: string, names: string[]): string => (names.length === 1 ? `${who} deleted “${names[0]}”` : `${who} deleted ${names.length} sessions`);
/**
 * Said once Undo of a caller's creates removed them. Nothing leaves the disk: `worktrees`, the folders git made for
 * them, are named to the person (never to a caller).
 */
export function removedLine(names: string[], worktrees: string[]): string {
  const what = names.length === 1 ? `✓ “${names[0]}” is removed. Its folder stays.` : `✓ ${names.length} sessions are removed. Their folders stay.`;
  return worktrees.length ? `${what} ${worktrees.length === 1 ? "Its worktree" : "Their worktrees"}: ${worktrees.join(", ")}` : what;
}
/** Undo of a create left one session: said. */
export const notRemoved = (name: string, why: string): string => `✗ “${name}” is not removed: ${why}`;
/** Undo found a live terminal of the session's name that the create did not open: it is not ended. */
export const RUNS_ELSEWHERE = "it runs in a terminal this did not open. Stop it and delete it yourself";

/** `create`'s `note`s: what was changed, or what waits. Joined with `; `. */
export const takenNote = (wanted: string, name: string): string => `the name ${wanted} was taken: it is called ${name}`;
export const NOT_STARTED_NOTE = "saved, but it did not start: the window says why";
/** What became of the first prompt: sent with no press, waiting in the Send question, or not sent. */
export const PROMPT_NOTE = {
  sent: "the first prompt was sent",
  asked: "the first prompt waits for the person's Send",
  not: "the first prompt was not sent: the window says why",
} as const;
/** `create`'s `note` when the person pressed Undo before it answered. */
export const UNDONE_NOTE = "the person pressed Undo: the session is removed";
/**
 * A first prompt that is never sent with no press, whatever else holds: a command of the agent's CLI (`!` runs a
 * shell, `/` a command of its own, after any white space), or text with a character that is not seen as it is (by
 * category: format characters, so zero-width and direction marks and joiners; the line and paragraph separators;
 * the variation selectors).
 */
export const promptAsks = (text: string): boolean => /^\s*[!/]/.test(text) || /[\p{Cf}\p{Zl}\p{Zp}\ufe00-\ufe0f\u180b-\u180d\u180f\u{e0100}-\u{e01ef}]/u.test(text);
/**
 * Whether this agent is known to have worked a turn in exactly this directory, so its CLI asks nothing about the
 * folder before it reads a prompt: a session of the same launcher, in the same directory (compared as text) on this
 * computer, whose terminal says it is working or has finished a turn. A conversation id is no evidence (Orrery may
 * give one at the start), nor is a terminal that only runs or waits for an answer.
 * On the same `account` too: each keeps its own answers about folders.
 * Limit: only what is running now counts; a session that worked there yesterday and is stopped does not.
 */
export const workedThere = (rows: { run?: string; dir: string; state?: string; account?: string }[], agent: string, dir: string, account = ""): boolean =>
  rows.some((r) => r.run === agent && r.dir === dir && (r.account ?? "") === account && (r.state === "working" || r.state === "done"));
/** `remove`'s `note` for a session made with its own worktree. */
export const WORKTREE_STAYS = "its worktree stays on disk";

/** No session is made while the list shown is a repository's: its `[[sessions]]` replace the person's, so the new row would be saved and never listed. */
export const WORKSPACE_LIST: Refused = { why: "the sessions shown come from this repository's config-ade.toml", fix: "ask the person to make the session" };
/** A session set in a repository's own file is not the window's to remove. */
export const workspaceKept = (name: string): Refused => ({ why: `${name} is set in this repository's config-ade.toml, so the app cannot remove it`, fix: "ask the person" });
/** config-ade.toml does not read: nothing can be saved (`what`: a name, a session, a delete). */
export const notRead = (what: string): Refused => ({ why: `config-ade.toml is not read, so no ${what} can be saved`, fix: "the person fixes the file: the line at the bottom of the window says where" });
/** `folder` names no folder of the sidebar: none is made for a caller. */
export const noFolder = (folder: string, names: string[]): Refused => ({ why: `no folder ${folder} in the sidebar`, fix: names.length ? `pass one of: ${names.join(", ")}; or leave folder out` : "leave folder out" });
/** `remove`: its terminal could not be ended. */
export const notStopped = (name: string): string => `${name} did not stop, so it is kept`;
/** The session was renamed or removed while the person was asked. */
export const CHANGED: Refused = { why: "the session changed while the person was asked", fix: "run orrery.session.list, then run it again" };
/** `create`: the row was not written after its worktree was made; the worktree is never removed by the app. */
export const NOT_SAVED_WORKTREE = "config-ade.toml could not be saved, and the worktree made for the session is kept";
/**
 * What a caller is told when no worktree was made, by git's fault (`spawn.ts` `worktreeFault`; `none`: git could not be
 * asked at all). git's own words name folders: they are said in the window.
 */
export function worktreeRefused(fault: string): Refused {
  if (fault === "checked-out") return { why: "that branch is checked out in another folder already", fix: "pass another branch as worktree, or leave worktree out" };
  if (fault === "folder-exists") return { why: "the worktree's folder exists already", fix: LOOK };
  if (fault === "no-branch" || fault === "branch-exists") return { why: "git does not take that as a branch", fix: "pass another branch name" };
  return { why: fault === "none" ? "no worktree could be made" : "git could not add the worktree", fix: LOOK };
}

// The person is asked in the window when the host says a limit was passed (`ask`), and before a delete that has no Undo.
/** How long a caller's question waits for a press: the host gives the whole call 35 s. */
export const ASK_MS = 20_000;
/** A no pressed after its caller was refused (`UNANSWERED`) never reaches the host: the shell holds it this long, and refuses every caller's question meanwhile, as the host does after a no it hears. */
export const NO_HOLDS_MS = 600_000;
export const DECLINED: Refused = { why: "the person said no in the Orrery window", fix: "do not run it again unless the person asks you to" };
export const QUESTION_WAITS: Refused = { why: "another question from an agent waits for the person", fix: "run it again when it is answered" };
export const UNANSWERED: Refused = { why: "nobody answered in the Orrery window within 20 s", fix: "ask the person to look at the window, then run it again" };
/** A press on a question whose caller was refused already (`UNANSWERED`): nothing is done, and this is said. */
export const tooLate = (done: "created" | "deleted"): string => `✗ Too late: the agent had stopped waiting, nothing was ${done}.`;
/** A caller's question, for the confirm dialog: Cancel, Esc, a press outside and Enter all say no. */
export interface Asking {
  title: string;
  text: string;
  yes: string;
}
/** The limit the host says was reached (`ask`): `n` in `per` (`10 minutes`, `24 hours`), for all callers together. The host counts; no number is written here. */
export interface Limit {
  n: number;
  per: string;
}
export const limitWords = (done: "created" | "deleted", l: Limit): string => `Agents and extensions have ${done} ${l.n} sessions in ${l.per}.`;
/** A caller named another account than the session would get: which one pays is the person's to say. */
export const accountWords = (named: string, would: string): string => `It would be on ${would}. This asks for ${named}, which is what pays then.`;
/** The most of a folder or a prompt a question draws, on one line. */
const LINE = 120;
/**
 * The question before a create past a limit, or on another account. It shows what the person says yes to: the agent, the directory it starts
 * in (its end, when long: that is what tells two apart) and the first prompt (its start, on one line, with how long it
 * is). `limit`: `limitWords`, `accountWords` or both.
 */
export function createQuestion(who: string, limit: string, what: Made & { folder: string; dir: string; worktree?: string; prompt: string }): Asking {
  const dir = [...what.dir];
  const prompt = [...what.prompt.trim().replace(/\s+/g, " ")];
  const lines = [
    `“${what.name}”: ${agentWords(what)}${what.account ? ` on ${what.account}` : ""}${what.folder ? ` in ${what.folder}` : ""}`,
    `It starts in ${what.worktree ? `a new worktree of ${what.worktree}, made from ` : ""}${!dir.length ? "your home folder" : dir.length > LINE ? `…${dir.slice(1 - LINE).join("")}` : what.dir}`,
    ...(prompt.length ? [`Its first prompt, ${[...what.prompt].length} characters: ${prompt.length > LINE ? `${prompt.slice(0, LINE - 1).join("")}…` : prompt.join("")}`] : []),
  ];
  return { title: `Let ${who} create another session?`, text: `${limit}\n\n${lines.join("\n")}`, yes: "Create" };
}
/**
 * Why a caller's delete asks first, each a sentence of the question: its terminal runs (`run`: its state), it was made
 * with its own worktree, the person's own Undo shows (the caller's line could not, so there would be no way back), its
 * row has a key Orrery does not know (an Undo would lose it), the host says a limit was passed (`limit`: `limitWords`),
 * or some of its comments were never sent (`unsent`: those words are nowhere else).
 */
export interface DeleteWhy {
  run?: string | null;
  worktree?: boolean;
  undoShown?: boolean;
  odd?: boolean;
  limit?: string;
  unsent?: number;
}
export const deleteAsksFor = (w: DeleteWhy): boolean => !!(w.run || w.worktree || w.undoShown || w.odd || w.limit || w.unsent);
/** Said of a session with comments that wait to be sent, whoever deletes it. */
export const neverSent = (n: number): string => (n === 1 ? "1 of its comments was never sent." : `${n} of its comments were never sent.`);
export function deleteQuestion(who: string, name: string, w: DeleteWhy): Asking {
  const doing = w.run === "working" ? "its agent is working" : w.run === "needs-you" ? "its agent is waiting for you" : "it is running";
  const parts = [
    `${who} asks to delete it.`,
    ...(w.limit ? [w.limit] : []),
    ...(w.run ? [`It stops: ${doing}. Stopping cannot be undone.`] : []),
    ...(w.worktree ? ["It was made with its own worktree, which stays on disk with no session."] : []),
    ...(w.odd ? ["Its row has a key Orrery does not know: an Undo would lose it."] : []),
    ...(w.unsent ? [neverSent(w.unsent)] : []),
    ...(w.undoShown && !w.run ? ["An Undo is showing, so this delete would have none."] : []),
    "Its files stay.",
  ];
  return { title: `Delete session “${name}”?`, text: parts.join(" "), yes: "Delete" };
}
