/**
 * Agent mode's changes column does not flicker (plan 09 item G): the fleet poll and every stream
 * frame rebuild the card and the session's file list with nothing changed; that must not drop the
 * read diffs ("Reading the diff…" flashing), re-read them, or hand the panel a new list. A real
 * change re-reads in place, the last diff up meanwhile.
 */

import { type DiffComment, type DiffLine, OrrChangesPanelComponent, OrrDotComponent, OrrIconComponent, type ReviewFile } from "@orrery/ui";
import { Component, input, model, output, provideZonelessChangeDetection, signal } from "@angular/core";
import { By } from "@angular/platform-browser";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { AgentWorkStore } from "../agents/agent-work.store";
import { AgentsStore } from "../stores/agents.store";
import { DeckChangesComponent, adoptRead, fileSig, withReadLines } from "./deck-changes.component";
import { DeckDialogsService } from "./deck-dialogs.service";
import type { DeckCard } from "./deck-model";
import { DeckService } from "./deck.service";

const L = (text: string): DiffLine => ({ t: "add", b: 1, text });

describe("read diffs: by path, re-read only when the file moved", () => {
  const f: ReviewFile = { path: "a.rs", status: "M", add: 1, del: 0, lines: [] };

  it("fileSig moves with the letter, the counts and the scan, not with the object", () => {
    expect(fileSig(f, 1)).toBe(fileSig({ ...f }, 1));
    expect(fileSig(f, 1)).not.toBe(fileSig({ ...f, add: 2 }, 1));
    expect(fileSig(f, 1)).not.toBe(fileSig({ ...f, status: "A" }, 1));
    expect(fileSig(f, 1)).not.toBe(fileSig(f, 2));
  });

  it("adoptRead keeps the map when nothing moved, and the old lines array when only the signature did", () => {
    const m0 = new Map();
    const m1 = adoptRead(m0, "a.rs", "s1", [L("x")]);
    expect(m1).not.toBe(m0);
    expect(adoptRead(m1, "a.rs", "s1", [L("x")])).toBe(m1);
    const m2 = adoptRead(m1, "a.rs", "s2", [L("x")]);
    expect(m2.get("a.rs")!.lines).toBe(m1.get("a.rs")!.lines);
    const m3 = adoptRead(m2, "a.rs", "s3", [L("y")]);
    expect(m3.get("a.rs")!.lines!.map((l) => l.text)).toEqual(["y"]);
  });

  it("withReadLines puts a read file's lines in, whatever its signature (a re-read never blanks it)", () => {
    const read = adoptRead(new Map(), "a.rs", "old-sig", [L("x")]);
    expect(withReadLines([{ ...f, add: 9 }], read)[0]!.lines.map((l) => l.text)).toEqual(["x"]);
    expect(withReadLines([{ ...f, path: "b.rs" }], read)[0]!.lines).toEqual([]);
  });

  it("withReadLines marks a file reading while its first read is in flight (the panel's spinner), not once read", () => {
    const read = adoptRead(new Map(), "a.rs", "s1", [L("x")]);
    const inFlight = new Map([["a.rs", "s2"], ["b.rs", "s1"]]);
    expect(withReadLines([{ ...f, path: "b.rs" }], read, inFlight)[0]!.reading).toBe(true);
    expect(withReadLines([f], read, inFlight)[0]!.reading).toBeUndefined();
    expect(withReadLines([{ ...f, path: "b.rs" }], read)[0]!.reading).toBeUndefined();
  });
});

@Component({ selector: "orr-icon", template: "" })
class IconStub {
  readonly name = input<string>("");
  readonly size = input<string | number>("");
}

@Component({ selector: "orr-dot", template: "" })
class DotStub {
  readonly state = input<string>("idle");
  readonly pulse = input<boolean>(false);
}

/** `@orrery/ui`'s signal inputs are not visible to the JIT here: the panel is a stub, its own spec lives in ui/angular. */
@Component({ selector: "orr-changes-panel", template: "<ng-content />" })
class PanelStub {
  readonly files = input<readonly ReviewFile[]>([]);
  readonly state = model<string>("column");
  readonly selected = model<string | null>(null);
  readonly mode = input("tree");
  readonly reviewTitle = input("");
  readonly commentable = input(false);
  readonly commentLabel = input("");
  readonly notes = input<Record<string, readonly number[]>>({});
  readonly openable = input(true);
  readonly emptyTextFor = input<((p: string) => string | null) | null>(null);
  readonly cycleKey = input("");
  readonly comment = output<DiffComment>();
  readonly openFile = output<string>();
  readonly modeChange = output<string>();
}

