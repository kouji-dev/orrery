import { test } from "node:test";
import assert from "node:assert/strict";
import { devEnv } from "./dev.mjs";

test("dev env points the harness at this checkout and an isolated home", () => {
  const e = devEnv("T", {});
  assert.ok(e.ORRERY_HARNESS_BIN.startsWith("T") && /orrery(\.exe)?$/.test(e.ORRERY_HARNESS_BIN) && e.ORRERY_HARNESS_BIN.includes("debug"));
  assert.ok(e.ORRERY_HARNESS_HOME.endsWith("orrery-home") && e.ORRERY_HARNESS_HOME.includes(".dev"));
  assert.equal(devEnv("T", { ORRERY_HARNESS_HOME: "X" }).ORRERY_HARNESS_HOME, "X");
});
