import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { parsePorcelain } from "../views/files";
import { inIgnoredFolder, paced, STATUS_EVERY } from "../views/treewatch";

describe("the tree's git status during a build (audit P3)", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("reads at most once a second while changes keep coming, and always reads the last one", () => {
    const run = vi.fn();
    const p = paced(run);
    p.poke();
    vi.advanceTimersByTime(0);
    expect(run).toHaveBeenCalledTimes(1);
    // A change every 200 ms for 5 s: one read a second, not one a change.
    for (let t = 0; t < 5000; t += 200) {
      p.poke();
      vi.advanceTimersByTime(200);
    }
    expect(run.mock.calls.length).toBeLessThanOrEqual(6);
    expect(run.mock.calls.length).toBeGreaterThanOrEqual(5);
    // The last change waits its turn, then is read.
    const before = run.mock.calls.length;
    p.poke();
    vi.advanceTimersByTime(STATUS_EVERY);
    expect(run).toHaveBeenCalledTimes(before + 1);
    // Gone: a read that waits is dropped.
    p.poke();
    p.stop();
    vi.advanceTimersByTime(STATUS_EVERY * 2);
    expect(run).toHaveBeenCalledTimes(before + 1);
  });

  it("knows a change inside a folder shown as ignored, and nothing else", () => {
    const s = parsePorcelain("!! target/\0!! web/node_modules/\0 M src/a.ts\0!! .env\0");
    expect(inIgnoredFolder("C:/p/target/debug/x.o", "C:/p", s)).toBe(true);
    expect(inIgnoredFolder("C:\\p\\web\\node_modules\\a\\b.js", "C:\\p", s)).toBe(true);
    expect(inIgnoredFolder("C:/p/src/a.ts", "C:/p", s)).toBe(false);
    // The ignored folder itself, a sibling named alike, an ignored file: each may move a mark.
    expect(inIgnoredFolder("C:/p/target", "C:/p", s)).toBe(false);
    expect(inIgnoredFolder("C:/p/targets/x", "C:/p", s)).toBe(false);
    expect(inIgnoredFolder("C:/p/.env", "C:/p", s)).toBe(false);
  });
});
