/**
 * The changes panel (App-00): its widths (collapsed / column / expanded), picking a file, the keys
 * scoped to it (E, ] [, N P), the Expand dialog opened through kouji, and the review walk across files.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { KjDialogRef, KjDialogService } from "@kouji-ui/core";
import { Subject } from "rxjs";
import { afterEach, describe, expect, it, vi } from "vitest";

import {
  type ChangesExpandContext,
  ChangesReview,
  type ChangesState,
  OrrChangesExpandComponent,
  OrrChangesPanelComponent,
  type ReviewFile,
  fileLines,
  newSideLine,
  nextChangesState,
  sameLines,
  sameReviewFiles,
} from "../src/public-api";

const lines = (n: number, change: number[]) => {
  const before = Array.from({ length: n }, (_, i) => `line ${i + 1}`).join("\n");
  const after = before
    .split("\n")
    .map((l, i) => (change.includes(i + 1) ? l + " changed" : l))
    .join("\n");
  return fileLines(before, after);
};

const FILES: ReviewFile[] = [
  { path: "src/b.ts", status: "M", add: 2, del: 2, lines: lines(30, [5, 20]) },
  { path: "src/a.ts", status: "M", add: 1, del: 1, lines: lines(10, [3]) },
  { path: "assets/logo.png", status: "A", add: 0, del: 0, lines: [] },
];

describe("ChangesReview", () => {
  it("walks changes across files in list order, skipping files with none, wrapping", () => {
    const r = new ChangesReview(FILES, "tree", "src/a.ts");
    // tree order: assets/logo.png, src/a.ts, src/b.ts
    expect(r.ordered().map((f) => f.path)).toEqual(["assets/logo.png", "src/a.ts", "src/b.ts"]);
    expect(r.position()).toBe("file 2 of 3 · change 1 of 1");
    expect(r.currentLine()).toBe(2);
    r.stepChange(1);
    expect(r.current()!.path).toBe("src/b.ts");
    expect(r.position()).toBe("file 3 of 3 · change 1 of 2");
    r.stepChange(1);
    expect(r.position()).toBe("file 3 of 3 · change 2 of 2");
    r.stepChange(1);
    expect(r.current()!.path).toBe("src/a.ts");
    r.stepChange(-1);
    expect(r.current()!.path).toBe("src/b.ts");
    expect(r.changeIndex()).toBe(1);
  });

  it("next / previous file wraps and starts at the file's first change", () => {
    const r = new ChangesReview(FILES, "tree", "src/b.ts");
    r.stepFile(1);
    expect(r.current()!.path).toBe("assets/logo.png");
    expect(r.position()).toBe("file 1 of 3 · no line changes");
    r.stepFile(-1);
    expect(r.current()!.path).toBe("src/b.ts");
  });

  it("nextChangesState cycles collapsed → column → expanded → collapsed", () => {
    expect(nextChangesState("collapsed")).toBe("column");
    expect(nextChangesState("column")).toBe("expanded");
    expect(nextChangesState("expanded")).toBe("collapsed");
  });
});

/** kouji's dialog as Esc and the scrim close it: `state` goes `closed`, `afterClosed$` stays silent. */
class FakeDialog {
  readonly state = signal("open");
  instance: { bind: ReturnType<typeof vi.fn>; ctx?: ChangesExpandContext } = { bind: vi.fn() };
  readonly open = vi.fn(() => {
    this.state.set("open");
    return { instance: this.instance, state: this.state, afterClosed$: new Subject<unknown>().asObservable() };
  });
}

@Component({
  standalone: true,
  imports: [OrrChangesPanelComponent],
  template: `<orr-changes-panel [files]="files()" [(state)]="state" [(selected)]="selected" reviewTitle="Review · stripe-retry" commentable [openable]="openable()" [emptyText]="emptyText()" />`,
})
class Host {
  readonly openable = signal(true);
  readonly emptyText = signal("No changes");
  readonly files = signal<ReviewFile[]>(FILES);
  readonly state = signal<ChangesState>("column");
  readonly selected = signal<string | null>(null);
}

