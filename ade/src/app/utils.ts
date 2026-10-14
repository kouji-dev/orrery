// Orrery shared helpers, status metadata. (The icon set now lives in
// icon.component.ts, backed by Lucide — see `LUCIDE` there.)
import { AGENT_TOOLS } from "./data";
import { AgentStatus } from "./models";

export interface StatusMeta {
  label: string;
  color: string;
}
export const STATUS_META: Record<AgentStatus, StatusMeta> = {
  running: { label: "running", color: "var(--st-running)" },
  blocked: { label: "blocked", color: "var(--st-blocked)" },
  waiting: { label: "waiting", color: "var(--st-waiting)" },
  done: { label: "done", color: "var(--st-done)" },
  idle: { label: "idle", color: "var(--st-idle)" },
  queued: { label: "queued", color: "var(--st-idle)" },
};

/** Thousands-grouped integer ("2,341") — footer counters, index progress. */
/** `1 project`, `2 projects`: a count with its noun, singular for one. */
export function counted(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

export function fmtN(n: number): string {
  return Math.round(n).toLocaleString("en-US");
}

/** Human-readable bytes: B / KB / MB / GB, one decimal above KB (footer
 *  gauge, LSP chips, extension rows). */
export function fmtMem(bytes: number, decimals = 1): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${Math.round(kb)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(decimals)} MB`;
  return `${(mb / 1024).toFixed(decimals)} GB`;
}

/** "23k files", "200k decls": whole numbers below 1,000, one decimal to
 *  10k ("2.3k"), whole thousands past it ("23k"), millions as "1.2M". */
export function fmtCompact(n: number): string {
  if (n < 1000) return String(Math.round(n));
  if (n < 10_000) return `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k`;
  if (n < 1_000_000) return `${Math.round(n / 1000)}k`;
  return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
}

export function fmtDur(sec: number): string {
  if (!sec) return "0s";
  if (sec < 60) return sec + "s";
  const m = Math.floor(sec / 60),
    s = sec % 60;
  if (m < 60) return m + "m" + (s ? " " + s + "s" : "");
  const h = Math.floor(m / 60);
  // Past two days the minutes are noise: "3d 4h".
  if (h >= 48) return Math.floor(h / 24) + "d " + (h % 24) + "h";
  return h + "h " + (m % 60) + "m";
}

/** Before this (2001-09-09) a start in ms is not a real start: 0, a fixture's
 *  `1`, or seconds where ms were meant. Measuring from it reads "497745h". */
const PLAUSIBLE_START_MS = 1e12;

/** Time since `startMs`, for an elapsed clock; "—" when the start is unknown
 *  or not a real time, "0s" for a start ahead of `nowMs` (clock skew). */
export function fmtSince(startMs: number | null | undefined, nowMs: number): string {
  if (!startMs || !Number.isFinite(startMs) || startMs < PLAUSIBLE_START_MS) return "—";
  return fmtDur(Math.max(0, Math.round((nowMs - startMs) / 1000)));
}

/** Name the platform's own file manager, so a menu item reads the way the OS
 *  does: Explorer on Windows, Finder on macOS, generic elsewhere. */
export function revealLabelFor(ua: string): string {
  if (/Windows|Win32|Win64/i.test(ua)) return "Reveal in Explorer";
  if (/Mac OS X|Macintosh/i.test(ua)) return "Reveal in Finder";
  return "Reveal in File Manager";
}

export function fileName(p: string): string {
  const parts = p.replace(/\/$/, "").split("/");
  return parts[parts.length - 1] + (p.endsWith("/") ? "/" : "");
}
export function fileDir(p: string): string {
  const parts = p.split("/");
  parts.pop();
  return parts.length ? parts.join("/") + "/" : "";
}

/** Files the workspace can render as a rich preview (file-view's md pipeline). */
export function isMarkdownPath(p: string): boolean {
  return /\.(md|markdown)$/i.test(p);
}

/** Shell/CLI-safe rendering of a filesystem path: double-quote it when it
 *  contains whitespace (or is empty), escaping any embedded quotes. Used when a
 *  dropped file's absolute path is inserted into a terminal or prompt. */
export function quotePath(p: string): string {
  return p === "" || /\s/.test(p) ? `"${p.replace(/"/g, '\\"')}"` : p;
}

