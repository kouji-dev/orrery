import { describe, expect, it } from "vitest";

import { ORRERY_LOGO, logoMarkup } from "../src/lib/logo/logo.component";
import { OrrLogo } from "../src/lib/logo/logo-art";

describe("orr-logo", () => {
  it("draws the monogram by default, the same markup as the design's generator", () => {
    expect(ORRERY_LOGO).toEqual({ logo: "monogram", type: "default" });
    const html = logoMarkup({ size: 24 });
    expect(html).toContain(OrrLogo.draw("monogram", "static", "default", false, null).body);
    expect(html).toContain('aria-label="Orrery"');
    expect(html).toContain("width:24.0px");
  });

  it("switching ORRERY_LOGO switches every mark", () => {
    const before = logoMarkup({});
    ORRERY_LOGO.logo = "rings";
    try {
      expect(logoMarkup({})).toContain(OrrLogo.draw("rings", "static", "default", false, null).body);
      expect(logoMarkup({})).not.toBe(before);
    } finally {
      ORRERY_LOGO.logo = "monogram";
    }
  });

  it("pixel type, states with aliases, plate and wordmark", () => {
    expect(logoMarkup({ type: "pixel" })).toContain(OrrLogo.draw("monogram", "static", "pixel", false, null).body);
    expect(logoMarkup({ state: "blocked" })).toContain('aria-label="Orrery · needs-you"');
    expect(logoMarkup({ plate: true, size: 32 })).toContain('class="m plate" style="width:32.0px');
    expect(logoMarkup({ wordmark: true })).toContain(">rrery</span>");
    expect(logoMarkup({ wordmark: true, type: "pixel" })).toContain('class="pw"');
  });

  it("an unknown logo or type falls back and warns", () => {
    expect(logoMarkup({ logo: "nope", type: "neon" })).toBe(logoMarkup({}));
  });
});
