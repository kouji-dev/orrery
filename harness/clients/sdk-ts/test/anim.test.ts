import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { ANIM, OUT_OF_ORDER, SurfaceStore, parseAnim, type Frame } from "../src/index";

const asset = join(
  dirname(fileURLToPath(import.meta.url)),
  "../../../core/crates/orrery-client-host/assets/orrery.anim.json",
);
const orrery = (): Record<string, any> => JSON.parse(readFileSync(asset, "utf8"));

describe("animation definitions (decision 0043)", () => {
  it("the name is orrery.ui.anim and seq 0 is outside the order", () => {
    expect(ANIM).toBe("orrery.ui.anim");
    expect(OUT_OF_ORDER).toBe(0);
  });

  it("parses the checked-in orrery definition", () => {
    const def = parseAnim(orrery());
    expect(def.id).toBe("orrery");
    expect(Object.keys(def.states).sort()).toEqual([
      "done", "error", "executing", "idle", "loading", "static", "thinking", "waiting",
    ]);
    expect(def.states.static!.frames).toBe(1);
    expect(def.states.done!.loop).toBe(false);
    expect(Object.keys(def.pixel!.themes)).toEqual(["graphite", "paper"]);
  });

  it("fails loudly, naming the field", () => {
    const short = orrery();
    short.themes.paper.frames.idle.pop();
    expect(() => parseAnim(short)).toThrow(/themes\.paper\.frames\.idle.*states\.idle\.frames/);
    const typo = orrery();
    typo.template = typo.template.replace("{{orb.transform}}", "{{orb.transfrom}}");
    expect(() => parseAnim(typo)).toThrow(/template.*orb\.transfrom/);
    expect(() => parseAnim({ id: "x" })).toThrow(/viewBox/);
  });

  it("the store keeps a definition by id and opens no gap for it", () => {
    const store = new SurfaceStore();
    const frame = (seq: number, e: object): Frame => ({ seq, ...e }) as Frame;
    const changes = store.apply(frame(0, { type: "CUSTOM", name: ANIM, value: orrery() }));
    expect(changes).toEqual([{ kind: "anim-changed", id: "orrery" }]);
    store.apply(frame(5, { type: "RUN_STARTED", threadId: "t", runId: "r" }));
    expect(store.state().gaps).toEqual([]);
    expect(store.state().last_seq).toBe(5);
    expect(Object.keys(store.state().anims!)).toEqual(["orrery"]);
  });

  it("a broken definition is ignored with the reason, and kept out", () => {
    const store = new SurfaceStore();
    const ok = store.apply({ seq: 0, type: "CUSTOM", name: ANIM, value: { id: "x" } } as Frame);
    expect(ok[0]).toMatchObject({ kind: "ignored" });
    expect(store.state().anims).toBeUndefined();
  });
});
