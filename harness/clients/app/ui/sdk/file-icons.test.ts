// node --test harness/clients/app/ui/sdk/file-icons.test.ts (the shell's build skips `.test.` files; its tsconfig
// has no node types, hence the ignores).
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore a `.ts` path, for node
import { fileIconDrawing, fileIconId, fileIconIds, fileIconMatches } from "./file-icons.ts";

test("a name finds its icon: whole name, then the longest extension, else the plain file", () => {
  const got = (n: string) => fileIconId(n);
  assert.equal(got("src/main.ts"), "typescript");
  assert.equal(got("a.test.ts"), "test-ts");
  assert.equal(got("types.d.ts"), "typescript-def");
  assert.equal(got("App.TSX"), "react_ts");
  assert.equal(got("index.js"), "javascript");
  assert.equal(got("lib.rs"), "rust");
  assert.equal(got("Main.java"), "java");
  assert.equal(got("C:\\repo\\Cargo.toml"), "rust");
  assert.equal(got("Dockerfile"), "docker");
  assert.equal(got("package.json"), "nodejs");
  assert.equal(got("old.md → README.md"), "readme");
  assert.equal(got(".gitignore"), "git");
  assert.equal(got("notes"), "file");
  assert.equal(got("weird.zzz"), "file");
  assert.equal(got("docs/roadmap/"), "file");
  assert.equal(got(""), "file");
});

test("every name and extension points at a drawing, and every drawing parses", () => {
  const ids = fileIconIds();
  for (const packed of fileIconMatches()) for (const g of packed.split(";")) assert.ok(ids.includes(g.slice(0, g.indexOf("="))), g.slice(0, 40));
  for (const id of ids) {
    const d = fileIconDrawing(id);
    assert.ok(d.box.length === 4 && d.box.every(Number.isFinite) && d.box[2] > 0, id);
    assert.ok(d.parts.length > 0, id);
    // The set marks its invisible box `fill="none"` on the whole drawing: it must not come out as a black square.
    assert.ok(!d.parts.some((p) => /^M0 0h24v24H0z$/i.test(p.d)), `${id} has a box behind it`);
    for (const p of d.parts) assert.ok(/^#[0-9a-f]{3,8}$/i.test(p.fill) && /^[Mm]/.test(p.d) && Number.isFinite(p.dx), `${id}: ${p.fill}`);
  }
  assert.deepEqual(fileIconDrawing("nope"), fileIconDrawing("file"));
});

test("a row with no name yet draws the plain file", () => {
  assert.equal(fileIconId(undefined as unknown as string), "file");
});
