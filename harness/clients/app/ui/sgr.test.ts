// A program's colours as the terminal and the window rewrite them, under node, no dependency:
// `node --test harness/clients/app/ui/sgr.test.ts` (node 22.18+ strips the types). The shell's build skips `.test.`
// files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { ANSI_DARK, caretShape, caretStyle, cellAt, clipboardWrites, colourReplies, colourState, oscRgb, fromBase64, faint, findMatches, pathOfUri, quotePath, trackModes, urlAt, windowColours, type Modes } from "./sgr.ts";

const DARK = { ansi: ANSI_DARK, fg: "#dee0e2", bg: "#121315" };
const run = (...chunks: string[]) => {
  const st = colourState();
  return chunks.map((c) => windowColours(st, c, DARK)).join("");
};
// --ink (#dee0e2) halfway to #121315.
const DIM_INK = "38;2;120;122;124";

test("window: PSReadLine's inline prediction (97;2;3) is bright white dimmed, italic kept, then restored", () => {
  assert.equal(run("ab\x1b[97;2;3mcd\x1b[0m"), `ab\x1b[38;2;222;224;226;2;3;${DIM_INK}mcd\x1b[0;39m`);
});

test("window: PSReadLine's older prediction (38;5;238) dims the grey", () => {
  // 238 = #444444, halfway to #121315 with faint; without faint as given.
  assert.equal(run("\x1b[38;5;238mx"), "\x1b[38;2;68;68;68mx");
  assert.equal(run("\x1b[2;38;5;238mx"), "\x1b[2;38;2;68;68;68;38;2;43;44;45mx");
});

test("window: PSReadLine's token colours come from the palette", () => {
  assert.equal(run("\x1b[93mGet\x1b[90m-x\x1b[36m'a'\x1b[91m!"), "\x1b[38;2;230;188;107mGet\x1b[38;2;104;105;107m-x\x1b[38;2;63;182;196m'a'\x1b[38;2;239;138;149m!");
  // Selection: black on white.
  assert.equal(run("\x1b[30;47ms\x1b[49m"), "\x1b[38;2;23;24;26;48;2;176;177;179ms\x1b[49m");
});

test("window: faint of a named colour, a background, then 22 brings the colour back", () => {
  // Red #e06c7a on white #b0b1b3: halfway is #c88f97.
  assert.equal(run("\x1b[31;47;2mx\x1b[22my"), "\x1b[38;2;224;108;122;48;2;176;177;179;2;38;2;200;143;151mx\x1b[22;38;2;224;108;122my");
});

test("window: truecolour, colon forms, 256 cube, underline colour dropped", () => {
  assert.equal(run("\x1b[38;2;10;20;30m"), "\x1b[38;2;10;20;30m");
  assert.equal(run("\x1b[38:2::10:20:30m"), "\x1b[38;2;10;20;30m");
  assert.equal(run("\x1b[38:2:10:20:30m"), "\x1b[38;2;10;20;30m");
  assert.equal(run("\x1b[48:5:196m"), "\x1b[48;2;255;0;0m");
  assert.equal(run("\x1b[38;5;1m"), "\x1b[38;2;224;108;122m");
  assert.equal(run("\x1b[58;2;1;2;3m"), "");
  assert.equal(run("\x1b[4;58:5:1m"), "\x1b[4m");
});

test("window: ESC[m resets faint; a reset with nothing dimmed adds nothing", () => {
  assert.equal(run("\x1b[2mx\x1b[my"), `\x1b[2;${DIM_INK}mx\x1b[0;39my`);
  assert.equal(run("\x1b[m"), "\x1b[0m");
  assert.equal(run("\x1b[1;4m"), "\x1b[1;4m");
});

test("window: a sequence cut across chunks waits for its rest; faint lasts across chunks", () => {
  assert.equal(run("a\x1b[9", "7;2mb", "c\x1b", "[22md"), `a\x1b[38;2;222;224;226;2;${DIM_INK}mbc\x1b[22;38;2;222;224;226md`);
  assert.equal(run("\x1b[2mx", "y", "\x1b[32mz"), `\x1b[2;${DIM_INK}mxy\x1b[38;2;87;201;138;38;2;53;110;80mz`);
  // ESC c starts over.
  assert.equal(run("\x1b[2mx", "\x1bc\x1b[1m"), `\x1b[2;${DIM_INK}mx\x1bc\x1b[1m`);
});

