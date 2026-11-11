/** The changed-file list: the row model (tree / flat, folder chains, aggregates), its keys, and the component's selection. */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { type ChangedFile, type FileListMode, OrrFileTreeComponent, fileOrder, fileRows, sameChangedFiles, sameRows, treeKey } from "../src/public-api";

const FILES: ChangedFile[] = [
  { path: "src/webhooks/stripe.ts", status: "M", add: 12, del: 3 },
  { path: "src/webhooks/retry.ts", status: "A", add: 40, del: 0 },
  { path: "docs/webhooks/retry-design.md", status: "A", add: 9 },
  { path: "README.md", status: "M", add: 1, del: 1 },
  { path: "src/old.ts", status: "R", add: 0, del: 0, from: "src/legacy.ts" },
];

describe("sameChangedFiles / sameRows", () => {
  const copy = (fs: readonly ChangedFile[]): ChangedFile[] => fs.map((f) => ({ ...f }));
  it("the same rows in new objects are equal; a moved count, letter, rename or order is not", () => {
    expect(sameChangedFiles(FILES, copy(FILES))).toBe(true);
    expect(sameRows(fileRows(FILES, "tree"), fileRows(copy(FILES), "tree"))).toBe(true);
    const moved = copy(FILES);
    moved[0] = { ...moved[0]!, add: 13 };
    expect(sameChangedFiles(FILES, moved)).toBe(false);
    expect(sameRows(fileRows(FILES, "tree"), fileRows(moved, "tree"))).toBe(false);
    expect(sameChangedFiles(FILES, [...FILES].reverse())).toBe(false);
    expect(sameChangedFiles(FILES, copy(FILES).map((f) => (f.path === "src/old.ts" ? { ...f, from: "src/x.ts" } : f)))).toBe(false);
    expect(sameRows(fileRows(FILES, "tree"), fileRows(FILES, "flat"))).toBe(false);
  });
});

describe("fileRows", () => {
  it("tree: folders first, single-child chains collapse, folders aggregate their files", () => {
    const rows = fileRows(FILES, "tree");
    expect(rows.map((r) => `${r.depth}:${r.kind}:${r.name}`)).toEqual([
      "0:dir:docs/webhooks",
      "1:file:retry-design.md",
      "0:dir:src",
      "1:dir:webhooks",
      "2:file:retry.ts",
      "2:file:stripe.ts",
      "1:file:old.ts",
      "0:file:README.md",
    ]);
    const docs = rows[0]!;
    expect(docs).toMatchObject({ path: "docs/webhooks", state: "A", add: 9, del: 0 });
    const src = rows[2]!;
    expect(src).toMatchObject({ state: "", add: 52, del: 3 });
  });

  it("tree: a collapsed folder hides what is under it", () => {
    const rows = fileRows(FILES, "tree", new Set(["src"]));
    expect(rows.map((r) => r.name)).toEqual(["docs/webhooks", "retry-design.md", "src", "README.md"]);
  });

  it("flat: one row per file, its name and its folder", () => {
    const rows = fileRows(FILES, "flat");
    expect(rows).toHaveLength(5);
    expect(rows[0]).toMatchObject({ kind: "file", name: "stripe.ts", dir: "src/webhooks", state: "M", add: 12, del: 3 });
    expect(rows[2]).toMatchObject({ name: "retry-design.md", dir: "docs/webhooks" });
  });

  it("an unchanged file (status \"\") carries no letter, and does not colour its folder (a file browser)", () => {
    const rows = fileRows([{ path: "src/a.ts", status: "" }, { path: "src/b.ts", status: "A" }, { path: "lib/c.ts", status: "" }], "tree");
    expect(rows.map((r) => [r.path, r.state])).toEqual([["lib", ""], ["lib/c.ts", ""], ["src", "A"], ["src/a.ts", ""], ["src/b.ts", "A"]]);
    expect(fileRows([{ path: "x.ts" }])[0]!.state).toBe("M");
  });

  it("fileOrder walks files as the list shows them", () => {
    expect(fileOrder(FILES, "tree")).toEqual(["docs/webhooks/retry-design.md", "src/webhooks/retry.ts", "src/webhooks/stripe.ts", "src/old.ts", "README.md"]);
    expect(fileOrder(FILES, "flat")).toEqual(FILES.map((f) => f.path));
  });
});

