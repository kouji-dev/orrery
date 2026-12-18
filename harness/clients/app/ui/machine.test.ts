// The local machine's id and label (audit A16), under node, no dependency: `node --test harness/clients/app/ui/machine.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node's own module
import { readFileSync } from "node:fs";
// @ts-ignore node resolves the .ts file itself
import { LOCAL, machineLabel } from "./machine.ts";

// @ts-ignore node's own global
const read = (rel: string): string => readFileSync(new URL(rel, import.meta.url), "utf8");
const quoted = (text: string, re: RegExp): string => JSON.parse(re.exec(text)?.[1] ?? "null");

test("the id is what the host sends and the SDK maps: a change to it migrates every persisted copy", () => {
  // Pinned: tabs, `[[sessions]] machine` written by hand, the node's wire and the views' desk all carry it.
  assert.equal(LOCAL, "this computer");
  assert.equal(quoted(read("../src/machines.rs"), /pub const LOCAL: &str = ("[^"]*");/), LOCAL, "machines.rs LOCAL");
  assert.equal(quoted(read("./sdk/app.ts"), /const SHELL_LOCAL = ("[^"]*");/), LOCAL, "sdk/app.ts maps the shell's id");
  const sdk = /export const LOCAL_MACHINE = ("[^"]*");/;
  assert.equal(quoted(read("./sdk/app.ts"), sdk), quoted(read("../../app-sdk-ts/src/index.ts"), sdk), "the SDK's id, contract and app");
});

test("the label: this computer for the local id, a machine's name otherwise", () => {
  assert.equal(machineLabel(LOCAL), "this computer");
  assert.equal(machineLabel("devbox"), "devbox");
});
