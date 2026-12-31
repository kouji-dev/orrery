// What the panel costs while nothing changes: the controller on an unchanged repository, the app's state pushed
// again and again (an agent's status flips) and the folder's ignored files and git's own data churning. Counted
// over a simulated minute: git runs, pane state (`desk.self.status`) calls and the panel's signal writes.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";

// A small signal graph, as nsh's behaves: a write of an equal value wakes nothing, a computed passes on a change only.
const r = vi.hoisted(() => {
  type Node = { run(): void; deps: Set<Set<Node>>; cleanups: (() => void)[] };
  let current: Node | undefined;
  const writes = { n: 0 };
  const track = (subs: Set<Node>) => {
    if (current) {
      subs.add(current);
      current.deps.add(subs);
    }
  };
  const notify = (subs: Set<Node>) => [...subs].forEach((n) => n.run());
  function signal<T>(v: T) {
    const subs = new Set<Node>();
    const read = () => (track(subs), v);
    read.set = (next: T) => {
      if (Object.is(next, v)) return;
      v = next;
      writes.n++;
      notify(subs);
    };
    return read;
  }
  function effect(fn: () => void) {
    const node: Node = {
      deps: new Set(),
      cleanups: [],
      run() {
        node.cleanups.splice(0).forEach((c) => c());
        node.deps.forEach((s) => s.delete(node));
        node.deps.clear();
        const prev = current;
        current = node;
        try {
          fn();
        } finally {
          current = prev;
        }
      },
    };
    node.run();
  }
  function computed<T>(fn: () => T) {
    const out = signal<T>(undefined as T);
    effect(() => {
      const v = fn();
      const was = writes.n;
      out.set(v);
      writes.n = was; // a memo's own value is not a panel write
    });
    return () => out();
  }
  const cleanup = (f: () => void) => {
    current?.cleanups.push(f);
  };
  const untracked = <T>(f: () => T) => {
    const prev = current;
    current = undefined;
    try {
      return f();
    } finally {
      current = prev;
    }
  };
  // The app's state: pushed again (a new object) whenever any tab changes.
  const appState = signal({ cwd: "/r" });
  return { signal, effect, computed, cleanup, untracked, writes, appState };
});

vi.mock("@getorrery/app/ui", () => ({ signal: r.signal, effect: r.effect, computed: r.computed, cleanup: r.cleanup, untracked: r.untracked, desktop: true }));
vi.mock("@getorrery/app", async (load) => {
  const real = await load<typeof import("@getorrery/app")>();
  return { ...real, focused: () => ({ id: "t1", name: "claude · r", command: "claude", args: [], cwd: r.appState().cwd, machine: "local", state: "running" }) };
});

const { controller } = await import("../views/controller");
const { deleteAsk, deleteFile } = await import("../views/changes");

const CLEAN = {
  "exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all": execOk(""),
  "exec git --no-optional-locks diff --numstat -z": execOk(""),
  "exec git --no-optional-locks diff --cached --numstat -z": execOk(""),
  "exec git --no-optional-locks symbolic-ref --short -q HEAD": execOk("main\n"),
  "exec git --no-optional-locks for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main": execOk("origin/main\0\n"),
  "exec git --no-optional-locks rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD": execOk(""),
  // The build output is ignored: git names it back.
  "exec git --no-optional-locks -c core.quotePath=false check-ignore -- /r/target/debug": execOk("/r/target/debug\n"),
  "exec git --no-optional-locks -c core.quotePath=false check-ignore -- /r/src": execOk("", 1),
};

