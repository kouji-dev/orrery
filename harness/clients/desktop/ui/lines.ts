// The line of a session: what it is for, as the person wrote it, else as their agent did (decision 0213), else the title
// its agent gave its window; and when the window asks for a written one. No drawing and no imports (node runs it as it
// is, `lines.test.ts`); `session-menu.tsx` reads the window's state.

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
  /** The line the person's agent wrote for it. */
  written?: string;
  /** Its launcher; none: a shell, whose title is a path or a `user@host`. */
  run?: string;
  /** Its state (`stateOf`). */
  state: string;
  title: string;
  names: readonly (string | undefined)[];
}

/**
 * The person's line, else the written one, else its agent's title. Only the person's while it is stopped (the run the
 * others tell of has ended), and while it needs the person: words a program or a model chose would stand beside the question.
 */
export const lineOf = (s: Said): string => s.line || (s.run && s.state !== "stopped" && s.state !== "needs-you" ? s.written || titleLine(s.title, s.names) : "");

/** A tooltip's last line while `shown` is the written line; `""` over any other. `own`: what the person wrote. */
export const writerOf = (s: { own?: string; written?: string; writtenBy?: string }, shown: string): string =>
  !s.own && s.written && s.written === shown ? `Written by ${plainLine(s.writtenBy ?? "") || "your agent"}` : "";

// ── When the window asks for a line ─────────────────────────────────────────────────────────────────────────────

/** `about.writes`: at which moment it asks by itself; `never`: only from a folder's menu; null: nothing is asked. */
export type Writes = "finish" | "start" | "never" | null;

/**
 * Follows the terminals: each look answers those whose moment it is. `finish`: one now done or waiting for the person;
 * `start`: one at work for the first time. A terminal seen for the first time has no moment: it was so before the window.
 */
export function moments(): (now: readonly { id: string; state: string }[], when: Writes) => string[] {
  let was = new Map<string, { state: string; worked: boolean }>();
  return (now, when) => {
    const due: string[] = [];
    const next: typeof was = new Map();
    for (const { id, state } of now) {
      const old = was.get(id);
      next.set(id, { state, worked: old?.worked || state !== "running" });
      if (!old || old.state === state) continue;
      if (when === "finish" ? state === "done" || state === "needs-you" : when === "start" && state === "working" && !old.worked) due.push(id);
    }
    was = next;
    return due;
  };
}
