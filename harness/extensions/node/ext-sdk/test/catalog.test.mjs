// @ts-check
// The structure builder gives the same JSON as the binding fixtures'
// hand-written `structure` (harness/clients/conformance/binding). Type-checked
// with checkJs: each `@ts-expect-error` line is a mistake the types refuse.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { bind, catalog as c } from "@getorrery/ext";

const fixture = (name) =>
  JSON.parse(readFileSync(new URL(`../../../../clients/conformance/binding/${name}.json`, import.meta.url), "utf8")).structure;

test("each-keyed-rows", () => {
  const built = c.table({
    columns: ["job", "status"],
    rowAction: "open-run",
    rows: bind.each("/runs", (b) => ({ key: b.fmt("${/id}"), cells: [b.data("/name"), b.data("/status")] })),
  });
  assert.deepEqual(built, fixture("each-keyed-rows"));
});

test("each-nodes", () => {
  const built = c.column(bind.each("/runs", c.text("${/name}: ${/status}")));
  assert.deepEqual(built, fixture("each-nodes"));
});

test("then-else", () => {
  const built = c.row([
    c.badge(bind.fmt("${/failed} failed"), { tone: bind.when(bind.gt("/failed", 0), "error", "success") }),
    c.badge("ok", { tone: bind.when(bind.gt("/ok", 0), "error", "success") }),
    c.badge("x", { tone: bind.when(bind.gt("/ok", 0), "error") }),
    c.text(bind.when(bind.data("/failed"), bind.data("/ms", { format: "duration" }))),
    c.text(bind.when(bind.any(bind.data("/ok")), "yes", "${/failed} left")),
  ]);
  assert.deepEqual(built, fixture("then-else"));
});

test("visible", () => {
  const built = c.column([
    c.text("a", { visible: false }),
    c.text("b", { visible: bind.data("/on") }),
    c.text("c", { visible: bind.gt("/n", 1) }),
    c.column(bind.each("/runs", c.text("${/name}", { visible: bind.data("/failed") }))),
  ]);
  assert.deepEqual(built, fixture("visible"));
});

test("conditions-all-any", () => {
  /** @param {string} label @param {import("../types/index.d.ts").Condition} cond */
  const pair = (label, cond) => ({ label, value: bind.when(cond, "true", "false") });
  const built = c.kv({
    items: [
      pair("all", bind.all(bind.gt("/n", 0), bind.eq("/s", "run"))),
      pair("all-false", bind.all(true, false)),
      pair("any", bind.any(bind.gt("/n", 9), bind.data("/on"))),
      pair("any-empty", bind.any()),
      pair("all-empty", bind.all()),
      pair("nested", bind.any(false, bind.all(bind.data("/z")))),
    ],
  });
  assert.deepEqual(built, fixture("conditions-all-any"));
});

test("the types refuse a wrong id, prop or value", () => {
  // @ts-expect-error: no catalog id `grid`
  assert.throws(() => c.grid({}));
  // @ts-expect-error: `level` is a heading's, not a text's
  c.text("x", { level: 2 });
  // @ts-expect-error: a heading is level 1, 2 or 3
  c.heading("x", { level: 4 });
  // @ts-expect-error: a button needs an action
  c.button({ label: "Rerun" });
  // @ts-expect-error: a callout is never neutral
  c.callout({ tone: "neutral", text: "x" });
  // @ts-expect-error: a pointer starts with `/`
  bind.data("failed");
  // @ts-expect-error: no format `seconds`
  bind.data("/ms", { format: "seconds" });
  // @ts-expect-error: a collapsible needs a title
  c.collapsible({}, []);
  // @ts-expect-error: inside `each` too: no cell style `loud`
  c.table({ columns: ["a"], rows: bind.each("/r", [{ text: "x", style: "loud" }]) });
});

test("props, children and each compose", () => {
  const built = c.box({ title: "CI" }, [
    c.collapsible({ title: "Runs", open: true }, bind.each("/runs", (row) => c.text(row.data("/name")))),
    c.divider(),
    c.button({ label: "Rerun", action: "rerun", tone: "primary" }),
  ]);
  assert.deepEqual(built.children?.[1], { type: "divider" });
});
