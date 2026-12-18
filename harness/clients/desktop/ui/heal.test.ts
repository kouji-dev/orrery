// The heal's rules under node, no dependency: `node --test harness/clients/desktop/ui/heal.test.ts` (node 22.18+
// strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { askLine, failedLine, footer, merge, olderChip, plan, waitLine } from "./heal-lines.ts";

test("Heal chip: what the top bar says while the older service stays", () => {
  assert.equal(olderChip(0), "Service is older");
  assert.equal(olderChip(1), "Service is older · waiting for 1 agent");
  assert.equal(olderChip(3), "Service is older · waiting for 3 agents");
});

test("Heal plan: notes what runs, waits for working and needs-you", () => {
  const p = plan([
    { name: "api", state: "working", cont: true },
    { name: "web", state: "running", cont: false },
    { name: "old", state: "stopped", cont: true },
    { name: "ask", state: "needs-you", cont: true },
  ]);
  assert.deepEqual(p.wait, ["api", "ask"]);
  assert.deepEqual(p.note, { sessions: [{ name: "api", cont: true }, { name: "web", cont: false }, { name: "ask", cont: true }] });
  assert.deepEqual(plan([]), { wait: [], note: { sessions: [] } });
});

test("Heal merge: a cut-short note and this one's, each name once", () => {
  const old = { sessions: [{ name: "a", cont: true }, { name: "b", cont: true }] };
  assert.deepEqual(merge(old, { sessions: [{ name: "b", cont: false }] }), { sessions: [{ name: "a", cont: true }, { name: "b", cont: false }] });
  assert.deepEqual(merge(null, { sessions: [] }), { sessions: [] });
});

test("Heal footer: counts, singulars, failures", () => {
  assert.equal(footer({ continued: 5, started: 2, failed: [] }), "service updated · 5 sessions continued, 2 started again");
  assert.equal(footer({ continued: 1, started: 1, failed: [] }), "service updated · 1 session continued, 1 started again");
  assert.equal(footer({ continued: 0, started: 1, failed: [] }), "service updated · 1 session started again");
  assert.equal(footer({ continued: 2, started: 0, failed: [] }), "service updated · 2 sessions continued");
  assert.equal(footer({ continued: 0, started: 0, failed: [] }), "service updated");
  assert.equal(
    footer({ continued: 1, started: 0, failed: [{ name: "api", why: "codex is not installed" }] }),
    "service updated · 1 session continued · ✗ api did not come back: codex is not installed",
  );
});

test("Heal lines: waiting, ask, failed", () => {
  assert.equal(waitLine(1), "service update waits for 1 agent to finish · Restart now: Commands › Restart service");
  assert.equal(waitLine(3), "service update waits for 3 agents to finish · Restart now: Commands › Restart service");
  assert.match(askLine, /^Orrery's service is older than the app: Restart service/);
  assert.equal(failedLine("No orrery.", "Reinstall."), "✗ The new service did not start: No orrery. Reinstall.");
});
