// A Markdown file's preview, apart from drawing (nsh's TextView draws it): which files have one, the three forms,
// the text it is given (an HTML `<img>` left out for its alt text), and where a Markdown image is read from.

export type MdMode = "source" | "preview" | "both";

export const MD_LABEL: Record<MdMode, string> = { source: "Source", preview: "Preview", both: "Both" };

export function isMarkdown(path: string): boolean {
  return /\.(md|markdown|mdown|mkdn?|mdx)$/i.test(path);
}

/** The form after `m`, as alt+p goes: source, preview, both, source. */
export function nextMd(m: MdMode): MdMode {
  return m === "source" ? "preview" : m === "preview" ? "both" : "source";
}

const alt = (text: string) => `_[image${text.trim() ? `: ${text.trim()}` : ""}]_`;

/**
 * `md` with each HTML image (`<img alt="…">`, never read as markup) as `_[image: alt]_`; Markdown images and code
 * blocks as they are.
 * shortcut: a tag written inside inline code (`` `<img>` ``) is replaced too; rare in prose, fix with a real parse.
 */
export function forPreview(md: string): string {
  let fence: string | null = null;
  return md
    .split("\n")
    .map((line) => {
      const f = line.match(/^\s{0,3}(`{3,}|~{3,})/);
      if (f) {
        if (fence === null) fence = f[1][0];
        else if (f[1][0] === fence) fence = null;
        return line;
      }
      if (fence !== null) return line;
      return line.replace(/<img\b[^>]*>/gi, (tag) => alt(tag.match(/\balt\s*=\s*["']([^"']*)["']/i)?.[1] ?? ""));
    })
    .join("\n");
}

/** Where an image's `src` is: a file (`path`, absolute) or a URL nsh's Image loads; `null` for any other scheme. */
export type ImageAt = { path: string } | { url: string } | null;

const decoded = (s: string) => {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
};

/**
 * Where `src`, written in Markdown file `file`, is: https/http and `data:image/` as URLs; a `file:` URL, an absolute
 * path, or a path relative to the file's folder (`./`, `..`; query and fragment dropped) as a file path, with the
 * file's own separator.
 */
export function imageAt(src: string, file: string): ImageAt {
  const s = src.trim();
  if (!s) return null;
  if (/^(https?:|data:image\/)/i.test(s)) return { url: s };
  if (/^file:/i.test(s)) {
    const p = decoded(s.replace(/^file:(\/\/(localhost)?)?/i, "").replace(/[?#].*$/, ""));
    return { path: /^\/[a-z]:/i.test(p) ? p.slice(1) : p };
  }
  if (/^[a-z][a-z0-9+.-]*:/i.test(s) && !/^[a-z]:[\\/]/i.test(s)) return null;
  const rel = decoded(s.replace(/[?#].*$/, ""));
  if (/^([a-z]:)?[\\/]/i.test(rel)) return { path: rel };
  const sep = file.includes("\\") ? "\\" : "/";
  const parts = file.split(/[\\/]/).slice(0, -1);
  // The root (`C:`, or the empty part before a leading `/`) is never gone above.
  const floor = parts.length > 0 && (parts[0] === "" || /^[a-z]:$/i.test(parts[0])) ? 1 : 0;
  for (const part of rel.split(/[\\/]/)) {
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (parts.length > floor) parts.pop();
    } else parts.push(part);
  }
  return { path: parts.join(sep) || sep };
}

/** The most of a file the preview draws: it parses the whole text again on each edit (about 1 s per 256 KB, debug). */
export const PREVIEW_CAP = 256 * 1024;

/** `md` cut to `cap` characters at the end of a line, and whether it was cut. */
export function capped(md: string, cap = PREVIEW_CAP): { text: string; cut: boolean } {
  if (md.length <= cap) return { text: md, cut: false };
  const end = md.lastIndexOf("\n", cap);
  return { text: md.slice(0, end > 0 ? end : cap), cut: true };
}


/** The space above a block drawn on its own, as nsh spaces the blocks of one document: none first, list items close, a heading apart. */
export function gapAbove(before: Block["kind"] | undefined, kind: Block["kind"]): number {
  if (!before) return 0;
  if (kind === "item" && before === "item") return 4;
  return kind === "heading" ? 24 : 11;
}

/** The form a file opens in: a Markdown file on its preview (changed or not), else a changed one on its changes. */
export function openingForm(path: string, changed: boolean, line: boolean): "preview" | "changes" | "file" {
  if (line) return "file";
  return isMarkdown(path) ? "preview" : changed ? "changes" : "file";
}

/** What a press on a preview link does: open it outside (`web`), open a file of the folder (`file`), or nothing. */
export type LinkTo = { web: string } | { file: string } | null;

/** Where `url`, a link in Markdown file `file`, goes: http, https and mailto out; a path to a file inside `root` in a tab. */
export function linkTo(url: string, file: string, root: string): LinkTo {
  const u = url.trim();
  if (/^(https?|mailto):/i.test(u)) return { web: u };
  if (!u || u.startsWith("#") || (/^[a-z][a-z0-9+.-]*:/i.test(u) && !/^[a-z]:[\\/]/i.test(u))) return null;
  const at = imageAt(u, file);
  if (!at || !("path" in at)) return null;
  const sep = /[\\/]/;
  const r = root.replace(/[\\/]+$/, "").split(sep);
  const p = at.path.split(sep);
  const same = (a: string, b: string) => (/^[a-z]:$/i.test(a) ? a.toLowerCase() === b.toLowerCase() : a === b);
  return p.length > r.length && r.every((x, i) => same(x, p[i])) ? { file: at.path } : null;
}

/** A piece of the preview drawn on its own, with the file's lines it came from (from 1). */
export interface Block {
  start: number;
  end: number;
  /** Its Markdown, with the file's link definitions after it so its reference links still resolve. */
  text: string;
  kind: "paragraph" | "heading" | "item" | "code" | "table" | "other";
  /** Stable while its text is (Each's key): the text and its count among equal texts. */
  key: string;
}

const FENCE = /^\s{0,3}(`{3,}|~{3,})/;
const ITEM = /^\s*([-*+]|\d{1,9}[.)])(\s|$)/;
const HEADING = /^\s{0,3}#{1,6}(\s|$)/;
const RULE = /^\s{0,3}([-*_])(\s*\1){2,}\s*$/;
const DELIM = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-*:?\s*)*\|?\s*$/;
const DEF = /^\s{0,3}\[[^\]^][^\]]*\]:\s*\S/;

