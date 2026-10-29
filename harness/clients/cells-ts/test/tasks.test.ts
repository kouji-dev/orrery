/** The background tasks (decision 0027): the `/tasks` list and the footer's count — as `el/agent.rs` tests them. */

import { describe, expect, it } from "vitest";

import { type Item, type Line, len, plain } from "../src/cells";
import { footerLines, indicatorMark } from "../src/el/chrome";
import { type TasksView, stopMark, tasks } from "../src/el/agent";
import { render } from "../src/el/mod";
import { withCursor } from "../src/from";

const two: TasksView = {
  items: [
    { id: "t1", kind: "agent", label: "sub-1 · count the crates", state: "running", age: "12s" },
    { id: "t2", kind: "process", label: "pnpm dev", state: "running", age: "3m", port: 5173 },
    { id: "t3", kind: "agent", label: "sub-2 · read the tests", state: "stopped", age: "40s" },
  ],
  cursor: 1,
};

function lines(items: Item[]): Line[] {
  return items.flatMap((i) => (i.k === "line" ? [i.line] : []));
}

function rows(p: TasksView, w: number, m: boolean): Line[] {
  return lines(tasks(p, w, m));
}

describe("the tasks list", () => {
  it("shows what each task is, and a stop on the running ones", () => {
    const r = rows(two, 80, false);
    const text = r.map(plain);
    expect(text[0]).toContain("Tasks 3");
    expect(text[0]).toContain("esc close");
    expect(text[1]).toContain("agent");
    expect(text[1]).toContain("sub-1 · count the crates");
    expect(text[1].trimEnd().endsWith("✕")).toBe(true);
    expect(text[2].startsWith("❯ ")).toBe(true);
    expect(text[2]).toContain(":5173");
    expect(text[2]).toContain("3m");
    expect(text[3]).not.toContain("✕");
    expect(stopMark(r[2])?.[1]).toBe("t2");
    const [col] = stopMark(r[1]) ?? [-1];
    expect(Array.from(text[1])[col]).toBe("✕");
    expect(stopMark(r[3])).toBeNull();
  });

  it("says the state in words in mono, and cuts the label at 40 columns", () => {
    const mono = rows(two, 80, true).map(plain);
    expect(mono[1]).toContain("[running]");
    expect(mono[3]).toContain("[stopped]");
    const narrow = rows(two, 40, false);
    for (const l of narrow) expect(len(l)).toBeLessThanOrEqual(40);
    const text = narrow.map(plain);
    expect(text[1]).toContain("…");
    expect(text[1].trimEnd().endsWith("✕")).toBe(true);
    expect(text[2]).toContain("proc");
    expect(text[2]).toContain(":5173");
  });

  it("says no tasks running when empty", () => {
    const text = rows({ items: [] }, 60, false).map(plain);
    expect(text[0]).toContain("Tasks 0");
    expect(text[1].trim()).toBe("no tasks running");
  });

  it("is drawn by id, with the client's cursor put in as `cursor`", () => {
    expect(withCursor("tasks", { items: [] }, "2")).toEqual({ items: [], cursor: 2 });
    const r = lines(render("tasks", withCursor("tasks", { ...two, cursor: null }, "0"), 80, false)).map(plain);
    expect(r[1].startsWith("❯ ")).toBe(true);
  });

  it("is gone from the agents panel's place: `agents` is no element", () => {
    expect(() => render("agents", { items: [] }, 80, false)).toThrow();
  });
});

describe("the footer's count", () => {
  const f = (n: number | null, w: number, agents: number | null = null, indicator = false, m = false) =>
    footerLines({ model: "claude-sonnet-4-5-long-name", tokens: "1.2k", cost: "$0.01", tasks: n, agents, indicator }, w, m)
      .map(plain)
      .join("\n");

  it("counts the running tasks by kind, hidden at 0, and shortens at 40 columns", () => {
    expect(f(2, 80)).toContain("2 background tasks");
    expect(f(1, 80)).toContain("1 background task ");
    expect(f(0, 80)).not.toContain("task");
    expect(f(null, 80)).not.toContain("task");
    expect(f(2, 40)).toContain("2bg");
    expect(f(1, 100, 2)).toContain("2 agents · 1 background task");
    expect(f(null, 100, 1)).toContain("1 agent ");
    expect(f(1, 40, 2)).toContain("2a · 1bg");
  });

  it("draws the focused indicator inverse, or with › in mono, and marks it for a click", () => {
    const row = footerLines({ model: "m", tasks: 1, agents: 2, indicator: true }, 100, false)[0]!;
    expect(row.some((s) => s.k === "t" && s.text.startsWith("2 agents") && s.cls === "inv")).toBe(true);
    expect(f(1, 100, 2, true, true)).toContain("› 2 agents · 1 background task");
    const [col, w] = indicatorMark(row) ?? [-1, -1];
    expect([...plain(row)].slice(col, col + w).join("")).toBe("2 agents · 1 background task");
  });
});
