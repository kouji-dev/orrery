// A program's colours as the terminal and the window rewrite them, under node, no dependency:
// `node --test harness/clients/app/ui/sgr.test.ts` (node 22.18+ strips the types). The shell's build skips `.test.`
// files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { ANSI_DARK, asText, copyAtRelease, isKey, caretShape, caretStyle, cellAt, gridFontSize,clipboardWrites, colourReplies, colourState, oscRgb, fromBase64, findMatches, pathOfUri, quotePath, textBetween, titles, trackModes, urlAt, dragStep, fittedFontSize, type Caret, type DragState, windowColours, type Modes } from "./sgr.ts";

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

test("font size: ten advances measure just under a whole point, so nsh's rounded cell stays on the text", () => {
  // nsh's cell: ten zeros measured, rounded up to a point by the text engine, over ten.
  const cell = (s: number, k: number) => Math.ceil(10 * k * s) / 10;
  for (const [want, k] of [[13, 0.5859375], [13, 0.6], [14, 0.55], [12.5, 0.6021], [9, 0.5]] as const) {
    const s = gridFontSize(want, k);
    assert.ok(Math.abs(s - want) / want < 0.01, `${want} became ${s}`);
    // 200 columns stay within a fifth of a point of the text.
    assert.ok(200 * (cell(s, k) - k * s) < 0.2, `${want}/${k}: drift ${200 * (cell(s, k) - k * s)}`);
  }
  // Cascadia Mono at 13 points, as given: 0.08 a column, 16 points over 200.
  assert.ok(200 * (cell(13, 0.5859375) - 0.5859375 * 13) > 16);
  // Not measured: the size as given.
  assert.equal(gridFontSize(13, 0), 13);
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

test("text for a program: no control character but tabs and line breaks", () => {
  assert.equal(asText("a\x1b[201~\rrm -rf\r"), "a[201~\rrm -rf\r", "the end mark is only text");
  assert.equal(asText("\x1b\x1b[201~[201~"), "[201~[201~", "nothing forms again once a mark is gone");
  assert.equal(asText("a\x9b201~b"), "a201~b", "the one-character form (CSI) too");
  assert.equal(asText("\x00\x03\x04\x08\x16\x7f\x85x"), "x");
  assert.equal(asText("a\r\nb\nc\rd\te"), "a\rb\rc\rd\te");
  for (const kept of ["é ü 漢字", "👩‍👩‍👧", "שלום \u200f", "a\u00a0b"]) assert.equal(asText(kept), kept);
  const big = "line of text\n".repeat(80_000);
  const at = Date.now();
  asText(big);
  const took = Date.now() - at;
  assert.ok(took < 1000, `1 MB took ${took} ms`);
});

test("what the terminal hands over: one key passes, more is text", () => {
  for (const k of ["a", "é", "👍", "\r", "\x7f", "\x1b", "\x1b[A", "\x1b[1;5D", "\x1b[3~", "\x1bOP", "\x1bb", "\x1b\x7f"]) assert.ok(isKey(k), JSON.stringify(k));
  for (const t of ["ab", "a\r", "\x1b[A\r", "ls\x03", "\x1b[201~\r", `\x1b[${"1;".repeat(40)}m`]) assert.ok(!isKey(t), JSON.stringify(t));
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

test("textBetween: a drag's text, both cells included, the screen being the last rows of the text", () => {
  const lines = ["scrolled away", "first row  ", "second row", "third row"];
  assert.equal(textBetween(lines, 3, [6, 0], [8, 0]), "row");
  assert.equal(textBetween(lines, 3, [6, 0], [5, 2]), "row\nsecond row\nthird", "trailing blanks cut");
  assert.equal(textBetween(lines, 3, [0, 1], [99, 1]), "second row", "past the row's end is its end");
  assert.equal(textBetween(["one"], 3, [0, 2], [2, 2]), "", "a row the screen does not have");
});

// A text engine as Windows' and Linux's are: every measured width rounded up to a whole point.
const engine = (perPoint: number) => (font: string, text: string) => Math.ceil(parseFloat(font) * perPoint * text.length);
/** How far the caret sits from the text at `cols`, with the cell nsh takes: ten zeros measured, over ten. */
const drift = (size: number, perPoint: number, cols: number) => (engine(perPoint)(`${size}px x`, "0000000000") / 10 - size * perPoint) * cols;

test("fittedFontSize: the caret and backgrounds stay on the text, whatever the font and the size", () => {
  // Cascadia Mono, Consolas, Menlo, a narrow and a wide one; the sizes people set.
  for (const k of [0.58594, 0.5498, 0.60205, 0.5, 0.6667])
    for (const size of [10, 12, 13, 14, 16, 20]) {
      const fit = fittedFontSize(size, "Any Mono", engine(k));
      assert.ok(Math.abs(fit - size) / size < 0.02, `${size} at ${k}: the size moves by under 2% (${fit})`);
      assert.ok(Math.abs(drift(fit, k, 200)) < 0.5, `${size} at ${k}: under half a point over 200 columns (${drift(fit, k, 200)})`);
    }
  assert.ok(drift(13, 0.58594, 120) > 9, "as it was: Cascadia Mono at 13 put the caret 10 points off at column 120");
});

test("fittedFontSize: the font is named as nsh's Terminal names it, and a failed measure keeps the size", () => {
  const fonts: string[] = [];
  fittedFontSize(13, "Cascadia Mono", (font, text) => (fonts.push(font), engine(0.586)(font, text)));
  fittedFontSize(13, "monospace", (font, text) => (fonts.push(font), engine(0.586)(font, text)));
  assert.deepEqual(fonts, ['13px "Cascadia Mono"', "13px monospace"]);
  assert.equal(fittedFontSize(13, "x", () => { throw new TypeError("not a function"); }), 13, "no canvas to measure with");
  assert.equal(fittedFontSize(13, "x", () => 0), 13, "a measure that answers nothing");
});

/** Runs steps from an empty state; returns what the program heard at each, and the state after. */
function mouse(steps: Parameters<typeof dragStep>[1][], from: DragState = { press: null, sel: null }) {
  let s = from;
  const takes: boolean[] = [];
  const heard = steps.map((e) => {
    const r = dragStep(s, e);
    s = r.state;
    takes.push(!!r.take);
    return r.send.join("+");
  });
  return { heard, s, takes };
}

test("dragStep: a plain drag selects text and the program hears nothing", () => {
  const r = mouse([{ kind: "down", cell: [2, 4] }, { kind: "move", cell: [5, 4], held: true }, { kind: "move", cell: [9, 5], held: true }, { kind: "up", cell: [9, 5] }]);
  assert.deepEqual(r.heard, ["", "", "", ""]);
  assert.deepEqual(r.s, { press: null, sel: { a: [2, 4], b: [9, 5] } });
  // Back onto the first cell: still a selection, of that one cell.
  const back = mouse([{ kind: "down", cell: [2, 4] }, { kind: "move", cell: [3, 4], held: true }, { kind: "move", cell: [2, 4], held: true }, { kind: "up", cell: [2, 4] }]);
  assert.deepEqual([back.heard, back.s.sel], [["", "", "", ""], { a: [2, 4], b: [2, 4] }]);
});

test("dragStep: a press let go in its cell is the program's click, sent at the release", () => {
  const r = mouse([{ kind: "down", cell: [2, 4] }, { kind: "move", cell: [2, 4], held: true }, { kind: "up", cell: [2, 4] }]);
  assert.deepEqual(r.heard, ["", "", "click"]);
  assert.equal(r.s.sel, null);
});

test("dragStep: alt at the press gives the drag to the program", () => {
  const r = mouse([{ kind: "down", cell: [2, 4], alt: true }, { kind: "move", cell: [8, 4], held: true }, { kind: "up", cell: [8, 4] }]);
  assert.deepEqual(r.heard, ["down", "drag", "up"]);
  assert.equal(r.s.sel, null);
});

test("dragStep: a press on a selection only takes it away; the next click is the program's again", () => {
  const sel: DragState = { press: null, sel: { a: [0, 0], b: [4, 0] } };
  const r = mouse([{ kind: "down", cell: [7, 7], alt: true }, { kind: "up", cell: [7, 7] }, { kind: "down", cell: [7, 7] }, { kind: "up", cell: [7, 7] }], sel);
  assert.deepEqual(r.heard, ["", "", "", "click"]);
  assert.equal(r.s.sel, null);
});

test("dragStep: nsh's release at 10 points ends no drag; the real one does, once", () => {
  const steps = [{ kind: "down", cell: [2, 4] }, { kind: "move", cell: [4, 4], held: true }, { kind: "up", cell: [4, 4], far: true }, { kind: "move", cell: [9, 6], held: true }, { kind: "up", cell: [9, 6] }, { kind: "up", cell: [9, 6] }] as Parameters<typeof dragStep>[1][];
  const r = mouse(steps);
  assert.deepEqual([r.heard.join(""), r.s], ["", { press: null, sel: { a: [2, 4], b: [9, 6] } }]);
  assert.deepEqual(r.takes, [false, false, false, false, true, false]);
  // The program's own drag (Alt) goes on past it too.
  assert.deepEqual(mouse([{ ...steps[0], alt: true }, ...steps.slice(1, 5)]).heard, ["down", "drag", "", "drag", "up"]);
  // Moved away before any cell was entered: no click.
  assert.deepEqual(mouse([steps[0], { kind: "up", cell: [4, 4], far: true }]).heard, ["", ""]);
});

test("dragStep: let go where nobody hears it, the drag ends at the next move without a button", () => {
  const [down, over, back] = [{ kind: "down", cell: [2, 4] }, { kind: "move", cell: [5, 4], held: true }, { kind: "move", cell: [0, 0] }] as Parameters<typeof dragStep>[1][];
  const r = mouse([down, over, back, back]);
  // Not taken again: its text was taken as the pointer left, and something else may have been copied since.
  assert.deepEqual([r.heard, r.takes, r.s], [["", "", "move", "move"], [false, false, false, false], { press: null, sel: { a: [2, 4], b: [5, 4] } }]);
  assert.deepEqual(mouse([{ ...down, alt: true }, over, back]).heard, ["down", "drag", "up+move"]);
});

test("dragStep: a move with no button is the program's hover, and a release with no press says nothing", () => {
  assert.deepEqual(mouse([{ kind: "move", cell: [1, 1] }, { kind: "up", cell: [1, 1] }]).heard, ["move", ""]);
  // A button held from outside the terminal: the program's drag, as before.
  assert.deepEqual(mouse([{ kind: "move", cell: [1, 1], held: true }]).heard, ["drag"]);
});

test("titles_ended_by_bel_or_st", () => {
  assert.deepEqual(titles("a\x1b]0;one\x07b\x1b]2;two; three\x1b\\c"), ["one", "two; three"]);
  // Cleared by its program; the icon's name (OSC 1) and the clipboard (52) are not titles.
  assert.deepEqual(titles("\x1b]0;\x07"), [""]);
  assert.deepEqual(titles("\x1b]1;icon\x07\x1b]52;c;aGk=\x07"), []);
  assert.equal(titles(`\x1b]0;${"x".repeat(5000)}\x07`)[0].length, 1000);
});

test("an_open_title_is_not_one", () => {
  assert.deepEqual(titles("\x1b]0;cut across two chunks"), []);
  assert.deepEqual(titles("\x1b]0;open\x1b[2J\x07"), []);
});

test("titles_of_plain_output_is_empty", () => {
  assert.deepEqual(titles("]0;no escape\x07 \x1b[1mbold\x1b[0m"), []);
});

/** How many regex runs and `lastIndexOf` scans `fn` makes: every regex method goes through `RegExp.prototype.exec`. */
function scans(fn: () => void): number {
  const [exec, lastIndexOf] = [RegExp.prototype.exec, String.prototype.lastIndexOf];
  let n = 0;
  RegExp.prototype.exec = function (this: RegExp, s: string) {
    n++;
    return exec.call(this, s);
  };
  String.prototype.lastIndexOf = function (this: string, ...a: [string, number?]) {
    n++;
    return lastIndexOf.apply(this, a);
  };
  try {
    fn();
  } finally {
    [RegExp.prototype.exec, String.prototype.lastIndexOf] = [exec, lastIndexOf];
  }
  return n;
}

test("output: a chunk with none of the sequences is not scanned for them, and comes out as it went in", () => {
  const plain = "PS C:\\code> cargo build\r\n   Compiling orrery v0.30.0\r\n";
  const m: Modes = {};
  const st = colourState();
  let out: unknown[] = [];
  const n = scans(() => {
    out = [trackModes(m, plain), caretShape(plain, "bar"), clipboardWrites(plain), titles(plain), colourReplies(plain, DARK), windowColours(st, plain, DARK)];
  });
  assert.equal(n, 0);
  assert.deepEqual(out, [false, "bar", [], [], [], plain]);
  assert.deepEqual([m.mouse, m.motion, st], [false, 0, colourState()]);
});

test("output: the short cuts keep what the full scans give, a sequence cut across two chunks included", () => {
  // Each family's sequence once, then the same text with none, in one run of state.
  const chunks = ["\x1b[?1000h\x1b[?1006h", "plain", "\x1b[6 q", "x", "\x1b]52;c;aGk=\x07", "y", "\x1b]11;?\x07", "z", "a\x1b[2", "mb\x1b[22mc", "no escape", "\x1b[?1000l", "end"];
  const m: Modes = {};
  const st = colourState();
  let caret: Caret = "block";
  const seen = chunks.map((c) => {
    const changed = trackModes(m, c);
    caret = caretShape(c, caret);
    return [changed, caret, clipboardWrites(c), colourReplies(c, DARK), windowColours(st, c, DARK)];
  });
  assert.deepEqual(seen.map((r) => r[0]), [true, false, false, false, false, false, false, false, false, false, false, true, false]);
  assert.deepEqual(seen.map((r) => r[1]), ["block", "block", "bar steady", "bar steady", "bar steady", "bar steady", "bar steady", "bar steady", "bar steady", "bar steady", "bar steady", "bar steady", "bar steady"]);
  assert.deepEqual(seen[4][2], ["hi"]);
  assert.deepEqual(seen[6][3], ["\x1b]11;rgb:1212/1313/1515\x07"]);
  // The faint cut across "a\x1b[2" and "mb…": held, then rewritten whole.
  assert.equal(seen[8][4], "a");
  assert.equal(seen[9][4], `\x1b[2;${DIM_INK}mb\x1b[22;39mc`);
  assert.deepEqual([seen[10][4], st.carry], ["no escape", ""]);
  assert.deepEqual([m.mouse, m.sgr], [false, true]);
});

test("a selection let go is copied and said once; nothing when it is empty or the setting is off", () => {
  assert.deepEqual(copyAtRelease("word", true, ""), { copy: true, say: true });
  // The same selection reported again: copied, not said twice.
  assert.deepEqual(copyAtRelease("word", true, "word"), { copy: true, say: false });
  assert.deepEqual(copyAtRelease("", true, ""), { copy: false, say: false });
  assert.deepEqual(copyAtRelease("word", false, ""), { copy: false, say: false });
});