describe("an idle minute", () => {
  let app: Double;
  beforeEach(() => {
    vi.useFakeTimers();
    app = createDouble({ answers: { ...CLEAN } }).install();
  });
  afterEach(() => {
    app.uninstall();
    vi.useRealTimers();
  });

  const spawns = () => app.calls.filter((c) => c.fn === "exec").length;
  const shared = () => app.calls.filter((c) => c.fn === "status").length;
  const watches = () => app.calls.filter((c) => c.fn === "watch").length;

  /** 60 s: the app's state pushed every 500 ms, the build writing every 50 ms, git's objects every 2 s. */
  async function idleMinute() {
    for (let t = 50; t <= 60_000; t += 50) {
      app.change("/r/target/debug/x.o");
      if (t % 500 === 0) {
        r.appState.set({ cwd: "/r" });
        r.writes.n--; // the push itself is the app's write, not the panel's
      }
      if (t % 2000 === 0) app.change("/r/.git/objects/ab/cdef");
      await vi.advanceTimersByTimeAsync(50);
    }
  }

  it("costs a bounded number of git runs, and writes nothing when nothing changed", async () => {
    const g = controller();
    await vi.advanceTimersByTimeAsync(10);
    expect(g.state()).toMatchObject({ ok: true });
    const [s0, w0, sh0, wa0] = [spawns(), r.writes.n, shared(), watches()];
    await idleMinute();
    const cost = { spawns: spawns() - s0, writes: r.writes.n - w0, shared: shared() - sh0, watches: watches() - wa0 };
    console.log("idle minute:", JSON.stringify(cost));
    // One `check-ignore` for the build's folder, then known; no status read, no write, no new watch.
    expect(cost.spawns).toBeLessThanOrEqual(2);
    expect(cost.writes).toBe(0);
    expect(cost.shared).toBe(0);
    expect(cost.watches).toBe(0);
  });

  it("tells its pane button: loading while git runs, the count after, the failure when git fails; a Refresh meanwhile waits", async () => {
    const STATUS = "exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all";
    const g = controller();
    await vi.advanceTimersByTimeAsync(10);
    expect(app.statuses).toEqual([{ loading: true }, { count: 0 }]);
    app.answers[STATUS] = execOk(" M src/a.ts\0");
    const first = g.refresh();
    expect(g.reading()).toBe(true);
    // A second press while it reads: the same read (one more pass), never a second one beside it.
    expect(g.refresh()).toBe(first);
    await vi.advanceTimersByTimeAsync(10);
    await first;
    expect(g.reading()).toBe(false);
    expect(app.statuses.slice(2)).toEqual([{ loading: true }, { count: 1 }]);
    delete app.answers[STATUS];
    await g.refresh();
    expect(app.statuses.at(-1)).toMatchObject({ failed: expect.any(String) });
  });

  it("the watched folder itself (the node lost changes) is read again, with no question to git about it", async () => {
    const g = controller();
    await vi.advanceTimersByTimeAsync(10);
    expect(g.state()).toMatchObject({ ok: true });
    const before = spawns();
    app.change("/r");
    await vi.advanceTimersByTimeAsync(1100);
    const ran = app.calls.filter((c) => c.fn === "exec").slice(before).map((c) => (c.args[1] as string[]).join(" "));
    expect(ran.some((x) => x.includes("status"))).toBe(true);
    expect(ran.some((x) => x.includes("check-ignore"))).toBe(false);
  });

  it("a folder that is no repository is read once and never watched (a shell in the home folder)", async () => {
    app.uninstall();
    app = createDouble({ answers: {} }).install(); // git answers nothing here: every read fails
    const g = controller();
    await vi.advanceTimersByTimeAsync(10);
    expect(g.state()).toMatchObject({ ok: false });
    const s0 = spawns();
    for (let t = 0; t < 10_000; t += 50) {
      app.change("/r/AppData/Local/Temp/x.tmp");
      await vi.advanceTimersByTimeAsync(50);
    }
    expect(watches()).toBe(0);
    expect(spawns() - s0).toBe(0);
  });

  it("a change on disk shows within a second; an action reads at once", async () => {
    const g = controller();
    await vi.advanceTimersByTimeAsync(10);
    app.answers["exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all"] = execOk(" M src/a.ts\0");
    app.change("/r/src/a.ts");
    await vi.advanceTimersByTimeAsync(1100);
    expect(g.changes().unstaged).toEqual([{ path: "src/a.ts", kind: "modified" }]);
    expect(app.statuses.at(-1)).toEqual({ count: 1 });

    app.answers["exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all"] = execOk("M  src/a.ts\0");
    app.answers["exec git --no-optional-locks rev-parse --show-toplevel"] = execOk("/r\n");
    app.answers["exec git --literal-pathspecs add -- src/a.ts"] = execOk("");
    await g.run("Staging…", async () => ({ ok: true }));
    await vi.advanceTimersByTimeAsync(0);
    expect(g.changes().staged).toEqual([{ path: "src/a.ts", kind: "modified" }]);
  });

  it("git's index and a file at the top wake a read without asking git; its objects do not", async () => {
    controller();
    await vi.advanceTimersByTimeAsync(10);
    const status = () => app.calls.filter((c) => c.fn === "exec" && (c.args[1] as string[]).includes("status")).length;
    const s0 = status();
    app.change("/r/.git/objects/ab/cdef");
    app.change("/r/.git/index.lock");
    await vi.advanceTimersByTimeAsync(1100);
    expect(status()).toBe(s0);
    app.change("/r/.git/index");
    await vi.advanceTimersByTimeAsync(1100);
    expect(status()).toBe(s0 + 1);
    app.change("/r/README.md");
    await vi.advanceTimersByTimeAsync(1100);
    expect(status()).toBe(s0 + 2);
    expect(app.calls.some((c) => c.fn === "exec" && (c.args[1] as string[]).includes("check-ignore"))).toBe(false);
  });

  it("never runs two reads at once", async () => {
    let open = 0;
    let most = 0;
    const exec = app.bridge.exec;
    app.bridge.exec = async (...a) => {
      most = Math.max(most, ++open);
      await new Promise((ok) => setTimeout(ok, 30));
      open--;
      return exec(...a);
    };
    controller();
    for (let i = 0; i < 100; i++) {
      app.change(`/r/src/a.ts`);
      await vi.advanceTimersByTimeAsync(20);
    }
    expect(most).toBe(1);
  });
});

