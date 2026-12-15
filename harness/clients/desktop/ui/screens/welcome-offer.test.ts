// Welcome's offered views under node, no dependency: `node --test harness/clients/desktop/ui/screens/welcome-offer.test.ts`.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { offeredRows } from "./welcome-offer.ts";

const lsp = { id: "lsp", title: "LSP", description: "Edit files.", version: "0.1.0", kinds: { workspace: true, agent: false }, requires: [{ aspect: "read", scope: ["$WORKSPACE/**"] }] };

test("an offered view becomes a row that is not installed, with its consent lines", () => {
  const [row] = offeredRows({ offered: [lsp] }, []);
  assert.equal(row.id, "lsp");
  assert.equal(row.title, "LSP");
  assert.equal(row.installed, false);
  assert.equal(row.workspace, true);
  assert.deepEqual(row.requires, lsp.requires);
});

test("a view already listed as a starter is left to the starters", () => {
  assert.deepEqual(offeredRows({ offered: [{ ...lsp, id: "projects" }] }, ["projects"]), []);
});

test("no offered list, or a reply that is not one, offers nothing", () => {
  assert.deepEqual(offeredRows({}, []), []);
  assert.deepEqual(offeredRows(null, []), []);
  assert.deepEqual(offeredRows({ offered: "x" }, []), []);
});

test("a missing title falls back to the id", () => {
  assert.equal(offeredRows({ offered: [{ id: "performance" }] }, [])[0].title, "performance");
});
