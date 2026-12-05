// What a model's tokens cost: Anthropic's first-party API list prices in USD per million tokens, written down on
// PRICES_WRITTEN from Anthropic's published table. A model not listed has no price: its tokens are counted, its cost
// is "unknown", never a guess. Edit this file when the prices move.

export const PRICES_WRITTEN = "2026-12-03";

export interface Rate {
  in: number;
  out: number;
  /** A 5-minute cache write (1.25x input); a 1-hour one is 2x input. */
  cacheWrite: number;
  cacheWrite1h: number;
  cacheRead: number;
}

const rate = (input: number, output: number, cacheRead: number): Rate => ({
  in: input,
  out: output,
  cacheWrite: input * 1.25,
  cacheWrite1h: input * 2,
  cacheRead,
});

/** By model id; a dated id (`claude-haiku-4-5-20251001`) is looked up without its date. */
export const PRICES: Record<string, Rate & { above100k?: Rate }> = {
  "claude-fable-5-2": rate(8, 40, 0.2),
  "claude-mythos-5-2": rate(8, 40, 0.2),
  "claude-fable-5-1": rate(10, 50, 0.25),
  "claude-mythos-5-1": rate(10, 50, 0.25),
  "claude-fable-5": rate(10, 50, 1),
  "claude-mythos-5": rate(10, 50, 1),
  "claude-opus-5-5": rate(4, 20, 0.2),
  "claude-opus-5": rate(5, 25, 0.5),
  "claude-opus-4-8": rate(5, 25, 0.5),
  "claude-opus-4-7": rate(5, 25, 0.5),
  "claude-opus-4-6": rate(5, 25, 0.5),
  "claude-sonnet-5-5": rate(2, 10, 0.1),
  "claude-sonnet-5": rate(2, 10, 0.2),
  "claude-sonnet-4-6": rate(3, 15, 0.3),
  // Haiku 5.5 is priced by the prompt's size: above 100K tokens the second rate applies.
  "claude-haiku-5-5": { ...rate(0.1, 0.5, 0.01), above100k: rate(0.5, 2.5, 0.05) },
  "claude-haiku-4-5": rate(1, 5, 0.1),
};

/** The price of a model id, or undefined when this table does not know it. */
export function priceOf(model: string): (Rate & { above100k?: Rate }) | undefined {
  return PRICES[model] ?? PRICES[model.replace(/-\d{8}$/, "")];
}