/**
 * `md` (as `forPreview` gives it) cut into blocks: a fenced or indented code block, a heading, a list item (nested
 * items their own), a table, a paragraph; quotes, rules, front matter and HTML as `other`.
 * shortcut: a list item's paragraphs after a blank line are blocks of their own; fine for notes, a real parse if not.
 */
export function blocksOf(md: string): Block[] {
  const lines = md.split("\n");
  const defs = lines.filter((l) => DEF.test(l)).join("\n");
  const out: Omit<Block, "key">[] = [];
  const add = (start: number, end: number, kind: Block["kind"]) => {
    const body = lines.slice(start, end + 1).join("\n");
    out.push({ start: start + 1, end: end + 1, kind, text: defs && kind !== "code" ? `${body}\n\n${defs}` : body });
  };
  const blank = (i: number) => i >= lines.length || lines[i].trim() === "";
  let i = 0;
  if (lines[0] === "---") {
    const close = lines.indexOf("---", 1);
    if (close > 0) add(0, close, "other"), (i = close + 1);
  }
  while (i < lines.length) {
    const l = lines[i];
    if (blank(i) || DEF.test(l)) {
      i++;
      continue;
    }
    const s = i;
    const f = l.match(FENCE);
    if (f) {
      i++;
      while (i < lines.length && !(lines[i].match(FENCE)?.[1][0] === f[1][0] && lines[i].trim().length >= f[1].length)) i++;
      add(s, Math.min(i, lines.length - 1), "code");
      i++;
    } else if (HEADING.test(l)) {
      add(s, s, "heading"), i++;
    } else if (RULE.test(l)) {
      add(s, s, "other"), i++;
    } else if (/^( {4}|\t)/.test(l)) {
      while (!blank(i + 1) && /^( {4}|\t)/.test(lines[i + 1])) i++;
      add(s, i, "code"), i++;
    } else if (ITEM.test(l)) {
      while (!blank(i + 1) && !ITEM.test(lines[i + 1]) && !FENCE.test(lines[i + 1]) && !HEADING.test(lines[i + 1])) i++;
      add(s, i, "item"), i++;
    } else if (l.includes("|") && i + 1 < lines.length && DELIM.test(lines[i + 1]) && lines[i + 1].includes("-")) {
      while (!blank(i + 1)) i++;
      add(s, i, "table"), i++;
    } else {
      const quote = /^\s{0,3}(>|<)/.test(l);
      while (!blank(i + 1) && !FENCE.test(lines[i + 1]) && !HEADING.test(lines[i + 1]) && !ITEM.test(lines[i + 1]) && !DEF.test(lines[i + 1])) i++;
      add(s, i, quote ? "other" : "paragraph"), i++;
    }
  }
  const seen = new Map<string, number>();
  return out.map((b) => {
    const n = seen.get(b.text) ?? 0;
    seen.set(b.text, n + 1);
    return { ...b, key: `${n}\0${b.text}` };
  });
}

