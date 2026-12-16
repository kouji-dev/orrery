// The sidebar's sections with no drawing, under node: `node --test harness/clients/desktop/ui/sidebardata.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { selfCheck } from "./sidebardata.ts";

test("Sidebar sections: %, px, the three-row floor, the equal cut, folded, none, where each view goes", () => selfCheck());
