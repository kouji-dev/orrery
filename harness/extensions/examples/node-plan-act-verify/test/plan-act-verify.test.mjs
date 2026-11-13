// The flow, hook by hook, with no host and no model: `node --test test/`.
import test from "node:test";
import assert from "node:assert/strict";

process.env.ORRERY_EXT_NO_SERVE = "1";
const { default: ext, stepsOf } = await import("../index.mjs");

const gate = ext.interceptors["tool.before"];
const section = ext.contextSections[0];
const host = (session, config = {}) => ({ at: { session, agent: "main" }, config });
const after = (h, tasks, last) => ext.driver.afterTask({ last, tasks }, h);

const PLAN = "Here is the plan:\n1. Read the file\n2. Fix the bug\n3. Run the test\n";

test("plan phase: the section asks for a plan and a tool call is refused, with why", () => {
  const h = host("s-plan");
  assert.match(section.render(h), /numbered plan/);
  const verdict = gate.run({ tool: "builtin.read", input: { path: "a" } }, h);
  assert.match(verdict.deny, /no tools while planning/);
  assert.equal(gate.mode, "gate");
});

test("act: the driver sends the step inputs in order, tools open", () => {
  const h = host("s-act");
  assert.equal(after(h, 1, PLAN), "Carry out step 1 of 3: Read the file");
  assert.equal(gate.run({ tool: "builtin.read", input: {} }, h), null);
  assert.equal(section.render(h), null);
  assert.equal(after(h, 2, "read it"), "Carry out step 2 of 3: Fix the bug");
  assert.equal(after(h, 3, "fixed"), "Carry out step 3 of 3: Run the test");
});

test("ends after verify: one verify input, then nothing, and the next run plans again", () => {
  const h = host("s-end");
  after(h, 1, PLAN);
  after(h, 2, "");
  after(h, 3, "");
  const verify = after(h, 4, "tests pass");
  assert.match(verify, /^Verify:/);
  assert.match(verify, /3\. Run the test/);
  assert.equal(after(h, 5, "all done"), null);
  assert.ok(gate.run({ tool: "builtin.read", input: {} }, h).deny, "back to the plan phase");
});

test("stops at the cap: default 6, `maxSteps` from config, the rest named in verify", () => {
  const ten = Array.from({ length: 10 }, (_, i) => `${i + 1}. step ${i + 1}`).join("\n");
  const h = host("s-cap");
  assert.equal(after(h, 1, ten), "Carry out step 1 of 6: step 1");
  for (let t = 2; t <= 6; t++) assert.match(after(h, t, ""), new RegExp(`^Carry out step ${t} of 6`));
  assert.match(after(h, 7, ""), /^Verify:[\s\S]*4 more step\(s\) past the cap/);
  assert.equal(after(h, 8, ""), null);

  const two = host("s-cap2", { maxSteps: 2 });
  assert.equal(after(two, 1, ten), "Carry out step 1 of 2: step 1");
  assert.match(after(two, 2, ""), /^Carry out step 2 of 2/);
  assert.match(after(two, 3, ""), /^Verify:/);
});

test("a plan with no numbered lines is one step; sessions do not share state", () => {
  assert.deepEqual(stepsOf("1) a\n  2. b\nnot 3 c"), ["a", "b"]);
  const h = host("s-none");
  assert.equal(after(h, 1, "I will just do it."), "Carry out step 1 of 1: the task as asked");
  assert.ok(gate.run({ tool: "x", input: {} }, host("s-other")).deny);
});