function mount() {
  const dialog = new FakeDialog();
  TestBed.configureTestingModule({ providers: [{ provide: KjDialogService, useValue: dialog }] });
  const fixture = TestBed.createComponent(Host);
  fixture.detectChanges();
  const el = (fixture.nativeElement as HTMLElement).querySelector("orr-changes-panel") as HTMLElement;
  const panel = fixture.debugElement.query((d) => d.componentInstance instanceof OrrChangesPanelComponent).componentInstance as OrrChangesPanelComponent;
  return { fixture, el, host: fixture.componentInstance, panel, dialog };
}

const press = (el: Element, key: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));

afterEach(() => TestBed.resetTestingModule());

/** A deep copy: the same data, every array and object new (what a poll or a stream frame hands over). */
const copy = (fs: readonly ReviewFile[]): ReviewFile[] => JSON.parse(JSON.stringify(fs)) as ReviewFile[];

describe("sameReviewFiles / sameLines", () => {
  it("equal data in new arrays is the same; a moved count, letter, line or order is not", () => {
    expect(sameLines(FILES[0]!.lines, copy(FILES)[0]!.lines)).toBe(true);
    expect(sameReviewFiles(FILES, copy(FILES))).toBe(true);
    const c = copy(FILES);
    c[1]!.add = 9;
    expect(sameReviewFiles(FILES, c)).toBe(false);
    const d = copy(FILES);
    d[0]!.status = "A";
    expect(sameReviewFiles(FILES, d)).toBe(false);
    const e = copy(FILES);
    (e[0]!.lines as unknown as { text: string }[])[4]!.text = "edited";
    expect(sameReviewFiles(FILES, e)).toBe(false);
    expect(sameReviewFiles(FILES, [...FILES].reverse())).toBe(false);
    expect(sameReviewFiles(FILES, FILES.slice(1))).toBe(false);
  });
});

