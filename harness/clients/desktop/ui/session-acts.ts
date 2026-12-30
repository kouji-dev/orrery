// The rules of the four session actions (`orrery.session.list`, `open`, `focus`, `rename`), with no import: node runs it
// as it is (`session-acts.test.ts`). `session-actions.ts` binds them to the shell; `lifecycle.ts` uses the offer's rule.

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
}

/** A key reached a terminal less than this ago: the person is typing. */
export const TYPING_MS = 5000;
/** The most starts asked through `open` on their way together. */
export const MAX_STARTS = 4;

/**
 * `list`'s answer: each session's id, name, state and folder's name, and nothing else of its row (never its directory,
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
    return { id: s.id, name: s.name, state: live.get(s.name) ?? "stopped", folder: s.folder && known.has(s.folder) ? s.folder : first };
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
 * Who asked for a line of the footer: the person (a press), a caller's rename (its Undo), or another line nobody
 * pressed for (a caller's Show, a view's notice).
 */
export type By = "person" | "rename" | "caller";
/**
 * A new offer shows over the one shown, but: nothing a caller sends shows over the person's own (a delete's Undo), and
 * only a newer rename shows over a rename's Undo (a Show line or a view's notice would take the Undo away).
 */
export const showsOver = (shown: By | null, next: By): boolean => next === "person" || shown === null || shown === "caller" || (shown === "rename" && next === "rename");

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
 * extension for a session. What the caller says, not a proof.
 */
export function whoOf(caller: { kind?: string; ext?: string; title?: string } | undefined, name: string | undefined): string {
  if (caller?.kind === "extension") {
    const title = caller.title || caller.ext;
    return title ? `Extension “${title}”` : "An extension";
  }
  return name ? `Session “${name}”` : "A session";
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

/** A rename waited longer than this for its turn: the host stopped waiting for the answer (20 s), so it is not done. */
export const LATE_MS = 20_000;
export const late = (arrived: number, now: number): boolean => now - arrived > LATE_MS;
export const LATE: Refused = { why: "the window was busy", fix: "run it again" };
