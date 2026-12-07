// The layout's pure moves under node, no dependency: `node --test harness/clients/desktop/ui/arrange.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { selfCheck } from "./arrange.ts";

test("Layout: rows, moves, order, hidden, not installed, drop; a session's buttons by `shows`", () => selfCheck());