test("window: other escapes pass untouched", () => {
  assert.equal(run("\x1b[?25l\x1b[2J\x1b[>4;2m\x1b[1;1H"), "\x1b[?25l\x1b[2J\x1b[>4;2m\x1b[1;1H");
});

// What ConPTY sends for PowerShell (a prompt, PSReadLine's colours and prediction, a reverse word, cls) and the
// other escapes a program prints: CSI moves and erases, private modes, cursor save/restore, OSC with `;` and `m`, DCS.
const STREAM =
  "\x1b[?9001h\x1b[?1004h\x1b[?25l\x1b[2J\x1b[m\x1b[H\x1b]0;C:\\WINDOWS\\powershell.exe;m\x07\x1b[?25hPS C:\\> " +
  "\x1b[93mWrite-Host\x1b[m \x1b[36m\"x\"\x1b[m\x1b[97;2;3m Get-ChildItem\x1b[m\x1b[19G\x1b[K\r\n" +
  "\x1b[0mtyped \x1b[97;2;3mpredicted\x1b[0m \x1b[7mreverse\x1b[27m é€ \x1b[2;31mred\x1b[0m\x1b[49m\r\n" +
  "\x1b7\x1b[5;10H\x1b[1A\x1b[2B\x1b[3C\x1b[4D\x1b8\x1b[s\x1b[u\x1b[?2004h\x1b[8;43;133t\x1b[c" +
  "\x1bP1$r0;1m\x1b\\\x1b]8;;https://x.y/?a=1;m\x1b\\link\x1b]8;;\x1b\\\x1b[38;2;1;2;3;48;5;238mz\x1b[m\x1b[3J\x1b[H";
