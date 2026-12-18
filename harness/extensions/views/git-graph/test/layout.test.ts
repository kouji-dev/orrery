// `[extensions.git-graph] diff` (audit B15): read, picked, saved, a refusal said.
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, type Double } from "@getorrery/app/testing";
import { diffLayout, layoutOf } from "../views/layout";

const k = vi.hoisted(() => {
  function signal<T>(v: T) {
    const read = () => v;
    read.set = (next: T) => void (v = next);
    return read;
  }
  return { signal, saveSetting: vi.fn(async (_key: string, _value: string): Promise<{ ok: true } | { ok: false; why: string }> => ({ ok: true })) };
});
vi.mock("@getorrery/app/ui", () => ({ signal: k.signal, saveSetting: k.saveSetting }));

describe("[extensions.git-graph] diff", () => {
  let app: Double | undefined;
  afterEach(() => {
    app?.uninstall();
    k.saveSetting.mockClear();
  });

  it("is unified unless it says split", () => {
    expect(layoutOf({})).toBe("unified");
    expect(layoutOf({ diff: "split" })).toBe("split");
    expect(layoutOf({ diff: "wide" })).toBe("unified");
  });

  it("is read from the settings, and a pick shows at once and is saved once", () => {
    app = createDouble({ state: { settings: { diff: "split" } } }).install();
    const l = diffLayout();
    expect(l.form()).toBe("split");
    l.pick("unified");
    expect(l.form()).toBe("unified");
    expect(k.saveSetting).toHaveBeenCalledWith("diff", "unified");
    l.pick("unified");
    expect(k.saveSetting).toHaveBeenCalledTimes(1);
  });

  it("says a refused save, the pick holding for the run", async () => {
    app = createDouble().install();
    k.saveSetting.mockResolvedValueOnce({ ok: false, why: "config.toml could not be written. Try again" });
    const l = diffLayout();
    l.pick("split");
    await new Promise((r) => setTimeout(r, 0));
    expect(l.form()).toBe("split");
    expect(app.notices.join(" ")).toMatch(/Side by side holds until Git graph closes, but was not saved/);
  });
});
