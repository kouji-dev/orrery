import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import type { AnimDef } from "@getorrery/protocol";

const here = dirname(fileURLToPath(import.meta.url));

/** The mark's checked-in definition: the real thing, not a toy. */
export const mark: AnimDef = JSON.parse(
  readFileSync(join(here, "../../../core/crates/orrery-client-host/assets/orrery.anim.json"), "utf8"),
);

/** A toy that is not the mark: a dot orbiting a ring, two frames. */
export const toy: AnimDef = {
  id: "toy",
  viewBox: [0, 0, 100, 100],
  template:
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="none" stroke="{{ring}}" stroke-width="{{sw}}"/><circle cx="{{x}}" cy="{{y}}" r="8" fill="#22d3ee"/></svg>',
  slots: ["x", "y"],
  sizes: [{ below: 30, statics: { sw: "12" } }, { statics: { sw: "4" } }],
  themes: {
    graphite: { statics: { ring: "#888888" }, frames: { spin: [["90", "50"], ["50", "90"]] } },
    paper: { statics: { ring: "#222222" }, frames: { spin: [["90", "50"], ["50", "90"]] } },
  },
  states: { spin: { fps: 2, frames: 2, loop: true } },
  pixel: {
    size: 4,
    themes: {
      graphite: {
        spin: { fps: 2, palette: ["#ff0000", "#00ff00"], frames: [["a..b", "....", "....", "b..a"], ["....", ".ab.", ".ba.", "...."]] },
      },
    },
  },
  glyphs: { spin: { ms: 100, frames: ["-", "\\", "|", "/"] } },
};