// A single ANSI/escape token (CSI / OSC / 2-char), a RUN of plain printable
// characters, or one stray control character. We walk the chunk token-by-token
// so the cursor/erase CSI sequences can be acted on (not just deleted) — a
// deleted clear-screen would otherwise leave a TUI's previous frame stacked on
// top of the new one, which is the garbage we're trying to avoid in the
// preview. Printable text (anything >= \x20, which can never start an escape)
// is consumed as one greedy run so a flush costs O(tokens), not O(chars ×
// line length); controls (\n \r \t …) fall through to the single-char arm.
const TOKEN_RE =
  /\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]|[^\x00-\x1f]+|[\s\S]/g;
// A CSI sequence captured into [, params, final] so we can interpret it.
const CSI_RE = /^\x1b\[([0-9;?]*)([@-~])$/;

// Drop OSC titles and 2-char escapes up front; CSI sequences are kept so the
// folder below can interpret cursor/erase moves token-by-token.
function stripUnactionable(s: string): string {
  return s.replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]/g, "");
}

/**
 * Fold a raw PTY chunk into a rolling plain-text screen of at most `max` lines,
 * interpreting the cursor/erase control sequences a TUI uses to redraw in place
 * rather than just stripping them. This keeps a redraw (claude/codex/gemini
 * full-frame repaint) from leaving stale rows stacked behind the new frame.
 *
 * Lightweight, NOT a full terminal grid — it tracks a current row/column and
 * handles: \n, \r, \t, cursor up/down/home/position (A/B/H/f), horizontal
 * absolute (G), erase-in-line (K) and erase-in-display (J / 1J / 2J / 3J).
 * Anything else (colors, SGR, OSC titles, etc.) is dropped. Used only for the
 * compact overview mini-term — the full xterm view renders the raw stream.
 */
