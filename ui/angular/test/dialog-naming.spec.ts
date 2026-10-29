import { describe, expect, it } from "vitest";

import { outerDialog } from "../src/lib/containers/dialog-shell.component";

describe("outerDialog", () => {
  it("is null when nothing around the shell is a dialog (KjDialogService): the panel carries the role", () => {
    const wrapper = document.createElement("kj-overlay-wrapper");
    const host = document.createElement("orr-dialog-shell");
    wrapper.appendChild(host);
    document.body.appendChild(wrapper);
    expect(outerDialog(host, "t1")).toBeNull();
    expect(wrapper.hasAttribute("aria-labelledby")).toBe(false);
    wrapper.remove();
  });

  it("names an outer dialog that has no name, and keeps one that has", () => {
    const outer = document.createElement("app-modal");
    outer.setAttribute("role", "dialog");
    const host = document.createElement("orr-dialog-shell");
    outer.appendChild(host);
    expect(outerDialog(host, "t2")).toBe(outer);
    expect(outer.getAttribute("aria-labelledby")).toBe("t2");

    const named = document.createElement("app-modal");
    named.setAttribute("role", "dialog");
    named.setAttribute("aria-label", "Spawn agent");
    const inner = document.createElement("orr-dialog-shell");
    named.appendChild(inner);
    expect(outerDialog(inner, "t3")).toBe(named);
    expect(named.hasAttribute("aria-labelledby")).toBe(false);
  });
});
