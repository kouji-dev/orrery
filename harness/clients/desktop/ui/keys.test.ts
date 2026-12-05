// The presets and the choice of a chord under node, no dependency: `node --test harness/clients/desktop/ui/keys.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { selfCheck } from "./keys.ts";

test("Keys: presets, binds over them, chords from key events", () => selfCheck());