export function appendPtyTail(prev: string[], chunk: string, max = 60): string[] {
  const lines = prev.length ? prev.slice() : [""];
  let row = lines.length - 1; // cursor row (index into `lines`)
  let col = lines[row].length; // cursor column within that row

  const ensureRow = () => {
    if (row < 0) row = 0;
    while (lines.length <= row) lines.push("");
  };
  // Splice a whole run of text into the current line at the cursor in one
  // operation (overwrite-in-place, padding with spaces if the cursor is past
  // the line end). Equivalent to writing the run char-by-char, but O(line).
  const writeAt = (text: string) => {
    ensureRow();
    const line = lines[row];
    const head = col <= line.length ? line.slice(0, col) : line.padEnd(col);
    lines[row] = head + text + line.slice(col + text.length);
    col += text.length;
  };

  const tokens = stripUnactionable(chunk).match(TOKEN_RE) ?? [];
  for (const tok of tokens) {
    if (tok.charCodeAt(0) !== 0x1b) {
      // plain text run or a single stray control char (runs never contain
      // controls — the run arm of TOKEN_RE excludes \x00-\x1f)
      if (tok === "\n") {
        row += 1;
        col = 0;
        ensureRow();
      } else if (tok === "\r") {
        col = 0;
      } else if (tok === "\t") {
        writeAt("  ");
      } else if (tok >= " ") {
        writeAt(tok); // whole printable run, one splice
      }
      continue; // drop remaining stray control chars (\x07, \x08, …)
    }
    // ESC-led: a CSI we may need to act on (others stripped upstream; a lone
    // dangling ESC falls through the exec below and is dropped, as before)
    const m = CSI_RE.exec(tok);
    if (!m) continue;
    const params = m[1];
    const final = m[2];
    const n = parseInt(params, 10);
    switch (final) {
      case "A": // cursor up
        row = Math.max(0, row - (isNaN(n) ? 1 : n));
        break;
      case "B": // cursor down
        row += isNaN(n) ? 1 : n;
        ensureRow();
        break;
      case "G": // cursor horizontal absolute (1-based)
        col = isNaN(n) ? 0 : Math.max(0, n - 1);
        break;
      case "H":
      case "f": {
        // cursor position "row;col" (1-based); bare = home (top-left)
        const [r, c] = params.split(";");
        row = r ? Math.max(0, parseInt(r, 10) - 1) : 0;
        col = c ? Math.max(0, parseInt(c, 10) - 1) : 0;
        ensureRow();
        break;
      }
      case "K": // erase in line: 0=to end (default), 1=to start, 2=whole
        ensureRow();
        if (params === "1") lines[row] = " ".repeat(col) + lines[row].slice(col);
        else if (params === "2") lines[row] = "";
        else lines[row] = lines[row].slice(0, col);
        break;
      case "J": // erase in display
        if (params === "2" || params === "3") {
          // clear whole screen → reset the buffer (kills a stale TUI frame)
          lines.length = 0;
          lines.push("");
          row = 0;
          col = 0;
        } else if (params === "1") {
          for (let i = 0; i < row; i++) lines[i] = "";
          ensureRow();
          lines[row] = lines[row].slice(col);
        } else {
          // 0 (default): erase from cursor to end of screen
          ensureRow();
          lines[row] = lines[row].slice(0, col);
          lines.length = row + 1;
        }
        break;
      default:
        break; // SGR (m) and friends: nothing to do
    }
  }
  return lines.length > max ? lines.slice(lines.length - max) : lines;
}

// ---- prompt classification (notification typing) ----
// Heuristic: does the scraped terminal prompt read like a yes/no permission
// request (→ Accept/Reject actions) vs an open question (→ open the terminal)?
const PERMISSION_RE =
  /\b(y\/n|\[y\/n]|\(y\/n\)|yes\/no|proceed\??|do you want|allow\b|permission|approve|grant\b|confirm\b|continue\?|press y|1\.?\s*yes)\b|❯\s*1\.?\s*yes/i;

export function isPermissionPrompt(text: string): boolean {
  return PERMISSION_RE.test(text);
}

export function toolMeta(id: string) {
  return (
    AGENT_TOOLS.find((t) => t.id === id) || {
      id,
      name: id,
      short: id,
      accent: "var(--ink-3)",
      models: [],
      effort: false as const,
    }
  );
}

// color-mix helper to keep templates terse
export function mix(color: string, transparentPct: number): string {
  return `color-mix(in oklch, ${color}, transparent ${transparentPct}%)`;
}

// ---- file language tag (diff header) ----
// Human-readable language label from a file's extension, for the diff view's
// language tag. Common extensions map to friendly names; anything unknown falls
// back to the raw extension uppercased (e.g. "toml" -> "TOML").
const LANG_LABELS: Record<string, string> = {
  ts: "typescript",
  mts: "typescript",
  cts: "typescript",
  tsx: "typescript react",
  js: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  jsx: "javascript react",
  rs: "rust",
  py: "python",
  rb: "ruby",
  go: "go",
  java: "java",
  kt: "kotlin",
  swift: "swift",
  c: "c",
  h: "c",
  cpp: "c++",
  cc: "c++",
  cxx: "c++",
  hpp: "c++",
  cs: "c#",
  php: "php",
  sh: "shell",
  bash: "shell",
  zsh: "shell",
  ps1: "powershell",
  html: "html",
  htm: "html",
  css: "css",
  scss: "scss",
  sass: "sass",
  less: "less",
  json: "json",
  jsonc: "json",
  yaml: "yaml",
  yml: "yaml",
  toml: "toml",
  xml: "xml",
  md: "markdown",
  markdown: "markdown",
  mdx: "markdown",
  sql: "sql",
  tf: "terraform",
  hcl: "hcl",
  dockerfile: "dockerfile",
  vue: "vue",
  svelte: "svelte",
};

