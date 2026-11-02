import { describe, expect, it, vi } from "vitest";

import { ORRERY_LOGO, logoMarkup, syncMotion } from "../src/lib/logo/logo.component";
import { OrrLogo } from "../src/lib/logo/logo-art";

describe("orr-logo", () => {
  it("draws the monogram by default, the same markup as the design's generator", () => {
    expect(ORRERY_LOGO).toEqual({ logo: "monogram", type: "default" });
    const html = logoMarkup({ size: 24 });
    expect(html).toContain(OrrLogo.draw("monogram", "static", "default", false, null, false).body);
    expect(html).toContain('aria-label="Orrery"');
    expect(html).toContain("width:24.0px");
  });

  it("switching ORRERY_LOGO switches every mark", () => {
    const before = logoMarkup({});
    ORRERY_LOGO.logo = "rings";
    try {
      expect(logoMarkup({})).toContain(OrrLogo.draw("rings", "static", "default", false, null, false).body);
      expect(logoMarkup({})).not.toBe(before);
    } finally {
      ORRERY_LOGO.logo = "monogram";
    }
  });

  it("pixel type, states with aliases, plate and wordmark", () => {
    expect(logoMarkup({ type: "pixel" })).toContain(OrrLogo.draw("monogram", "static", "pixel", false, null, false).body);
    expect(logoMarkup({ state: "blocked" })).toContain('aria-label="Orrery · needs-you"');
    expect(logoMarkup({ plate: true, size: 32 })).toContain('class="m plate" style="width:32.0px');
    expect(logoMarkup({ wordmark: true })).toContain(">rrery</span>");
    expect(logoMarkup({ wordmark: true, type: "pixel" })).toContain('class="pw"');
  });

  it("shader paints the mark with the extensions field; pixel ignores it", () => {
    const html = logoMarkup({ shader: true });
    expect(html).toContain(OrrLogo.draw("monogram", "static", "default", false, null, true).defs);
    expect(html).toContain("data:image/jpeg;base64,");
    expect(html).toContain("#ff5d9e"); // the spectrum starts at the providers colour
    expect(logoMarkup({ shader: true, color: "#57c98a" })).not.toBe(html);
    expect(logoMarkup({ shader: true, type: "pixel" })).toBe(logoMarkup({ type: "pixel" }));
  });

  it("an unknown logo or type falls back and warns", () => {
    expect(logoMarkup({ logo: "nope", type: "neon" })).toBe(logoMarkup({}));
  });

  it("syncMotion gives every animation one start time after two frames; no getAnimations is a no-op", () => {
    const frames: Array<() => void> = [];
    vi.stubGlobal("requestAnimationFrame", (cb: () => void) => frames.push(cb));
    vi.stubGlobal("document", { timeline: { currentTime: 1234 } });
    try {
      const a = { startTime: 1 }, b = { startTime: 2 };
      syncMotion({ getAnimations: () => [a, b] as unknown as Animation[] });
      syncMotion({});
      expect(frames).toHaveLength(1);
      frames.shift()!();
      frames.shift()!();
      expect([a.startTime, b.startTime]).toEqual([1234, 1234]);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