const strip = (s: string) => s.replace(/\x1b\[[0-9;:]*m/g, "");
const through = (parts: string[]) => {
  const st = colourState();
  return { out: parts.map((p) => windowColours(st, p, DARK)).join("") + st.carry, st };
};

test("window: only SGR changes, wherever the output is cut (every cut of a short stream)", () => {
  for (let i = 0; i <= STREAM.length; i++) {
    for (const j of [i, i + 1, i + 7]) {
      const parts = [STREAM.slice(0, i), STREAM.slice(i, j), STREAM.slice(j)];
      assert.equal(strip(through(parts).out), strip(STREAM), `cut at ${i}/${j}`);
    }
  }
});

test("window: only SGR changes, in 1000 random cuttings of a long stream; ESC[0m leaves nothing set", () => {
  const long = STREAM.repeat(40);
  let seed = 7;
  const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
  for (let k = 0; k < 1000; k++) {
    const parts: string[] = [];
    for (let i = 0; i < long.length; ) {
      const n = 1 + Math.floor(rnd() * 200);
      parts.push(long.slice(i, i + n));
      i += n;
    }
    assert.equal(strip(through(parts).out), strip(long), `cutting ${k}`);
  }
  const { st } = through(["\x1b[2;7;38;5;9;48;2;1;2;3mx", "\x1b[0", "m"]);
  assert.deepEqual([st.dim, st.fg, st.bg], [false, null, null]);
});

test("window caret: a block that shows its letter while focused, hollow when not, the shape the program asks", () => {
  // The caret was never drawn: nsh's cursor box has no colour of its own.
  assert.deepEqual(caretStyle("block", true, "#3b3b3b"), { backgroundColor: "#3b3b3b99", opacity: 1 });
  assert.deepEqual(caretStyle("block", false, "#dee0e2"), { borderWidth: 1, borderColor: "#dee0e2", opacity: 1 });
  assert.equal(caretShape("PS> ", "block"), "block");
  assert.equal(caretShape("\x1b[6 qvim\x1b[2 q", "bar"), "block steady");
  assert.equal(caretShape("\x1b[5 q", "block"), "bar");
  assert.equal(caretShape("\x1b[6 q", "block"), "bar steady");
  assert.equal(caretShape("\x1b[4 q", "block"), "under steady");
  assert.equal(caretShape("\x1b[3 q", "block"), "under");
  assert.equal(caretShape("\x1b[1 q", "bar steady"), "block");
  assert.equal(caretShape("\x1b[ q", "bar"), "block");
  assert.deepEqual(caretStyle("bar", false, "#fff"), { backgroundColor: "#fff", width: 2, opacity: 1 });
});

test("window caret blink: off hides it with the keys only; steady, unfocused and hollow never blink nor read the timer", () => {
  let reads = 0;
  const off = () => (reads++, false);
  assert.equal(caretStyle("block", true, "#fff", off).opacity, 0);
  assert.equal(caretStyle("bar", true, "#fff", off).opacity, 0);
  assert.equal(caretStyle("under", true, "#fff", () => true).opacity, 1);
  assert.equal(reads, 2);
  // The window or the pane without the keys: hollow and steady, the blink's signal unread (its timer can stop).
  assert.deepEqual(caretStyle("block", false, "#fff", off), { borderWidth: 1, borderColor: "#fff", opacity: 1 });
  // A program asking for a steady caret keeps it on.
  assert.equal(caretStyle("bar steady", true, "#fff", off).opacity, 1);
  assert.deepEqual(caretStyle("under steady", true, "#fff", off), { borderBottomWidth: 2, borderColor: "#fff", opacity: 1 });
  assert.equal(reads, 2);
});

test("terminal: faint neutral text goes grey and comes back, across chunks", () => {
  const st = { on: false, fg: "39", grey: false, carry: "" };
  assert.equal(faint(st, "a\x1b[2"), "a");
  assert.equal(faint(st, "mb\x1b[22mc"), "\x1b[2m\x1b[38;2;138;139;140mb\x1b[22m\x1b[39mc");
});

test("mouse: the modes a program sets, the last one said winning; a change says so once", () => {
  const m: Modes = {};
  assert.equal(trackModes(m, "plain output"), false);
  assert.equal(m.mouse, false);
  assert.equal(trackModes(m, "\x1b[?1000h\x1b[?1006h"), true);
  assert.deepEqual([m.mouse, m.sgr, m.motion], [true, true, 0]);
  assert.equal(trackModes(m, "more"), false);
  // Drag (`?1002`), then every move (`?1003`), then off again.
  trackModes(m, "\x1b[?1002h");
  assert.equal(m.motion, 1);
  trackModes(m, "\x1b[?1003h");
  assert.equal(m.motion, 2);
  assert.equal(trackModes(m, "\x1b[?1003l\x1b[?1002l\x1b[?1000l"), true);
  assert.deepEqual([m.mouse, m.motion, m.sgr], [false, 0, true]);
  // On then off in one chunk: off.
  trackModes(m, "\x1b[?1000h x \x1b[?1000l");
  assert.equal(m.mouse, false);
  trackModes(m, "\x1b[?2004h\x1b[?1h");
  assert.deepEqual([m.paste, m.appCursor], [true, true]);
});

test("mouse: a point in a window terminal is the cell under it, rows at the bottom of the box", () => {
  // 80 by 24 cells of 7.5 by 17 points in a 604 by 420 box: 12 points spare at the top.
  const at = (x: number, y: number) => cellAt(x, y, 604, 420, 80, 24, 17);
  assert.deepEqual(at(0, 12), [0, 0]);
  assert.deepEqual(at(7.4, 12 + 16.9), [0, 0]);
  assert.deepEqual(at(7.6, 12 + 17), [1, 1]);
  assert.deepEqual(at(600, 419), [79, 23]);
  // Outside the cells (the spare top, past the edge): the nearest.
  assert.deepEqual(at(-3, 0), [0, 0]);
  assert.deepEqual(at(900, 900), [79, 23]);
});

test("links: the web or mail link under a column, its sentence's end left out, never file: or another scheme", () => {
  const line = "see https://example.com/a?b=1, then (docs: https://en.wikipedia.org/wiki/Rust_(language)).";
  assert.deepEqual(urlAt(line, 4), { url: "https://example.com/a?b=1", start: 4, end: 29 });
  assert.equal(urlAt(line, 28)?.url, "https://example.com/a?b=1");
  assert.equal(urlAt(line, 29), null, "the comma after it");
  assert.equal(urlAt(line, 3), null);
  assert.equal(urlAt(line, 50)?.url, "https://en.wikipedia.org/wiki/Rust_(language)");
  assert.equal(urlAt("mail mailto:ada@example.com.", 6)?.url, "mailto:ada@example.com");
  assert.equal(urlAt("open http://localhost:5173/", 6)?.url, "http://localhost:5173/");
  for (const no of ["file:///C:/Windows/system32/calc.exe", "javascript:alert(1)", "ftp://x.org/a", "file:///https://x.org", "https://", "C:/p/https"])
    assert.equal(urlAt(no, 2), null, no);
});

test("find: every match in reading order, case ignored unless asked, none for an empty query", () => {
  const lines = ["Error: one", "ok", "error error", ""];
  assert.deepEqual(findMatches(lines, "error", false), [
    { line: 0, start: 0, end: 5 },
    { line: 2, start: 0, end: 5 },
    { line: 2, start: 6, end: 11 },
  ]);
  assert.deepEqual(findMatches(lines, "Error", true), [{ line: 0, start: 0, end: 5 }]);
  assert.deepEqual(findMatches(lines, "", false), []);
  assert.deepEqual(findMatches(["aaaa"], "aa", false).length, 2, "matches do not overlap");
  assert.equal(findMatches(Array(20000).fill("x"), "x", false).length, 10000, "capped");
});

test("drop: a file URL is the local path, a drive with Windows' separators", () => {
  const raw = String.raw;
  assert.equal(pathOfUri("file:///C:/Users/me/a%20b.png"), raw`C:\Users\me\a b.png`);
  assert.equal(pathOfUri("file:///home/me/a.txt"), "/home/me/a.txt");
  assert.equal(pathOfUri("file://server/share/a.txt"), raw`\\server\share\a.txt`);
  assert.equal(pathOfUri("file://localhost/C:/a.txt"), raw`C:\a.txt`);
});

test("paste and drop: a path as the session's program reads it", () => {
  const raw = String.raw;
  const spaced = raw`C:\Users\me\My Shots\it's.png`;
  assert.equal(quotePath("pwsh", spaced), raw`'C:\Users\me\My Shots\it''s.png'`);
  assert.equal(quotePath(raw`C:\Program Files\PowerShell\7\pwsh.exe`, raw`C:\a$b.png`), raw`'C:\a$b.png'`);
  assert.equal(quotePath("cmd.exe", spaced), `"${spaced}"`);
  assert.equal(quotePath("bash", "/tmp/it's here.png"), raw`'/tmp/it'\''s here.png'`);
  assert.equal(quotePath("pwsh", raw`C:\a\b.png`), raw`C:\a\b.png`, "nothing to quote");
  // An agent CLI: the old ADE's quoting, double quotes only around a space.
  assert.equal(quotePath("claude", spaced), `"${spaced}"`);
  assert.equal(quotePath("claude", raw`C:\a\b.png`), raw`C:\a\b.png`);
});

test("OSC 52: a program's copy is read from its output, BEL or ST ended, UTF-8; a query or a clear is not", () => {
  assert.deepEqual(clipboardWrites(`a\x1b]52;c;aGVsbG8=\x07b`), ["hello"]);
  assert.deepEqual(clipboardWrites(`\x1b]52;;aMOpbGxvIOKckwpsaW5lIDI=\x1b\\`), ["héllo ✓\nline 2"]);
  assert.deepEqual(clipboardWrites("\x1b]52;c;?\x07\x1b]52;c;\x07"), []);
  assert.deepEqual(clipboardWrites("no copy here"), []);
  assert.equal(fromBase64("not base64!"), null);
});

test("OSC 10 / 11: a colour query is answered with the window's colour as rgb:rrrr/gggg/bbbb, with its own terminator", () => {
  assert.equal(oscRgb("#121315"), "rgb:1212/1313/1515");
  assert.equal(oscRgb("#ABC"), "rgb:aaaa/bbbb/cccc");
  assert.equal(oscRgb("rgba(0,0,0,1)"), null);
  const c = { fg: "#dee0e2", bg: "#121315" };
  assert.deepEqual(colourReplies("a\x1b]11;?\x07b\x1b]10;?\x1b\\", c), ["\x1b]11;rgb:1212/1313/1515\x07", "\x1b]10;rgb:dede/e0e0/e2e2\x1b\\"]);
  // A set (not a query), another OSC, or a cut query: no answer.
  assert.deepEqual(colourReplies("\x1b]11;#000000\x07\x1b]12;?\x07\x1b]11;?", c), []);
});

test("?1004: focus reports are tracked on and off, the last one said winning, and do not count as a mouse change", () => {
  const m: Modes = {};
  assert.equal(trackModes(m, "\x1b[?1004h"), false);
  assert.equal(m.focus, true);
  trackModes(m, "other");
  assert.equal(m.focus, true);
  trackModes(m, "\x1b[?1004h\x1b[?1004l");
  assert.equal(m.focus, false);
});
