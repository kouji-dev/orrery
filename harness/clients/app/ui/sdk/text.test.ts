// node --test harness/clients/app/ui/sdk/text.test.ts (the shell's build skips `.test.` files; its tsconfig has no
// node types, hence the ignores).
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { clockText, cutMiddle, keyText } from "./text.ts";

test("a time is the hour today, with its day before", () => {
  const at = (day: number) => new Date(2026, 11, day, 9, 5).getTime();
  assert.equal(clockText(at(31), at(31) + 60_000), "09:05");
  assert.equal(clockText(at(27), at(31)), "2026-12-27 09:05");
});

test("a path is cut in the middle: its distinctive end shows", () => {
  const p = "C:/Users/someone/projects/shop/src/main.ts";
  const c = cutMiddle(p, 24);
  assert.equal(c.length, 24);
  assert.ok(c.endsWith("src/main.ts"), c);
  assert.ok(c.startsWith("C:/"), c);
  assert.ok(c.includes("…"));
});

test("short text, tiny limits and empty text come back whole", () => {
  assert.equal(cutMiddle("shop", 24), "shop");
  assert.equal(cutMiddle("", 5), "");
  assert.equal(cutMiddle("abcdefgh", 2), "abcdefgh");
  assert.equal(cutMiddle("abcdefgh", 8), "abcdefgh");
});

test("one format for every key hint", () => {
  assert.equal(keyText("ctrl+shift+p"), "Ctrl+Shift+P");
  assert.equal(keyText("ctrl+alt+pagedown"), "Ctrl+Alt+PageDown");
  assert.equal(keyText("Ctrl+Enter"), "Ctrl+Enter");
  assert.equal(keyText("ctrl+space"), "Ctrl+Space");
  assert.equal(keyText("f2"), "F2");
  assert.equal(keyText("alt+shift+left"), "Alt+Shift+←");
  assert.equal(keyText("ctrl+\\"), "Ctrl+\\");
  assert.equal(keyText("ctrl++"), "Ctrl++");
  assert.equal(keyText("ctrl+space t"), "Ctrl+Space T", "a leader sequence, key by key");
});

test("on macOS a chord reads in its signs (UX C25)", () => {
  assert.equal(keyText("ctrl+shift+p", true), "⌃⇧P");
  assert.equal(keyText("meta+k", true), "⌘K");
  assert.equal(keyText("cmd+enter", true), "⌘↩");
  assert.equal(keyText("alt+shift+left", true), "⌥⇧←");
  assert.equal(keyText("ctrl+space t", true), "⌃Space T", "a leader sequence, key by key");
  assert.equal(keyText("f2", true), "F2");
  assert.equal(keyText("↑↓", true), "↑↓");
  assert.equal(keyText("ctrl+shift+p", false), "Ctrl+Shift+P", "elsewhere: names and +");
});

test("what is not a chord is left as it was", () => {
  assert.equal(keyText(""), "");
  assert.equal(keyText("↑↓"), "↑↓");
  assert.equal(keyText("rust-analyzer lsp"), "rust-analyzer lsp");
  assert.equal(keyText("rust-analyzer"), "rust-analyzer");
});
