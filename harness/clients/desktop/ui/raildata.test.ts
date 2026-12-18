// The rail's data with no drawing, under node: `node --test harness/clients/desktop/ui/raildata.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { mock, test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { dropFolder, keep, matches, short, step, ticker, type Row, type Spot } from "./raildata.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};

test("Rail: a session's directory against home", () => {
  eq([short(undefined, "C:/Users/me"), short("C:\\Users\\me", "C:/Users/me"), short("c:/users/me/code/pay", "C:\\Users\\me\\"), short("D:/x/", "C:/Users/me"), short("C:/Users/mex", "C:/Users/me")], ["~", "~", "~/code/pay", "D:/x", "C:/Users/mex"], "short");
});

test("Rail: the filter matches and the j / k walk", () => {
  eq([matches("", "a"), matches("API", "fix", "api-svc"), matches("zz", "a", undefined)], [true, true, false], "matches");
  eq([step(["a", "b", "c"], "a", 1), step(["a", "b", "c"], "c", 1), step(["a", "b"], "a", -1), step(["a", "b"], null, 1), step(["a", "b"], "x", -1), step([], "a", 1)], ["b", "c", "a", "a", "b", null], "step");
});

test("Rail: the folders the filter keeps", () => {
  const F = [{ name: "pay" }, { name: "infra" }, { name: "empty" }];
  const S: Row[] = [{ name: "api", folder: "pay" }, { name: "lost", folder: "gone" }, { name: "tf", folder: "infra" }];
  eq([keep(F, S, ""), keep(F, S, "tf"), keep(F, S, "lost"), keep(F, S, "emp"), keep(F, S, "zz")], [["pay", "infra", "empty"], ["infra"], ["pay"], ["empty"], []], "keep: a session's name, a gone folder's session in the first");
});

test("Rail: where a folder drag lands", () => {
  const spots: Spot[] = [{ name: "pay", y: 0, h: 20 }, { name: "infra", y: 20, h: 20 }, { name: "empty", y: 40, h: 20 }];
  eq([dropFolder(spots, 45, "pay"), dropFolder(spots, 55, "pay"), dropFolder(spots, 5, "empty"), dropFolder(spots, 5, "pay"), dropFolder(spots, 500, "pay"), dropFolder(spots, 25, "empty")], ["empty", null, "pay", undefined, undefined, "infra"], "dropFolder");
});

test("Rail: one ticker for the rail's and the strip's marks, stopped while the window is hidden", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    // node's mock runs a timer armed inside a tick only at a later tick: advance in the ticker's own steps.
    const pass = (ms: number) => {
      for (let t = 0; t < ms; t += 100) mock.timers.tick(100);
    };
    let steps = 0;
    const follow = ticker(() => steps++);
    follow("rail", true, true);
    follow("strip", true, true);
    pass(300);
    eq(steps, 3, "two callers working: one timer, a step every 100 ms");
    follow("rail", false, true);
    pass(100);
    eq(steps, 4, "one still working: it keeps stepping");
    follow("strip", true, false);
    pass(1000);
    eq(steps, 4, "the window hidden (or motion off): no step, no timer");
    follow("strip", true, true);
    pass(200);
    eq(steps, 6, "shown again: it resumes");
    follow("strip", false, true);
    pass(1000);
    eq(steps, 6, "none working: stopped");
  } finally {
    mock.timers.reset();
  }
});