describe("orr-changes-panel", () => {
  it("a host's new array with the same files re-renders nothing: rows, diff and scroll stay", () => {
    const { fixture, el, host } = mount();
    host.state.set("expanded");
    host.selected.set("src/b.ts");
    fixture.detectChanges();
    const rows = [...el.querySelectorAll(".o-changes__row")];
    const diffLines = [...el.querySelectorAll("orr-diff .o-diff__line")];
    const list = el.querySelector(".o-changes__list") as HTMLElement;
    const seen: MutationRecord[] = [];
    const mo = new MutationObserver((r) => seen.push(...r));
    mo.observe(el, { subtree: true, childList: true, attributes: true, characterData: true });
    for (let i = 0; i < 5; i++) {
      host.files.set(copy(FILES));
      fixture.detectChanges();
    }
    seen.push(...mo.takeRecords());
    mo.disconnect();
    expect(seen).toHaveLength(0);
    expect([...el.querySelectorAll(".o-changes__row")]).toEqual(rows);
    expect([...el.querySelectorAll("orr-diff .o-diff__line")]).toEqual(diffLines);
    expect(list.isConnected).toBe(true);
  });

  it("a real change updates only what moved: the row's count, same row elements, folder state kept", () => {
    const { fixture, el, host } = mount();
    const dir = el.querySelector(".o-changes__row--dir[data-path='assets']") as HTMLElement;
    dir.click(); // collapse a folder: it must stay collapsed across updates
    fixture.detectChanges();
    const row = el.querySelector(".o-changes__row[data-path='src/a.ts']");
    const next = copy(FILES);
    next[1]!.add = 7;
    host.files.set(next);
    fixture.detectChanges();
    expect(el.querySelector(".o-changes__row[data-path='src/a.ts']")).toBe(row);
    expect(row!.textContent).toContain("7");
    expect(el.querySelector(".o-changes__row--dir[data-path='assets']")!.getAttribute("aria-expanded")).toBe("false");
    expect(el.querySelector(".o-changes__row[data-path='assets/logo.png']")).toBeNull();
  });
  it("column: the file tree only; collapsed hides the panel; the wide toggle widens it", () => {
    const { fixture, el, host, panel } = mount();
    expect(el.getAttribute("data-state")).toBe("column");
    expect(el.querySelector("orr-filetree")).not.toBeNull();
    expect(el.querySelector("orr-diff")).toBeNull();
    panel.toggleWide();
    fixture.detectChanges();
    expect(host.state()).toBe("expanded");
    expect(el.querySelector("orr-diff")).not.toBeNull();
    panel.collapse();
    fixture.detectChanges();
    expect(host.state()).toBe("collapsed");
    expect(el.hidden).toBe(true);
    panel.cycle();
    fixture.detectChanges();
    expect(host.state()).toBe("column");
  });

  it("Open file only when the host can open one; a file with no lines says the host's empty text", () => {
    const { fixture, el, host } = mount();
    host.state.set("expanded");
    host.selected.set("assets/logo.png");
    fixture.detectChanges();
    const labels = () => [...el.querySelectorAll(".orr-cp__diff-head button")].map((b) => b.textContent!.trim());
    expect(labels()).toContain("Open file");
    host.openable.set(false);
    host.emptyText.set("No diff of this file reached this screen");
    fixture.detectChanges();
    expect(labels()).not.toContain("Open file");
    expect(el.querySelector(".orr-cp__diff orr-diff")!.textContent).toContain("No diff of this file reached this screen");
  });

  it("a file with both sides read shows IDE mode's Monaco diff; one without keeps the line diff", () => {
    const { fixture, el, host } = mount();
    host.state.set("expanded");
    host.selected.set("src/a.ts");
    fixture.detectChanges();
    expect(el.querySelector(".orr-cp__diff orr-monaco-diff")).toBeNull();
    expect(el.querySelector(".orr-cp__diff orr-diff")).not.toBeNull();
    host.files.set(FILES.map((f) => (f.path === "src/a.ts" ? { ...f, before: "a\n", after: "b\n" } : f)));
    fixture.detectChanges();
    expect(el.querySelector(".orr-cp__diff orr-monaco-diff")).not.toBeNull();
    expect(el.querySelector(".orr-cp__diff orr-diff")).toBeNull();
  });

  it("picking a file in the column shows its diff beside the list", () => {
    const { fixture, el, host } = mount();
    (el.querySelector('[data-path="src/b.ts"]') as HTMLElement).click();
    fixture.detectChanges();
    expect(host.state()).toBe("expanded");
    expect(host.selected()).toBe("src/b.ts");
    expect(el.querySelector(".orr-cp__path")!.textContent).toBe("src/b.ts");
    expect(el.querySelector('[data-path="src/b.ts"]')!.getAttribute("aria-selected")).toBe("true");
  });

  it("keys in expanded: ] / [ walk the files, N / P the changes of the file", () => {
    const { fixture, el, host } = mount();
    host.state.set("expanded");
    host.selected.set("src/a.ts");
    fixture.detectChanges();
    const tree = el.querySelector(".o-changes__list")!;
    press(tree, "]");
    fixture.detectChanges();
    expect(host.selected()).toBe("src/b.ts");
    press(tree, "[");
    press(tree, "[");
    fixture.detectChanges();
    expect(host.selected()).toBe("assets/logo.png");
    press(tree, "]");
    press(tree, "]");
    fixture.detectChanges();
    expect(host.selected()).toBe("src/b.ts");
    press(tree, "n");
    fixture.detectChanges();
    expect(el.querySelector('orr-diff [data-current="1"]')!.textContent).toContain("line 5");
    press(tree, "n");
    fixture.detectChanges();
    expect(el.querySelector('orr-diff [data-current="1"]')!.textContent).toContain("line 20");
  });

  it("keys from a text field do nothing; ] / [ do nothing in the column", () => {
    const { fixture, el, host } = mount();
    press(el.querySelector(".o-changes__list")!, "]");
    fixture.detectChanges();
    expect(host.selected()).toBeNull();
    const input = document.createElement("textarea");
    el.appendChild(input);
    press(input, "e");
    expect(host.state()).toBe("column");
  });

  it("E opens the Expand dialog through kouji with the review on the shown file; closing keeps where it ended", () => {
    const { fixture, el, host, dialog } = mount();
    host.selected.set("src/a.ts");
    fixture.detectChanges();
    press(el.querySelector(".o-changes__list")!, "e");
    expect(dialog.open).toHaveBeenCalledWith(OrrChangesExpandComponent, { closeOnEsc: true });
    const ctx = dialog.instance.bind.mock.calls[0]![0] as ChangesExpandContext;
    expect(ctx.title).toBe("Review · stripe-retry");
    expect(ctx.commentable).toBe(true);
    expect(ctx.review.current()!.path).toBe("src/a.ts");
    // a second E while open does not stack dialogs
    press(el.querySelector(".o-changes__list")!, "e");
    expect(dialog.open).toHaveBeenCalledTimes(1);
    ctx.review.stepChange(1);
    dialog.state.set("closed");
    fixture.detectChanges();
    expect(host.selected()).toBe("src/b.ts");
    // closed by Esc: E opens it again
    press(el.querySelector(".o-changes__list")!, "e");
    expect(dialog.open).toHaveBeenCalledTimes(2);
  });
});

