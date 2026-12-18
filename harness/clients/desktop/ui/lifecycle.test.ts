// A session's lifecycle rules under node, no dependency: `node --test harness/clients/desktop/ui/lifecycle.test.ts`
// (node 22.18+ strips the types). The rules are `spawn.ts`'s (`lifecycle.ts` needs the shell's modules).
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { continueArgs, runOf, strongest } from "./spawn.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};

test("Lifecycle: a terminal's state as a session's", () => {
  eq(runOf("working"), "working", "working");
  eq(runOf("needs-you"), "needs-you", "needs you");
  eq(runOf("done"), "running", "done is running");
  eq(runOf("running"), "running", "running");
});

test("Lifecycle: a folder's strongest state", () => {
  eq(strongest([]), "stopped", "an empty folder");
  eq(strongest(["running", "stopped"]), "running", "running over stopped");
  eq(strongest(["working", "needs-you", "running"]), "needs-you", "needs you first");
  eq(strongest(["running", "working"]), "working", "working over running");
});

test("Lifecycle: Continue's arguments", () => {
  eq(continueArgs(["--continue"], ["--resume", "{session}"], undefined), ["--continue"], "continue");
  eq(continueArgs(["--continue"], ["--resume", "{session}"], "abc"), ["--resume", "abc"], "resume with the session id");
  eq(continueArgs(undefined, ["--resume", "{session}"], undefined), [], "no continue");
  eq(continueArgs(["resume", "--last"], undefined, "abc"), ["resume", "--last"], "no resume template");
});