export function langTag(path: string): string {
  const name = path.replace(/\/$/, "").split("/").pop() ?? "";
  if (/^dockerfile$/i.test(name)) return "dockerfile";
  if (/\.component\.html$/i.test(name)) return "angular";
  const dot = name.lastIndexOf(".");
  if (dot < 0) return ""; // no extension
  const ext = name.slice(dot + 1).toLowerCase();
  return LANG_LABELS[ext] ?? ext.toUpperCase();
}

// extension → the canonical grammar tag understood by code-lang's `loadLangExt`
// (a key in its LANGS map). Distinct from LANG_LABELS, which is display-only.
const LANG_ID: Record<string, string> = {
  ts: "javascript", mts: "javascript", cts: "javascript", tsx: "javascript",
  js: "javascript", mjs: "javascript", cjs: "javascript", jsx: "javascript",
  json: "json", jsonc: "json", json5: "json",
  css: "css", scss: "sass", sass: "sass", less: "less",
  html: "html", htm: "html", xhtml: "html",
  xml: "xml", svg: "xml", xsd: "xml", xsl: "xml", plist: "xml", wsdl: "xml",
  md: "markdown", markdown: "markdown", mdx: "markdown",
  rs: "rust", py: "python", pyw: "python", pyi: "python",
  java: "java", yaml: "yaml", yml: "yaml", toml: "toml", sql: "sql",
  c: "cpp", h: "cpp", cpp: "cpp", cc: "cpp", cxx: "cpp", hpp: "cpp", hh: "cpp", hxx: "cpp",
  php: "php", go: "go", vue: "vue", wat: "wast", wast: "wast",
  rb: "ruby", gemspec: "ruby", rake: "ruby",
  cs: "csharp", kt: "kotlin", kts: "kotlin", scala: "scala", sc: "scala",
  dart: "dart", swift: "swift", lua: "lua", pl: "perl", pm: "perl",
  r: "r", clj: "clojure", cljs: "clojure", cljc: "clojure", edn: "clojure",
  hs: "haskell", jl: "julia", erl: "erlang", hrl: "erlang",
  ps1: "powershell", psm1: "powershell", groovy: "groovy", gradle: "groovy",
  diff: "diff", patch: "diff",
  properties: "properties", ini: "properties", env: "properties", cfg: "properties", conf: "properties",
  sh: "shell", bash: "shell", zsh: "shell",
};

/** Canonical CodeMirror grammar tag for a path (""=no grammar / plain text). */
export function langId(path: string): string {
  const name = path.replace(/\/$/, "").split("/").pop() ?? "";
  if (/^dockerfile$/i.test(name) || /\.dockerfile$/i.test(name)) return "dockerfile";
  // Angular CLI template convention → the Angular grammar (html + bindings)
  if (/\.component\.html$/i.test(name)) return "angular";
  const dot = name.lastIndexOf(".");
  if (dot < 0) return "";
  return LANG_ID[name.slice(dot + 1).toLowerCase()] ?? "";
}

// ---- file-status label (diff header) ----
// Maps the git status char from an AgentFile to a human-readable label.
export function fileStateLabel(state: string): string {
  return (
    ({ A: "new file", D: "deleted", M: "modified", R: "renamed" } as Record<string, string>)[
      state
    ] ?? "modified"
  );
}

/**
 * Structural equality of plain JSON data (backend rows: stable key order), for a signal's `equal`:
 * a poll that answers what it answered last time then wakes nothing downstream.
 */
export function sameJson(a: unknown, b: unknown): boolean {
  return a === b || JSON.stringify(a) === JSON.stringify(b);
}
