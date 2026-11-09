// @ts-check
// The A2UI builder (decision 0122) gives the surfaces the binding fixtures
// hold (harness/clients/conformance/binding): the same structure, written in
// code. Type-checked with checkJs.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { a2ui } from "@getorrery/ext";

const { c, path, call, text, event, surface, set, update, remove, CATALOG_ID } = a2ui;

const fixture = (name) =>
  JSON.parse(readFileSync(new URL(`../../../../clients/conformance/binding/${name}.json`, import.meta.url), "utf8")).structure;

test("format-string: a template over a list, text with values", () => {
  const msg = surface({
    id: "prs",
    components: [
      c("root", "Column", { children: { componentId: "r", path: "/prs" } }),
      c("r", "Text", { text: text("#${number} ${title} (${/repo}) \\${x}") }),
    ],
  });
  const { catalogId, components } = msg.createSurface;
  assert.deepEqual({ catalogId, components }, fixture("format-string"));
});

test("button: a child's text, an event read when pressed", () => {
  const msg = surface({
    id: "b",
    components: [
      c("root", "Button", { child: "l", variant: "danger", action: event("state.inc", { path: "/reviewed", by: 1 }) }),
      c("l", "Text", { text: "Mark reviewed" }),
    ],
  });
  const { catalogId, components } = msg.createSurface;
  assert.deepEqual({ catalogId, components }, fixture("button"));
});

test("the other messages, and names outside the catalog refused", () => {
  assert.deepEqual(set("ci", "/failed", 2), { version: "1.0", updateDataModel: { surfaceId: "ci", path: "/failed", value: 2 } });
  assert.equal(update("ci", [c("root", "Badge", { text: "x" })]).updateComponents.components[0].component, "Badge");
  assert.deepEqual(remove("ci"), { version: "1.0", deleteSurface: { surfaceId: "ci" } });
  assert.deepEqual(path("/a"), { "@path": "/a" });
  assert.deepEqual(call("gt", { value: path("/n"), to: 0 }), { "@call": "gt", args: { value: { "@path": "/n" }, to: 0 } });
  assert.equal(surface({ id: "x", components: [], place: "band", title: "CI" }).createSurface.metadata?.extensions?.dev_getorrery?.place, "band");
  assert.equal(CATALOG_ID, "https://getorrery.dev/a2ui/catalog/v1.json");
  assert.throws(() => c("x", "Modal"), /not in our catalog/);
});

test("every message the builder makes is A2UI v1.0, by A2UI's own library", async () => {
  const { AgentToRendererMessageSchema } = await import("@a2ui/web_core/v1_0");
  const msgs = [
    a2ui.surface({ id: "s", components: [a2ui.c("root", "Text", { text: a2ui.text("${/n} open") })], data: { n: 2 }, place: "band", title: "S" }),
    a2ui.set("s", "/n", 3),
    a2ui.update("s", [a2ui.c("root", "Button", { child: "l", action: a2ui.event("go", { n: a2ui.path("/n") }) })]),
    a2ui.remove("s"),
  ];
  for (const m of msgs) {
    const r = AgentToRendererMessageSchema.safeParse(m);
    assert.ok(r.success, r.success ? "" : JSON.stringify(r.error.issues));
  }
});
