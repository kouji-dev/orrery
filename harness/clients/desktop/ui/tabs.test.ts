// The tabs' and panes' moves under node, no dependency: `node --test harness/clients/desktop/ui/tabs.test.ts` (node
// 22.18+ strips the types). `tabs.ts` makes these moves on its signals; they live in `arrange.ts`, which imports nothing.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { selfCheckDesk, selfCheckTabs } from "./arrange.ts";

test("Tabs: open, beside, split, swap, close, to a new tab, drop, reorder, rename, files, views, follow, saved", () => selfCheckTabs());
test("Desk: what views read, the pane copies, when, moving a pane", () => selfCheckDesk());
