import { describe, expect, it } from "vitest";

import { looksLikeId } from "../src/lib/chat.component";

describe("looksLikeId", () => {
  it("is a session id or an address, never an agent's name", () => {
    expect(looksLikeId("01a142c6-65bb-7ec3-9eaa-f6af30b00f0a")).toBe(true);
    expect(looksLikeId("m-1/01a142c6-65bb-7ec3-9eaa-f6af30b00f0a")).toBe(true);
    expect(looksLikeId("main")).toBe(false);
    expect(looksLikeId("default")).toBe(false);
  });
});
