/** The diff: parsing, the line diff, folding, the gutter, syntax over add / del grounds, change keys and comments. */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import {
  type DiffComment,
  type DiffLine,
  OrrDiffComponent,
  changeStarts,
  diffLines,
  fileLines,
  foldBlocks,
  parseUnified,
  stepChange,
} from "../src/public-api";

const UNIFIED = [
  "diff --git a/src/a.ts b/src/a.ts",
  "--- a/src/a.ts",
  "+++ b/src/a.ts",
  "@@ -1,4 +1,5 @@",
  " const a = 1;",
  "-const b = 2;",
  "+const b = 3;",
  "+const c = 4;",
  " export { a };",
  " // end",
].join("\n");

describe("parseUnified", () => {
  it("numbers both sides and takes the file from +++", () => {
    const { lines, file } = parseUnified(UNIFIED);
    expect(file).toBe("src/a.ts");
    expect(lines.map((l) => `${l.t}:${l.a ?? ""}:${l.b ?? ""}`)).toEqual(["hunk::", "ctx:1:1", "del:2:", "add::2", "add::3", "ctx:3:4", "ctx:4:5"]);
  });
});

describe("fileLines / diffLines", () => {
  const before = Array.from({ length: 20 }, (_, i) => `line ${i + 1}`).join("\n");
  const after = before.replace("line 10", "line ten");
  it("whole file: every line, removal before addition", () => {
    const all = fileLines(before, after);
    expect(all).toHaveLength(21);
    expect(all[9]).toEqual({ t: "del", a: 10, text: "line 10" });
    expect(all[10]).toEqual({ t: "add", b: 10, text: "line ten" });
    expect(all[20]).toEqual({ t: "ctx", a: 20, b: 20, text: "line 20" });
  });
  it("hunks: context around the change, opened by its @@ line", () => {
    const h = diffLines(before, after, 3);
    expect(h[0]).toEqual({ t: "hunk", text: "@@ -7,7 +7,7 @@" });
    expect(h).toHaveLength(1 + 3 + 2 + 3);
  });
  it("changeStarts / stepChange: first line of each run, wrapping", () => {
    const lines: DiffLine[] = parseUnified(UNIFIED).lines;
    expect(changeStarts(lines)).toEqual([2]);
    expect(stepChange([2, 9], -1, 1)).toBe(2);
    expect(stepChange([2, 9], 2, 1)).toBe(9);
    expect(stepChange([2, 9], 9, 1)).toBe(2);
    expect(stepChange([2, 9], 2, -1)).toBe(9);
    expect(stepChange([], 0, 1)).toBe(-1);
  });
  it("foldBlocks folds a long unchanged run unless whole or opened", () => {
    const all = fileLines(before, after);
    const blocks = foldBlocks(all, 3);
    expect(blocks[0]).toEqual({ fold: 0, n: 6 });
    expect(blocks.at(-1)).toEqual({ fold: 11, n: 7 });
    expect(foldBlocks(all, 3, new Set([0])).filter((b) => "fold" in b)).toHaveLength(1);
    expect(foldBlocks(all, 3, new Set(), true)).toHaveLength(21);
  });
});

@Component({
  standalone: true,
  imports: [OrrDiffComponent],
  template: `<orr-diff [text]="text()" [lines]="lines()" [whole]="whole()" [commentable]="commentable()" [nonum]="nonum()" [(current)]="current" (comment)="comments.push($event)" />`,
})
class Host {
  readonly nonum = signal(false);
  readonly text = signal(UNIFIED);
  readonly lines = signal<DiffLine[] | null>(null);
  readonly whole = signal(false);
  readonly commentable = signal(false);
  readonly current = signal(-1);
  readonly comments: DiffComment[] = [];
}

function mount(set?: (h: Host) => void) {
  const fixture = TestBed.createComponent(Host);
  set?.(fixture.componentInstance);
  fixture.detectChanges();
  const el = (fixture.nativeElement as HTMLElement).querySelector("orr-diff") as HTMLElement;
  return { fixture, el, host: fixture.componentInstance };
}

const press = (el: HTMLElement, key: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));

afterEach(() => TestBed.resetTestingModule());

