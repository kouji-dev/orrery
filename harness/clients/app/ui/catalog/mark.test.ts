// node --test harness/clients/app/ui/catalog/mark.test.ts (the shell's build skips `.test.` files; its tsconfig has no
// node types, hence the ignores).
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { markShape, markTone, markWord } from "./mark.ts";

test("running and needs you differ by shape, not by colour alone", () => {
  assert.notEqual(markShape("running"), markShape("needs-you"));
  assert.equal(markShape("needs-you"), "diamond");
});

test("every state that the window tells apart has its own shape", () => {
  const shapes = ["running", "working", "needs-you", "failed", "stopped"].map(markShape);
  assert.equal(new Set(shapes).size, shapes.length);
});

test("a tool's states map onto the same marks", () => {
  assert.equal(markShape("pending"), markShape("working"));
  assert.equal(markTone("pending"), markTone("running"));
  assert.equal(markShape(undefined), "dot");
});

test("tones and words", () => {
  assert.equal(markTone("needs-you"), "at");
  assert.equal(markTone("done"), "ok");
  assert.equal(markTone("failed"), "er");
  assert.equal(markTone("stopped"), "d");
  assert.equal(markWord("needs-you"), "needs you");
  assert.equal(markTone("away"), "d");
  assert.equal(markWord("away"), "not connected");
});

test("done and exited have their own marks (UX A7): done is not running, exited is not stopped", () => {
  assert.equal(markShape("done"), "check");
  assert.notEqual(markShape("done"), markShape("running"));
  assert.equal(markShape("exited"), "square");
  assert.notEqual(markShape("exited"), markShape("stopped"));
  assert.equal(markTone("exited"), "d"); // a failed tool is red; an exited terminal is muted, as the TUI's ■
  const shapes = ["running", "working", "needs-you", "done", "exited", "stopped", "away"].map(markShape);
  assert.equal(new Set(shapes).size, shapes.length);
});