describe("orr-changes-expand", () => {
  function mountExpand() {
    const close = vi.fn();
    TestBed.configureTestingModule({ providers: [{ provide: KjDialogRef, useValue: { close } }] });
    const fixture = TestBed.createComponent(OrrChangesExpandComponent);
    const review = new ChangesReview(FILES, "tree", "src/a.ts");
    const comments: unknown[] = [];
    fixture.componentInstance.bind({ review, title: "Review · x", commentable: true, notes: { "src/b.ts": [20] }, onComment: (c) => comments.push(c) });
    fixture.detectChanges();
    return { fixture, el: fixture.nativeElement as HTMLElement, review, close, comments };
  }

  it("tree left, whole file right, the current change marked, position in the head", () => {
    const { el } = mountExpand();
    expect(el.querySelector(".o-dialog")!.classList).toContain("o-dialog--xl");
    expect(el.querySelector(".o-dialog__title")!.textContent).toBe("Review · x");
    expect(el.querySelector("[data-testid=expand-path]")!.textContent).toBe("src/a.ts");
    expect(el.querySelector("[data-testid=expand-pos]")!.textContent).toBe("file 2 of 3 · change 1 of 1");
    expect(el.querySelector(".orr-expand orr-filetree")).not.toBeNull();
    expect(el.querySelectorAll(".orr-expand orr-diff .o-diff__fold")).toHaveLength(0);
    expect(el.querySelector('orr-diff [data-current="1"]')!.textContent).toContain("line 3");
  });

  it("N / P walk across files, ] / [ walk files; the diff's own n does not double-step", () => {
    const { fixture, el, review } = mountExpand();
    press(el.querySelector("orr-diff")!, "n");
    fixture.detectChanges();
    expect(review.current()!.path).toBe("src/b.ts");
    expect(el.querySelector("[data-testid=expand-path]")!.textContent).toBe("src/b.ts");
    expect(el.querySelector("[data-testid=expand-pos]")!.textContent).toBe("file 3 of 3 · change 1 of 2");
    expect(el.querySelector('orr-diff [data-current="1"]')!.textContent).toContain("line 5");
    press(el, "]");
    fixture.detectChanges();
    expect(review.current()!.path).toBe("assets/logo.png");
    press(el, "[");
    fixture.detectChanges();
    expect(review.current()!.path).toBe("src/b.ts");
    expect(el.textContent).toContain("in review");
  });

  it("× closes the kouji dialog", () => {
    const { fixture, el, close } = mountExpand();
    (el.querySelector(".o-dialog__close button") as HTMLElement | null)?.click();
    fixture.detectChanges();
    expect(close).toHaveBeenCalled();
  });
});

describe("newSideLine", () => {
  it("maps a change to the new-side line Monaco brings to the centre", () => {
    // 1 kept, 2 removed, 3 added, 4 kept, 5 removed at the end
    const ls = fileLines("a\nb\nd\ne", "a\nc\nd");
    const starts = ls.map((l, i) => (l.t !== "ctx" && (i === 0 || ls[i - 1]!.t === "ctx") ? i : -1)).filter((i) => i >= 0);
    expect(starts.map((i) => newSideLine(ls, i))).toEqual([2, 3]);
    expect(newSideLine([], 0)).toBe(1);
  });
});
