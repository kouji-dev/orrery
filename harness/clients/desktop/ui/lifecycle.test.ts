// A session's lifecycle rules under node, no dependency: `node --test harness/clients/desktop/ui/lifecycle.test.ts`
// (node 22.18+ strips the types). The rules are `spawn.ts`'s (`lifecycle.ts` needs the shell's modules).
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { lifecycleCheck } from "./spawn.ts";

test("Lifecycle: a terminal's state as a session's, a folder's strongest, Continue's arguments", () => lifecycleCheck());
