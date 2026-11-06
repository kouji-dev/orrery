/**
 * Plan 49 in the chat (harness decision 0101, board ADE-18 §07): the marker,
 * `/context` and `/skills`, drawn from the props the host sends the terminal
 * clients; every state is a word.
 */

import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { UiDoc } from "@getorrery/protocol";

import { OrreryUiNodeComponent } from "../src/lib/ui-node.component";

function draw(el: string, props: Record<string, unknown>, open = false): { text: string; host: HTMLElement; folds: () => number } {
  const doc = { root: "root", nodes: { root: { type: "element", el, props } } } as unknown as UiDoc;
  const fixture = TestBed.createComponent(OrreryUiNodeComponent);
  fixture.componentRef.setInput("doc", doc);
  fixture.componentRef.setInput("id", "root");
  fixture.componentRef.setInput("open", open);
  let folded = 0;
  fixture.componentInstance.fold.subscribe(() => (folded += 1));
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  return { text: host.textContent ?? "", host, folds: () => folded };
}

afterEach(() => TestBed.resetTestingModule());

describe("plan 49 in the chat", () => {
  it("the marker names who did it, with the focus under it, and folds its summary", () => {
    const props = { who: "by you", stats: "14 turns · 118k → 2.1k tok", summary: "the summary", lines: [{ label: "focus", text: "keep the retry" }] };
    const shut = draw("compact", props);
    expect(shut.text).toContain("history summarized · by you · 14 turns · 118k → 2.1k tok");
    expect(shut.text).toContain("focus");
    expect(shut.text).not.toContain("the summary");
    shut.host.querySelector<HTMLButtonElement>(".mfold")!.click();
    expect(shut.folds()).toBe(1);
    expect(draw("compact", props, true).text).toContain("the summary");
  });

  it("a failed marker says who failed and what to do", () => {
    const failed = draw("compact", { state: "failed", who: "my-summariser failed", note: "History is unchanged." });
    expect(failed.text).toContain("✗ my-summariser failed");
    expect(failed.text).toContain("History is unchanged.");
    expect(draw("compact", { state: "failed", note: "n" }).text).toContain("✗ compaction failed");
  });

  it("/context names every part with its size, then the details", () => {
    const { text } = draw("context", {
      title: "sonnet · 40% of 200k",
      total: "80k / 200k",
      parts: [{ label: "results", letter: "r", class: "d", k: 52.2 }],
      details: [{ label: "cleared", text: "12 results · 34k freed" }],
    });
    expect(text).toContain("results");
    expect(text).toContain("52.2k");
    expect(text).toContain("12 results · 34k freed");
  });

  it("/skills says what the model has of each in words, and its note", () => {
    const { text, host } = draw("skills", { items: [{ name: "pdf", version: "", state: "name only" }], note: "index 0.5k of 2k" });
    expect(host.querySelector(".tier2")).toBeNull();
    expect(text).toContain("name only");
    expect(text).toContain("index 0.5k of 2k");
    expect(draw("skills", { items: [] }).text).toContain("no skills installed");
  });
});
