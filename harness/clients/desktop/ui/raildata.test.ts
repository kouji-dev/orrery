// The rail's data with no drawing, under node: `node --test harness/clients/desktop/ui/raildata.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { selfCheck } from "./raildata.ts";

test("Rail: changed lines, elapsed, search, walk, the 15 s poll", () => selfCheck());
