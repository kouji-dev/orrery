import { afterEach, describe, expect, it, vi } from "vitest";
import { FOLLOW_DELAY, followed, GIT_REFS, live, SETTLE_MS, sessionLabel, type Agent } from "../src/index";
import { createDouble, execOk, type Double } from "../src/testing";

const agent = (id: string, cwd: string): Agent => ({ id, name: id, command: "claude", args: [], cwd, machine: "local", state: "running" });

let app: Double | undefined;
afterEach(() => {
  app?.uninstall();
  app = undefined;
  vi.useRealTimers();
});

describe("live (audit B2)", () => {
  it("reads and watches while shown, reads once a burst after, and does nothing while hidden", async () => {
    vi.useFakeTimers();
    app = createDouble().install();
    const dir = "C:/shop";
    const read = vi.fn(async (d: string) => d);
    const apply = vi.fn();
    const feed = live(() => dir, read, apply);

    feed.sync(dir, false);
    await vi.advanceTimersByTimeAsync(SETTLE_MS);
    expect(read).not.toHaveBeenCalled();
    expect(app.watching()).toEqual([]);

    feed.sync(dir, true);
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY);
    expect(read).toHaveBeenCalledTimes(1);
    expect(app.watching()).toEqual([dir]);
    // The same folder again (another signal re-ran the effect): nothing new.
    feed.sync(dir, true);
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY);
    expect(read).toHaveBeenCalledTimes(1);

    app.change(`${dir}/a.ts`);
    app.change(`${dir}/b.ts`);
    await vi.advanceTimersByTimeAsync(SETTLE_MS);
    expect(read).toHaveBeenCalledTimes(2);

    // Hidden: unwatched, and a change meanwhile reads nothing; shown again: one read.
    feed.sync(dir, false);
    expect(app.watching()).toEqual([]);
    app.change(`${dir}/c.ts`);
    await vi.advanceTimersByTimeAsync(SETTLE_MS);
    expect(read).toHaveBeenCalledTimes(2);
    feed.sync(dir, true);
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY);
    expect(read).toHaveBeenCalledTimes(3);

    feed.stop();
    expect(app.watching()).toEqual([]);
  });

  it("GIT_REFS watches the git folder and wakes on refs, never on objects or edited files", async () => {
    vi.useFakeTimers();
    app = createDouble({ answers: { "exec git rev-parse --path-format=absolute --git-common-dir": execOk("C:/shop/.git\n") } }).install();
    const read = vi.fn(async (d: string) => d);
    const feed = live(() => "C:/shop", read, () => {}, GIT_REFS);
    feed.sync("C:/shop", true);
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY);
    expect(app.watching()).toEqual(["C:/shop/.git"]);
    expect(read).toHaveBeenCalledTimes(1);

    app.change("C:/shop/.git/objects/ab/cdef");
    await vi.advanceTimersByTimeAsync(SETTLE_MS);
    expect(read).toHaveBeenCalledTimes(1);

    app.change("C:/shop/.git/refs/heads/main");
    await vi.advanceTimersByTimeAsync(SETTLE_MS);
    expect(read).toHaveBeenCalledTimes(2);

    app.change("C:/shop/.git/worktrees/fix-login/HEAD");
    await vi.advanceTimersByTimeAsync(SETTLE_MS);
    expect(read).toHaveBeenCalledTimes(3);

    // The node lost changes and names the watched folder: always read again.
    app.change("C:/shop/.git");
    await vi.advanceTimersByTimeAsync(SETTLE_MS);
    expect(read).toHaveBeenCalledTimes(4);
    feed.stop();
  });

  it("GIT_REFS outside a repository watches nothing", async () => {
    vi.useFakeTimers();
    app = createDouble({ answers: { "exec git rev-parse --path-format=absolute --git-common-dir": execOk("", 128, "fatal: not a git repository") } }).install();
    const feed = live(() => "C:/home", async () => 1, () => {}, GIT_REFS);
    feed.sync("C:/home", true);
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY);
    expect(app.watching()).toEqual([]);
    feed.stop();
  });
});

describe("followed and sessionLabel (audit B1)", () => {
  it("names the focused agent, and keeps the last one when focus leaves agents", () => {
    app = createDouble({ state: { agents: [agent("a", "C:/a"), agent("b", "C:/b")], focused: agent("b", "C:/b") } }).install();
    expect(sessionLabel()).toBe("b · C:/b");
    app.setState({ focused: undefined });
    expect(followed()?.id).toBe("b");
    expect(sessionLabel(agent("a", "C:/a"))).toBe("a · C:/a");
  });
});