describe("treeKey", () => {
  const rows = fileRows(FILES, "tree");
  it("moves, folds and opens", () => {
    expect(treeKey(rows, "docs/webhooks", "ArrowDown", new Set())).toEqual({ focus: "docs/webhooks/retry-design.md" });
    expect(treeKey(rows, "docs/webhooks", "ArrowUp", new Set())).toBeNull();
    expect(treeKey(rows, "docs/webhooks", "End", new Set())).toEqual({ focus: "README.md" });
    expect(treeKey(rows, "src", "ArrowLeft", new Set())).toEqual({ toggle: "src" });
    expect(treeKey(rows, "src", "ArrowRight", new Set(["src"]))).toEqual({ toggle: "src" });
    expect(treeKey(rows, "src/webhooks/retry.ts", "ArrowLeft", new Set())).toEqual({ focus: "src/webhooks" });
    expect(treeKey(rows, "README.md", "Enter", new Set())).toEqual({ open: "README.md" });
    expect(treeKey(rows, "src", " ", new Set())).toEqual({ toggle: "src" });
  });
});

@Component({
  standalone: true,
  imports: [OrrFileTreeComponent],
  template: `<orr-filetree [files]="files()" [(selected)]="selected" [(mode)]="mode" (fileOpen)="opened.push($event)" />`,
})
class Host {
  readonly files = signal<ChangedFile[]>(FILES);
  readonly selected = signal<string | null>(null);
  readonly mode = signal<FileListMode>("tree");
  readonly opened: string[] = [];
}

function mount() {
  const fixture = TestBed.createComponent(Host);
  fixture.detectChanges();
  const el = (fixture.nativeElement as HTMLElement).querySelector("orr-filetree") as HTMLElement;
  return { fixture, el, host: fixture.componentInstance };
}

afterEach(() => TestBed.resetTestingModule());

describe("orr-filetree", () => {
  it("draws the head (count, totals) and the VCS letter of each file", () => {
    const { el } = mount();
    expect(el.classList).toContain("o-changes");
    expect(el.querySelector(".o-changes__title")!.textContent).toBe("Changed · 5");
    expect(el.querySelector(".o-changes__head .o-addel")!.textContent).toBe("+62−4");
    const row = el.querySelector('[data-path="src/webhooks/retry.ts"]')!;
    expect(row.classList).toContain("o-tree__row");
    expect(row.querySelector(".o-tree__status")!.textContent).toBe("A");
    expect(row.getAttribute("data-status")).toBe("A");
    expect(row.querySelector(".o-tree__add")!.textContent).toBe("+40");
    expect(row.querySelector(".o-tree__del")).toBeNull();
    // one row for the tree and the changes list: a folder carries its name only, no totals and no state
    const dir = el.querySelector('.o-tree__dir[data-path="src"]')!;
    expect(dir.querySelector(".o-tree__add, .o-tree__del, .o-tree__status, .o-state")).toBeNull();
  });

  it("a click selects the file and emits it; folders fold on click", () => {
    const { fixture, el, host } = mount();
    (el.querySelector('[data-path="README.md"]') as HTMLElement).click();
    fixture.detectChanges();
    expect(host.selected()).toBe("README.md");
    expect(host.opened).toEqual(["README.md"]);
    expect(el.querySelector('[data-path="README.md"]')!.getAttribute("aria-selected")).toBe("true");

    (el.querySelector('[data-path="src"]') as HTMLElement).click();
    fixture.detectChanges();
    expect(el.querySelector('[data-path="src/webhooks/stripe.ts"]')).toBeNull();
    expect(el.querySelector('[data-path="src"]')!.getAttribute("aria-expanded")).toBe("false");
  });

  it("keys: ↓ moves the focus, Enter opens", () => {
    const { fixture, el, host } = mount();
    const list = el.querySelector(".o-changes__list") as HTMLElement;
    list.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    fixture.detectChanges();
    expect(el.querySelector("[data-focus]")!.getAttribute("data-path")).toBe("docs/webhooks/retry-design.md");
    list.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    fixture.detectChanges();
    expect(host.selected()).toBe("docs/webhooks/retry-design.md");
  });

  it("flat mode: one row per file with its folder; a rename shows where it came from", () => {
    const { fixture, el, host } = mount();
    host.mode.set("flat");
    fixture.detectChanges();
    expect(el.querySelectorAll(".o-tree__dir")).toHaveLength(0);
    expect(el.querySelectorAll(".o-tree__row")).toHaveLength(5);
    expect(el.querySelector('[data-path="src/webhooks/stripe.ts"] .o-tree__path')!.textContent).toBe("src/webhooks");
    expect(el.querySelector('[data-path="src/old.ts"] .o-tree__path')!.textContent).toBe("← src/legacy.ts");
  });

  it("the switch writes the mode back", () => {
    const { fixture, host } = mount();
    const tree = fixture.debugElement.query((d) => d.componentInstance instanceof OrrFileTreeComponent).componentInstance as OrrFileTreeComponent;
    tree.setMode("flat");
    fixture.detectChanges();
    expect(host.mode()).toBe("flat");
  });

  it("empty: says so", () => {
    const { fixture, el, host } = mount();
    host.files.set([]);
    fixture.detectChanges();
    expect(el.querySelector(".o-tree__empty")!.textContent).toBe("No changes");
  });
});
