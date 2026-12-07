// A terminal's subscription as the shell keeps it, against a fake host, under node:
// `node --test harness/clients/app/ui/attach.test.ts` (node 22.18+ strips the types). The stale `sub`, the gap and
// the acknowledgements are the host's (`attach.rs`, its own tests); this side draws what the host sends.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { attachTerminal, type AttachSink } from "./attach.ts";

function fake(reply: (json: any) => any = () => ({ terminal: "t-01", sub: 7, seq: 41, state: "running", size: { cols: 80, rows: 24 } })) {
  const asked: any[] = [];
  const subs = new Map<string, Set<(f: any) => void>>();
  const host = {
    ask: (json: any) => {
      asked.push(json);
      return Promise.resolve(reply(json));
    },
    on: (kind: string, cb: (f: any) => void) => {
      if (!subs.has(kind)) subs.set(kind, new Set());
      subs.get(kind)!.add(cb);
      return () => subs.get(kind)!.delete(cb);
    },
  };
  const send = (kind: string, f: any) => subs.get(kind)?.forEach((cb) => cb(f));
  const seen: string[] = [];
  const sink: AttachSink = {
    reset: () => seen.push("reset"),
    output: (t) => seen.push(t),
    state: (s) => seen.push(`state ${s}`),
    exit: () => seen.push("exit"),
    sized: (by) => seen.push(by ? `sized ${by.pty.cols}x${by.pty.rows}` : "sized mine"),
    failed: (e) => seen.push(`failed ${e}`),
  };
  return { host, send, asked, seen, sink, subs };
}
const settle = () => new Promise<void>((r) => setTimeout(() => r(), 0));

test("attaches with v 2 and draws the snapshot on a reset, then the chunks", async () => {
  const f = fake();
  const sub = attachTerminal("t-01", f.host, f.sink);
  sub.attach();
  assert.deepEqual(f.asked, [{ t: "terminal.attach", terminal: "t-01", v: 2 }]);
  f.send("terminal.output", { terminal: "t-01", text: "\x1bcscreen\x1b[3", reset: true });
  f.send("terminal.output", { terminal: "t-01", text: "1mred" });
  await settle();
  // One reset, before the snapshot, none between it and the chunk that ends its escape.
  assert.deepEqual(f.seen, ["reset", "\x1bcscreen\x1b[3", "1mred", "state running"]);
});

test("a resync is a reset again; a reload attaches again for a new snapshot", async () => {
  const f = fake();
  const sub = attachTerminal("t-01", f.host, f.sink);
  sub.attach();
  sub.attach();
  assert.equal(f.asked.filter((a) => a.t === "terminal.attach").length, 2);
  f.send("terminal.output", { text: "\x1bcnow", reset: true });
  assert.deepEqual(f.seen.slice(0, 2), ["reset", "\x1bcnow"]);
});

test("detach once when it leaves for good; nothing heard after", async () => {
  const f = fake();
  const sub = attachTerminal("t-01", f.host, f.sink);
  sub.attach();
  await settle();
  sub.detach();
  sub.detach();
  sub.attach();
  assert.deepEqual(f.asked.map((a) => a.t), ["terminal.attach", "terminal.detach"]);
  f.send("terminal.output", { text: "late" });
  assert.ok(!f.seen.includes("late"));
  assert.equal([...f.subs.values()].reduce((n, s) => n + s.size, 0), 0);
});

test("this client's own resize heard before the attach's answer is not another client's size", async () => {
  const f = fake();
  const sub = attachTerminal("t-01", f.host, f.sink);
  sub.attach();
  // The pane is laid out and asks for its size; the node applies it and says so before the answer (80x24) lands.
  assert.equal(sub.resized({ cols: 120, rows: 30 }), true);
  f.send("terminal.size", { cols: 120, rows: 30 });
  await settle();
  assert.ok(!f.seen.some((x) => x.startsWith("sized 80x24")), `the stale answer was drawn: ${f.seen}`);
  assert.equal(sub.resized({ cols: 121, rows: 30 }), true, "still this client's to size");
});

test("another client's size: drawn and said; typing takes it back", async () => {
  const f = fake();
  const sub = attachTerminal("t-01", f.host, f.sink);
  assert.equal(sub.resized({ cols: 120, rows: 30 }), true);
  sub.attach();
  await settle();
  // The reply's size is another client's.
  assert.ok(f.seen.includes("sized 80x24"));
  // The terminal laid out at that grid is not this client's size: not asked for.
  assert.equal(sub.resized({ cols: 80, rows: 24 }), false);
  assert.equal(sub.resized({ cols: 81, rows: 24 }), false);
  assert.deepEqual(sub.typed(), { cols: 120, rows: 30 });
  assert.equal(f.seen.at(-1), "sized mine");
  assert.equal(sub.typed(), null);
  f.send("terminal.size", { cols: 100, rows: 40 });
  assert.equal(f.seen.at(-1), "sized 100x40");
  f.send("terminal.size", { cols: 120, rows: 30 });
  assert.equal(f.seen.at(-1), "sized mine");
});

test("an exited terminal: its reply, then its exit frame", async () => {
  const f = fake(() => ({ terminal: "t-01", sub: 7, seq: 3, state: "exited", size: { cols: 80, rows: 24 } }));
  const sub = attachTerminal("t-01", f.host, f.sink);
  sub.attach();
  f.send("terminal.output", { text: "\x1bcbye", reset: true });
  f.send("terminal.exit", { code: 1 });
  await settle();
  assert.deepEqual(f.seen, ["reset", "\x1bcbye", "exit", "state exited"]);
});

test("an older node (no sub, no size) works the same", async () => {
  const f = fake(() => ({ terminal: "t-01", seq: 2, state: "running" }));
  const sub = attachTerminal("t-01", f.host, f.sink);
  sub.resized({ cols: 120, rows: 30 });
  sub.attach();
  f.send("terminal.output", { text: "\x1bc$ ls\r\n", reset: true });
  f.send("terminal.output", { text: "a" });
  await settle();
  assert.deepEqual(f.seen, ["reset", "\x1bc$ ls\r\n", "a", "state running"]);
});

test("a failed attach says why", async () => {
  const f = fake();
  f.host.ask = (() => Promise.reject("no node")) as any;
  attachTerminal("t-01", f.host, f.sink).attach();
  await settle();
  assert.deepEqual(f.seen, ["failed no node"]);
});
