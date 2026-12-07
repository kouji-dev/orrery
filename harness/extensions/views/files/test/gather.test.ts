import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { gather } from "../views/files";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it("a burst of watch events is one flush, with each key once", () => {
  const seen: string[][] = [];
  const g = gather(300, (k) => seen.push(k));
  for (let i = 0; i < 500; i++) g.add(i % 2 ? "C:/Users/me" : "");
  expect(seen).toEqual([]);
  vi.advanceTimersByTime(300);
  expect(seen).toEqual([["", "C:/Users/me"]]);
  // The next event opens a new window; stop drops what waits.
  g.add("C:/Users/me/src");
  g.stop();
  vi.advanceTimersByTime(1000);
  expect(seen.length).toBe(1);
});
