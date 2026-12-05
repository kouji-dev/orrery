// What's new's notes parser under node, no dependency: `node --test harness/clients/desktop/ui/screens/notes.test.ts`.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { selfCheck } from "./notes.ts";

test("What's new: paragraphs, headings, bullets, plain text", () => selfCheck());
