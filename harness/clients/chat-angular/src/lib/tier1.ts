/**
 * The Tier 1 set (harness decision 0042): every node and element a client
 * must draw, or be refused at attach. The chat declares all of them, and
 * `test/tier1.spec.ts` checks each is drawn from a fixture — a name added to
 * the decision and missing here fails that spec, not a user's attach.
 */

/** Every Tier 1 node and element, in the decision's order. */
export const TIER1 = [
  "layout",
  "banner",
  "thread",
  "message",
  "input",
  "footer",
  "status",
  "overlay",
  "dock",
  "consent",
  "trust",
  "toast",
  "retry",
  "update",
  "exit",
  "notify",
  "mode",
] as const;

export type Tier1 = (typeof TIER1)[number];

/** The Tier 1 names that arrive as `{ type: "element", el }` nodes; the rest are node types or the store's prompts. */
export const TIER1_ELEMENTS: readonly Tier1[] = ["trust", "toast", "retry", "update", "exit", "notify", "mode"];