const session = (n: number): DeckCard => ({
  id: "harness:local:s1",
  source: "harness",
  chat: { via: "local", address: "s1" },
  name: "s1",
  group: "g",
  groupKey: "g",
  status: "running",
  tool: "orrery",
  model: `harness ${n}`,
  machine: "local",
  needs: 0,
});

describe("the changes column across polls and frames", () => {
  afterEach(() => TestBed.resetTestingModule());

  function mount() {
    const files = signal<ReviewFile[]>([
      { path: "new.rs", status: "A", add: 1, del: 0, lines: [] },
      { path: "src/a.rs", status: "M", add: 2, del: 1, lines: [] },
    ]);
    const reads: string[] = [];
    let content = "fn main() {}\n";
    const pending: (() => void)[] = [];
    let hold = false;
    const readDiff = (path: string) =>
      new Promise<{ old: string; new: string }>((resolve) => {
        reads.push(path);
        const now = content;
        const go = () => resolve({ old: "", new: now });
        if (hold) pending.push(go);
        else go();
      });
    const deck = {
      changes: signal<"collapsed" | "column" | "expanded">("expanded"),
      changesPath: signal<string | null>("new.rs"),
      chatLive: signal<unknown>(null),
      expandAsk: signal(0),
    };
    deck.chatLive.set({ address: "s1", state: { changes: () => files() }, readDiff });
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        { provide: DeckService, useValue: deck },
        { provide: DeckDialogsService, useValue: { openFiles: () => {}, worktreeOf: () => null } },
        { provide: AgentWorkStore, useValue: { changesFor: () => ({ status: "idle", data: [] }), scanSeqFor: () => 0, pin: () => () => {}, loadChanges: () => {} } },
        { provide: AgentsStore, useValue: { diff: async () => ({ old: "", new: "" }) } },
      ],
    });
    TestBed.overrideComponent(DeckChangesComponent, {
      remove: { imports: [OrrChangesPanelComponent, OrrDotComponent, OrrIconComponent] },
      add: { imports: [PanelStub, DotStub, IconStub] },
    });
    const f = TestBed.createComponent(DeckChangesComponent);
    f.componentRef.setInput("card", session(0));
    const render = async () => {
      for (let i = 0; i < 4; i += 1) {
        await new Promise((r) => setTimeout(r, 0));
        f.detectChanges();
        await f.whenStable();
      }
    };
    const panel = () => f.debugElement.query(By.directive(PanelStub)).componentInstance as PanelStub;
    return {
      f,
      render,
      panel,
      files,
      reads,
      setContent: (c: string) => (content = c),
      hold: (on: boolean) => (hold = on),
      release: () => pending.splice(0).forEach((go) => go()),
    };
  }

  it("a rebuilt card and an equal file list: no re-read, the same list object, never 'Reading the diff…'", async () => {
    const { f, render, panel, files, reads } = mount();
    await render();
    expect(reads).toEqual(["new.rs"]);
    const list = panel().files();
    expect(list.find((x) => x.path === "new.rs")!.lines.length).toBeGreaterThan(0);
    for (let n = 1; n <= 5; n++) {
      // the fleet poll / a stream frame: a new card object, a new (equal) list
      f.componentRef.setInput("card", session(n));
      files.set(files().map((x) => ({ ...x })));
      await render();
      expect(panel().emptyTextFor()!("new.rs")).not.toBe("Reading the diff…");
    }
    expect(reads).toEqual(["new.rs"]);
    expect(panel().files()).toBe(list);
  });

  it("the file moves: read again in place, the last diff up until the new one lands", async () => {
    const { render, panel, files, reads, setContent, hold, release } = mount();
    await render();
    const text = () => panel().files().find((x) => x.path === "new.rs")!.lines.map((l) => l.text);
    expect(text()).toEqual(["fn main() {}"]);
    hold(true);
    setContent("fn main() {}\nfn more() {}\n");
    files.set(files().map((x) => (x.path === "new.rs" ? { ...x, add: 2 } : x)));
    await render();
    expect(reads).toEqual(["new.rs", "new.rs"]);
    // in flight: the old lines stay, no "Reading the diff…"
    expect(text()).toEqual(["fn main() {}"]);
    expect(panel().emptyTextFor()!("new.rs")).not.toBe("Reading the diff…");
    release();
    await render();
    expect(text()).toEqual(["fn main() {}", "fn more() {}"]);
  });

  it("another card drops what was read for the last one", async () => {
    const { f, render, panel, reads } = mount();
    await render();
    f.componentRef.setInput("card", { ...session(0), id: "harness:local:s2", chat: { via: "local", address: "s2" } });
    await render();
    expect(panel().files()).toEqual([]);
    expect(reads).toEqual(["new.rs"]);
  });
});
