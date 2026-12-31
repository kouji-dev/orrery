// The line of a session: what it is for, as the person wrote it, else the title its agent gave its window. No drawing
// and no imports (node runs it as it is, `lines.test.ts`); `session-menu.tsx`'s `sessionLine` reads the window's state.

/** As much of a line as is drawn or kept, in characters. */
const LINE_MAX = 300;
/** What is not seen or turns the text around, as the host's `plain_line` drops it (`orrery-proto`): the same list, changed in both. */
const UNSEEN = /[\p{Cc}\u00ad\u061c\u115f\u1160\u180e\u200b-\u200f\u202a-\u202e\u2060-\u2069\u3164\ufeff\u{e0000}-\u{e007f}\u{e0100}-\u{e01ef}]/gu;

/** A text from outside as one plain line; `""` when nothing of it is seen. */
export const plainLine = (text: string): string => [...text.replace(/[\n\r\t\u2028\u2029]/g, " ").replace(UNSEEN, "").trim()].slice(0, LINE_MAX).join("").trimEnd();

/** The signs before a title's words (`✳`, a spinner's turn): cut, so a sign that turns does not change the line. What opens a word (`[`, `"`, `#`) or a path stays. */
const MARKS = /^(?:[^\p{L}\p{N}]*\s)?[^\p{L}\p{N}\p{Ps}\p{Pi}"'#@~\\/.]*/u;
/** A path: `~/x`, `C:\x`, `\\server\x`, `/home/me`; not `/review the code`. */
const PATH = /^(?:~(?:[\\/]|$)|[a-z]:(?:[\\/]|$)|\\\\|\/(?:\S*$|[^\s/]+\/))/i;
/** Windows' own titles: `claude.exe`, `cmd.exe - claude`, `Administrator: C:\…\cmd.exe - claude`, a folder with spaces in its path too. */
const EXE = /^\S+\.exe(?: - .*)?$|[a-z]:\\(?:\S*\.exe\b|[^:*?"<>|]*\.exe(?: - .*)?$)/i;
const BETWEEN = /\s+[-–—·|:]\s+|:\s+/;

/**
 * A window's title as a session's line, or `""` when it says nothing the window does not say already: a path, a program,
 * or only `names` (its agent's title and command, its own name, its folder's), alone or joined (`Claude Code - payments`).
 */
export function titleLine(title: string, names: readonly (string | undefined)[]): string {
  const line = plainLine(title).replace(MARKS, "");
  if (!/[\p{L}\p{N}]/u.test(line) || PATH.test(line) || EXE.test(line)) return "";
  const known = new Set(names.map((n) => n?.trim().toLowerCase()));
  const low = line.toLowerCase();
  return known.has(low) || low.split(BETWEEN).every((part) => known.has(part)) ? "" : line;
}

/** What a session's line is made of. */
export interface Said {
  /** The line the person wrote. */
  line?: string;
  /** Its launcher; none: a shell, whose title is a path or a `user@host`. */
  run?: string;
  /** Its state (`stateOf`). */
  state: string;
  title: string;
  names: readonly (string | undefined)[];
}

/**
 * The person's line, else its agent's title. No title while it is stopped (the program that set it has ended), and none
 * while it needs the person: any text a program prints can set one, and it would stand beside the question.
 */
export const lineOf = (s: Said): string => s.line || (s.run && s.state !== "stopped" && s.state !== "needs-you" ? titleLine(s.title, s.names) : "");
