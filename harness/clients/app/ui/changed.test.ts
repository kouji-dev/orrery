// A post sent only on a change, under node, no dependency: `node --test harness/clients/app/ui/changed.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { onChange } from "./changed.ts";

test("focus: a tab's flip that leaves what views read the same posts nothing; a change posts once", () => {
  const sent: unknown[] = [];
  const post = onChange((v: unknown) => sent.push(v));
  const focus = (state: string) => ({ tab: { terminal: "t1", state }, tabs: [{ terminal: "t1", state }], asks: {}, machines: [], theme: { colour: true, look: "dark" } });
  post(focus("running"));
  post(focus("running"));
  post(focus("working"));
  post(focus("working"));
  post(focus("running"));
  assert.deepEqual(sent.map((f: any) => f.tab.state), ["running", "working", "running"]);
});

test("focus: the first value is always sent, null included", () => {
  const sent: unknown[] = [];
  const post = onChange((v: unknown) => sent.push(v));
  post(null);
  post(null);
  assert.deepEqual(sent, [null]);
});
