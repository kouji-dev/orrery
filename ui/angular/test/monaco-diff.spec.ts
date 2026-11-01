/** orr-monaco-diff's spinner: it ends once the diff is up, even when the same file refreshes mid-build. */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it, vi } from "vitest";

// A fake Monaco: enough editor surface for show / refresh / reset; the diff "worker" answers on demand.
const updates: Array<() => void> = [];
const model = (v: string) => ({ value: v, getValue() { return this.value; }, setValue(x: string) { this.value = x; }, dispose() {} });
const editor = () => ({ updateOptions() {}, createDecorationsCollection: () => ({ clear() {} }), revealLineInCenter() {}, revealLine() {}, getModel: () => null, dispose() {} });
const fakeMonaco = {
  Uri: { parse: (s: string) => s },
  editor: {
    createModel: (v: string) => model(v),
    create: () => editor(),
    createDiffEditor: () => {
      let m: unknown = null;
      const mod = editor();
      return {
        getModifiedEditor: () => mod,
        getOriginalEditor: () => editor(),
        setModel(x: unknown) { m = x; },
        getModel: () => m,
        getLineChanges: () => [],
        onDidUpdateDiff(cb: () => void) { updates.push(cb); return { dispose() {} }; },
        dispose() {},
      };
    },
  },
};

vi.mock("../src/lib/code/monaco", async (orig) => ({
  ...(await orig<typeof import("../src/lib/code/monaco")>()),
  loadMonaco: async () => fakeMonaco,
  monacoLanguageFor: async () => "typescript",
  applyMonacoTheme: () => undefined,
}));

const { OrrMonacoDiffComponent } = await import("../src/lib/code/monaco-diff.component");

@Component({
  standalone: true,
  imports: [OrrMonacoDiffComponent],
  template: `<orr-monaco-diff [before]="before()" [after]="after()" [path]="path()" theme="dark" />`,
})
class Host {
  readonly before = signal("a\n");
  readonly after = signal("b\n");
  readonly path = signal("src/a.ts");
}

const flush = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};
const spinning = (el: HTMLElement) => !!el.querySelector("orr-spinner");

describe("orr-monaco-diff spinner", () => {
  afterEach(() => {
    updates.length = 0;
    TestBed.resetTestingModule();
  });

  it("ends when the diff lands, even after a same-file refresh took a newer token", async () => {
    const fx = TestBed.createComponent(Host);
    fx.detectChanges();
    await flush();
    fx.detectChanges();
    expect(spinning(fx.nativeElement)).toBe(true); // built, the worker has not answered

    // the watcher refreshes the same file before the diff lands
    fx.componentInstance.after.set("c\n");
    fx.detectChanges();
    await flush();
    fx.detectChanges();

    updates.forEach((cb) => cb()); // the first build's diff lands
    fx.detectChanges();
    expect(spinning(fx.nativeElement)).toBe(false);
  });

  it("a superseded editor (another file) does not end the new one's spinner", async () => {
    const fx = TestBed.createComponent(Host);
    fx.detectChanges();
    await flush();
    const first = updates[0]!;
    fx.componentInstance.path.set("src/b.ts");
    fx.detectChanges();
    await flush();
    fx.detectChanges();
    first(); // the old file's diff lands late
    fx.detectChanges();
    expect(spinning(fx.nativeElement)).toBe(true);
    updates[1]!();
    fx.detectChanges();
    expect(spinning(fx.nativeElement)).toBe(false);
  });
});