/** Where a block is, as Review names it: `line 12` or `lines 12-14`. */
export const whereOf = (b: { start: number; end: number }) => (b.start === b.end ? `line ${b.start}` : `lines ${b.start}-${b.end}`);

/** Middle-button autoscroll, as browsers: within this many points of where it was pressed nothing moves. */
export const AUTO_DEAD = 12;

/**
 * Points the preview moves per tick (16 ms) with the pointer `d` points from where the middle button was pressed
 * (signed, along one axis): none in the dead zone, then faster the farther, up to 60 (about 3700 points a second).
 */
export function autoSpeed(d: number): number {
  const past = Math.abs(d) - AUTO_DEAD;
  return past <= 0 ? 0 : Math.sign(d) * Math.min(60, past / 6);
}

/** One heading of the outline: its block's `key`, its plain title, its nesting `depth` (1..3) and its `level` (1..6). */
export interface Heading {
  key: string;
  title: string;
  depth: 1 | 2 | 3;
  level: number;
}

/** A heading line's text without its marks: `#`s, closing `#`s, links and images as their text, emphasis and code marks. */
const plain = (s: string) =>
  s
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/<[^>]+>/g, "")
    .replace(/[*_~`]/g, "")
    .trim();

/**
 * The headings among `blocks` (ATX, never inside code: `blocksOf` makes those `code`). A heading nests under the nearest
 * shallower one above it, a skipped level counts one step, depth stops at 3.
 * shortcut: setext headings (`===`, `---` underlines) are not read (`blocksOf` makes them paragraphs); add when asked.
 */
export function headingsOf(blocks: Block[]): Heading[] {
  const stack: { level: number; depth: number }[] = [];
  const out: Heading[] = [];
  for (const b of blocks) {
    if (b.kind !== "heading") continue;
    const m = b.text.split("\n")[0].match(/^\s{0,3}(#{1,6})(?:\s+(.*?))?\s*$/);
    if (!m) continue;
    const level = m[1].length;
    while (stack.length && stack[stack.length - 1].level >= level) stack.pop();
    const depth = Math.min(3, (stack.length ? stack[stack.length - 1].depth : 0) + 1);
    stack.push({ level, depth });
    out.push({ key: b.key, title: plain((m[2] ?? "").replace(/\s+#+$/, "")) || "(untitled)", depth: depth as 1 | 2 | 3, level });
  }
  return out;
}

/** The current heading: the last whose top (`tops`, points from the content's top) is at or above `y` plus a quarter of `size`; the first if none. */
export function currentHeading(tops: number[], y: number, size: number): number {
  let at = 0;
  for (let i = 0; i < tops.length; i++) if (tops[i] <= y + size / 4) at = i;
  return at;
}

/** Past this many headings only the first two depths are listed. */
export const OUTLINE_MAX = 40;
/** The outline's opening or closing, in milliseconds. */
export const OUTLINE_MS = 140;

/** Every number of the outline at progress `k` (0 resting, 1 open): `count` rows listed, preview `width` points wide. */
export function outlineFrame(k: number, count: number, width: number) {
  const lerp = (a: number, b: number) => a + (b - a) * k;
  const open = Math.max(34, Math.min(width < 360 ? 226 : 252, width - 16));
  return {
    row: lerp(count > 20 ? 5 : 8, 26),
    width: lerp(34, open),
    /** The name's opacity, and how far left of its place it is (points). */
    name: k,
    slide: 10 * (k - 1),
    /** The panel's background and border, 0..1. */
    panel: k,
  };
}

/** `k` eased in-out (the board's cubic-bezier(.45,0,.2,1), close enough as a cubic). */
export const easeOut = (t: number) => 1 - (1 - t) ** 3;

/** The headings whose name holds `query` (trimmed, any case); all of them when it is blank. */
export function filterHeadings(list: Heading[], query: string): Heading[] {
  const q = query.trim().toLowerCase();
  return q ? list.filter((h) => h.title.toLowerCase().includes(q)) : list;
}

/** The row `d` rows from `at` (-1 when none is picked: a move picks the first), kept to the list; -1 when it is empty. */
export function stepSel(at: number, count: number, d: number): number {
  if (count <= 0) return -1;
  return Math.max(0, Math.min(count - 1, at < 0 ? 0 : at + d));
}