describe("orr-diff", () => {
  it("opens on its first change: that line scrolls into view", async () => {
    const seen: string[] = [];
    const before = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = function (this: Element) {
      seen.push(this.getAttribute("data-i") ?? "");
    };
    try {
      mount();
      await Promise.resolve();
      expect(seen[0]).toBe("2");
    } finally {
      Element.prototype.scrollIntoView = before;
    }
  });

  it("gutter: old and new numbers as plain columns, sign, file head with counts", () => {
    const { el } = mount();
    expect(el.classList).toContain("o-diff");
    expect(el.querySelector(".o-diff__file")!.textContent).toContain("src/a.ts");
    expect(el.querySelector(".o-diff__file .o-addel")!.textContent).toBe("+2−1");
    const nums = (sel: string) => [...el.querySelector(sel)!.querySelectorAll(".o-diff__num")].map((n) => n.textContent);
    expect(nums('[data-i="2"]')).toEqual(["2", ""]);
    expect(nums('[data-i="3"]')).toEqual(["", "2"]);
    expect(nums('[data-i="1"]')).toEqual(["1", "1"]);
    expect(el.querySelector('[data-i="2"]')!.classList).toContain("o-diff__line--del");
    expect(el.querySelector('[data-i="2"] .o-diff__sign')!.textContent).toBe("−");
    expect(el.querySelector(".o-diff__line--hunk .o-diff__text")!.textContent).toBe("@@ -1,4 +1,5 @@");
  });

  it("nonum: no gutters, the sign and the text only", () => {
    const { el } = mount((h) => h.nonum.set(true));
    expect(el.classList).toContain("o-diff--nonum");
    expect(el.querySelector(".o-diff__num")).toBeNull();
    expect(el.querySelector('[data-i="3"] .o-diff__sign')!.textContent).toBe("+");
    expect(el.querySelector('[data-i="3"] .o-diff__text')!.textContent).toBe("const b = 3;");
  });

  it("syntax: tokens as .tk-* spans over the add / del ground", () => {
    const { el } = mount();
    expect(el.classList).toContain("o-diff--syn");
    const add = el.querySelector('[data-i="3"] .o-diff__text')!;
    expect(add.querySelector(".tk-kw")!.textContent).toBe("const");
    expect(add.querySelector(".tk-num")!.textContent).toBe("3");
    expect(add.textContent).toBe("const b = 3;");
  });

  it("n / p walk the changes and mark the whole run current", () => {
    const text = UNIFIED + "\n context 1\n context 2\n context 3\n-old tail\n+new tail";
    const { fixture, el, host } = mount((h) => h.text.set(text));
    press(el, "n");
    fixture.detectChanges();
    expect(host.current()).toBe(2);
    expect([...el.querySelectorAll('[data-current="1"]')].map((x) => x.getAttribute("data-i"))).toEqual(["2", "3", "4"]);
    press(el, "n");
    fixture.detectChanges();
    expect(host.current()).toBe(10);
    press(el, "p");
    fixture.detectChanges();
    expect(host.current()).toBe(2);
  });

  it("whole: no folds; a fold opens on click", () => {
    const before = Array.from({ length: 20 }, (_, i) => `line ${i + 1}`).join("\n");
    const lines = fileLines(before, before.replace("line 10", "line ten"));
    const folded = mount((h) => h.lines.set(lines));
    expect(folded.el.querySelectorAll(".o-diff__fold")).toHaveLength(2);
    (folded.el.querySelector(".o-diff__fold") as HTMLElement).click();
    folded.fixture.detectChanges();
    expect(folded.el.querySelectorAll(".o-diff__fold")).toHaveLength(1);
    TestBed.resetTestingModule();
    const whole = mount((h) => {
      h.lines.set(lines);
      h.whole.set(true);
    });
    expect(whole.el.querySelectorAll(".o-diff__fold")).toHaveLength(0);
    expect(whole.el.querySelectorAll(".o-diff__line")).toHaveLength(21);
  });

  it("comments: a line number opens the box; Add emits path, line, side and text", () => {
    const { fixture, el, host } = mount((h) => h.commentable.set(true));
    const gutter = el.querySelector('[data-i="3"] button.o-diff__num') as HTMLButtonElement;
    expect(gutter.textContent).toBe("2");
    expect(el.querySelector('[data-i="2"] button.o-diff__num')!.textContent).toBe("2");
    gutter.click();
    fixture.detectChanges();
    const box = el.querySelector(".o-diff__comment")!;
    expect(box.querySelector("label")!.textContent).toContain("src/a.ts:L2");
    const ta = box.querySelector("textarea") as HTMLTextAreaElement;
    ta.value = "Use a constant here.";
    ta.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    const diff = fixture.debugElement.query((d) => d.componentInstance instanceof OrrDiffComponent).componentInstance as OrrDiffComponent;
    diff.addComment(3);
    fixture.detectChanges();
    expect(host.comments).toEqual([{ path: "src/a.ts", line: 2, side: "new", text: "Use a constant here.", index: 3, quote: "const b = 3;" }]);
    expect(el.querySelector(".o-diff__comment")).toBeNull();
  });

  it("not commentable: the gutter is text, no buttons", () => {
    const { el } = mount();
    expect(el.querySelectorAll("button.o-diff__num")).toHaveLength(0);
  });
});
