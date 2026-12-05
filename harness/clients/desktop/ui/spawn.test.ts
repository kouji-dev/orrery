// New agent's git logic under node, no dependency: `node --test harness/clients/desktop/ui/spawn.test.ts` (node 22.18+
// strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { selfCheck } from "./spawn.ts";

test("New agent: branch names, worktree folder, git argv, refusals, the command line", () => selfCheck());
