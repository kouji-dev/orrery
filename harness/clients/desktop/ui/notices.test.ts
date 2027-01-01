// The footer's notices and the restart's offer under node, no dependency: `node --test harness/clients/desktop/ui/notices.test.ts`
// (node 22.18+ strips the types).
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { KEEP, deleteAsks, dirsIn, keep, nextInFolder, backLine, stoppedByRestart, troubleLine, troubleOf, trustGranted, trustOffer, unknownLine, type Notice } from "./notices.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};

test("Notices: kept in order, an error marked, never more than 20", () => {
  let l: Notice[] = [];
  l = keep(l, "✓ Copied", 1);
  l = keep(l, "✗ It failed: do this", 2);
  eq(l.map((n) => [n.text, n.error]), [["✓ Copied", false], ["✗ It failed: do this", true]], "two, the failure marked");
  for (let i = 0; i < 30; i++) l = keep(l, `n${i}`, 10 + i);
  eq(l.length, KEEP, "bounded");
  eq([l[0].text, l[KEEP - 1].text], ["n10", "n29"], "the oldest go first");
});

test("Notices: the newest of one thing takes the place of the one before", () => {
  const l = keep(keep(keep([], "api answered 1", 1, undefined, "answered:s-1"), "other", 2), "api answered 3", 3, undefined, "answered:s-1");
  eq(l.map((n) => n.text), ["other", "api answered 3"], "one line for a session");
});

test("Restart: the offer lists the open agent sessions it stopped, and only after a cold start with nothing running", () => {
  const ss = [{ name: "a", run: "claude" }, { name: "b", run: "codex" }, { name: "sh" }, { name: "c", run: "claude" }];
  const stopped = (n: string) => n !== "b";
  eq(stoppedByRestart(true, 0, ss, ["a", "b", "sh"], stopped), ["a"], "open, an agent, stopped: not a shell, not a closed one, not a running one");
  eq(stoppedByRestart(false, 0, ss, ["a"], stopped), [], "a warm start: the person stopped them");
  eq(stoppedByRestart(true, 2, ss, ["a"], stopped), [], "sessions kept running: no restart");
  eq(stoppedByRestart(true, 0, [], [], stopped), [], "no session");
});

test("Delete: one rule, a running terminal asks, the rest gets Undo", () => {
  eq([deleteAsks(true), deleteAsks(false)], ["ask", "undo"], "running asks; stopped is undone");
});

test("Undo: a deleted session goes back above the next one of its own folder", () => {
  const l = [{ name: "a", folder: "f" }, { name: "x" }, { name: "b", folder: "g" }, { name: "c", folder: "f" }, { name: "y" }];
  eq(nextInFolder(l, "a"), "c", "skips the other folders");
  eq(nextInFolder(l, "x"), "y", "no folder: the next with none");
  eq(nextInFolder(l, "c"), null, "last in its folder");
  eq(nextInFolder(l, "gone"), null, "not in the list");
});

test("Trust: the folders asked about, and what the footer offers (audit A8)", () => {
  const list = [
    { name: "a", folder: "shop", dir: "C:/p/shop" },
    { name: "b", folder: "shop", dir: "C:/p/shop" },
    { name: "c", folder: "shop", dir: "/srv/shop", machine: "box" },
    { name: "d", folder: "infra", dir: "C:/p/infra" },
    { name: "e", folder: "shop" },
  ];
  eq(dirsIn(list, "shop", "local"), ["C:/p/shop"], "this machine's, each once, none without a dir");
  eq(trustOffer({ folder: "C:/p/shop", trusted: false, hasSetup: true }), "This folder's setup is not loaded: C:/p/shop", "a setup not loaded: offered");
  eq(trustOffer({ folder: "C:/p/shop", trusted: true, hasSetup: false }), null, "trusted: nothing");
  eq(trustOffer({ folder: "C:/p/shop", trusted: false, hasSetup: false }), null, "nothing to load: nothing");
  eq(trustGranted({ folder: "C:/p/shop", trusted: true, hasSetup: false, restart: true }).includes("Restart its sessions"), true, "a setup: restart said");
  eq(trustGranted({ folder: "C:/p/shop", trusted: true, hasSetup: false }), "✓ C:/p/shop is trusted.", "no setup: just trusted");
});

test("config-ade.toml that does not read: the footer's line, with a copy, without, a workspace's (decision 0200)", () => {
  const now = new Date(2026, 11, 28, 18, 0).getTime();
  const at = (day: number) => new Date(2026, 11, day, 9, 5).getTime() / 1000;
  const file = "C:\\Users\\me\\.orrery\\config-ade.toml";
  const line = (s: object) => troubleLine(troubleOf({ problem: 'line 41: expected "=".\n', file, yours: true, ...s })!, now);
  eq(line({ kept: at(28) }), 'config-ade.toml is not read: line 41: expected "=". Showing your setup from 09:05.', "today: the time");
  eq(line({ kept: at(27) }), 'config-ade.toml is not read: line 41: expected "=". Showing your setup from 2026-12-27 09:05.', "another day: its date");
  eq(line({}), 'config-ade.toml is not read: line 41: expected "=". Showing the defaults.', "no copy");
  eq(line({ yours: false, file: "C:/p/shop/.orrery/config-ade.toml" }), 'C:/p/shop/.orrery/config-ade.toml is not read: line 41: expected "=". Your own setup applies, and open tabs are not saved.', "a workspace's");
  eq([troubleOf({ unknown: [] }), troubleOf(null)], [null, null], "a file that reads: no trouble");
  const back = backLine(troubleOf({ problem: "x", kept: at(28), yours: true })!, "C:\\Users\\me\\.orrery\\config-ade.unreadable-17.toml", now);
  eq(back, "✓ Your setup from 09:05 is back. The file that did not read is beside it: config-ade.unreadable-17.toml", "put back");
  eq(backLine(troubleOf({ problem: "x" })!, "", now, ["error reports", "updates"]), "✓ Your setup is back. Off, since that file had a change about it: error reports, updates", "a no is kept");
});

test("Unknown keys: one notice, three named at most", () => {
  eq(unknownLine([]), null, "none");
  eq(unknownLine(["layout.rihgt"]), "Orrery ignores a line of config-ade.toml: layout.rihgt. The rest applies.", "one");
  eq(unknownLine(["a", "b", "c", "d", "e"]), "Orrery ignores 5 lines of config-ade.toml: a, b, c and 2 more. The rest applies.", "five");
});