// The controller's cwd effect: the list of the old folder must not outlive the folder change.
describe("a folder change", () => {
  let app: Double;
  beforeEach(() => {
    vi.useFakeTimers();
    app = createDouble({ answers: { ...CLEAN, "exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all": execOk(" M src/a.ts\0") } }).install();
  });
  afterEach(async () => {
    // Every controller of this file follows the folder: their reads end before the double goes.
    r.appState.set({ cwd: "/r" });
    await vi.advanceTimersByTimeAsync(10);
    app.uninstall();
    vi.useRealTimers();
  });

  it("empties the list at once, and it is filled only by the new folder's first read", async () => {
    const g = controller();
    await vi.advanceTimersByTimeAsync(10);
    expect(g.changes().unstaged).toEqual([{ path: "src/a.ts", kind: "modified" }]);

    r.appState.set({ cwd: "/s" });
    expect(g.state()).toBeUndefined();
    expect(g.changes()).toEqual({ staged: [], unstaged: [], branch: "" });

    await vi.advanceTimersByTimeAsync(10);
    expect(g.state()).toMatchObject({ ok: true });
    expect(g.changes().unstaged).toEqual([{ path: "src/a.ts", kind: "modified" }]);
  });
});

describe("a delete, asked and done", () => {
  let app: Double;
  beforeEach(() => {
    vi.useFakeTimers();
    app = createDouble({ answers: { ...CLEAN, "exec git --no-optional-locks rev-parse --show-prefix": execOk("\n"), "list /r/src/a.ts": fail("not a directory"), "list /r/src": [], "exec git --no-optional-locks check-ignore -- ./src/a.ts": execOk("", 1) } }).install();
  });
  afterEach(async () => {
    r.appState.set({ cwd: "/r" });
    await vi.advanceTimersByTimeAsync(10);
    app.uninstall();
    vi.useRealTimers();
  });

  /** Delete on `src/a.ts`; each question that shows, the last one answered yes by `yes`. */
  async function ask() {
    const g = controller();
    await vi.advanceTimersByTimeAsync(10);
    const shown: { title: string; text: string; run: () => void }[] = [];
    const c = { path: "src/a.ts", kind: "modified" as const };
    await g.ask(
      c,
      { question: (_there, failed) => deleteAsk(c, failed), act: (d, forGood) => deleteFile(d, c, forGood), label: "Deleting…", done: (trashed) => (trashed ? "trashed" : "deleted") },
      (q) => shown.push(q),
    );
    const yes = async () => {
      shown.at(-1)!.run();
      await vi.advanceTimersByTimeAsync(10);
    };
    return { g, shown, yes };
  }
  const ran = () => app.calls.filter((c) => c.fn === "run").map((c) => [c.args[0], ...(c.args[1] as string[])].join(" "));

  it("goes to the trash on yes, and says so", async () => {
    const { shown, yes } = await ask();
    expect(ran()).toEqual([]);
    await yes();
    expect(ran()).toEqual(["fs.trash /r/src/a.ts"]);
    expect(shown).toHaveLength(1);
    expect(app.notices).toEqual(["trashed"]);
  });

  it("a trash that fails brings the question again, and yes then does it for good", async () => {
    app.answers["run fs.trash"] = fail("no trash on this drive");
    const { g, shown, yes } = await ask();
    await yes();
    expect(shown.map((q) => q.title)).toEqual(["Move src/a.ts to the trash?", "Delete src/a.ts permanently?"]);
    expect(shown[1].text).toMatch(/^No trash on this drive\. /);
    expect(g.problem()).toBeUndefined();
    await yes();
    expect(ran()).toEqual(["fs.trash /r/src/a.ts", "fs.remove /r/src/a.ts"]);
    expect(app.notices).toEqual(["deleted"]);
  });

  it("a refusal shows before any question", async () => {
    app.answers["list /r/src/a.ts"] = [];
    const { g, shown } = await ask();
    expect(shown).toEqual([]);
    expect(g.problem()).toMatchObject({ why: "src/a.ts is a folder on disk." });
  });

  it("a folder change between the question and yes never acts in the new folder", async () => {
    // The host refuses the trash outside the folder in front.
    app.answers["run fs.trash"] = refuse("/r is not the session's folder", "Focus it.");
    const { shown, yes } = await ask();
    r.appState.set({ cwd: "/s" });
    await yes();
    expect(ran()).toEqual(["fs.trash /r/src/a.ts"]);
    expect(shown).toHaveLength(1);
  });
});
