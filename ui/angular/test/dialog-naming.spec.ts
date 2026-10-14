import { afterEach, describe, expect, it, vi } from "vitest";

import { nameThePanel } from "../src/lib/containers/dialog-shell.component";

describe("nameThePanel", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("names a panel kouji gives its role only after the shell rendered (KjDialogService attach → open)", () => {
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    const panel = document.createElement("div");
    const host = document.createElement("orr-dialog-shell");
    panel.appendChild(host);
    document.body.appendChild(panel);

    nameThePanel(host, "t1");
    expect(panel.hasAttribute("aria-labelledby")).toBe(false);
    panel.setAttribute("role", "dialog");
    frames.shift()!(0);
    expect(panel.getAttribute("aria-labelledby")).toBe("t1");
    expect(frames).toHaveLength(0);
    panel.remove();
  });

  it("keeps a name the panel already has, and stops when the shell leaves the page", () => {
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    const panel = document.createElement("div");
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", "Own");
    const host = document.createElement("orr-dialog-shell");
    panel.appendChild(host);
    document.body.appendChild(panel);
    nameThePanel(host, "t2");
    expect(panel.getAttribute("aria-labelledby")).toBeNull();

    const loose = document.createElement("orr-dialog-shell");
    nameThePanel(loose, "t3");
    expect(frames).toHaveLength(0);
    panel.remove();
  });
});
