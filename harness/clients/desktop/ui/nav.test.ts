// Back / Forward and next-waiting under node, no dependency: `node --test harness/clients/desktop/ui/nav.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { selfCheckNav } from "./nav.ts";

test("Nav: history kept, capped, closed entries skipped; the next session that waits", () => selfCheckNav());
