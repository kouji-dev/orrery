/**
 * `orrery-session-rail` on a cloud session: "Live changes" from
 * `orrery.session.changes` (the `ui-changes` fixture), the empty state, the
 * pushed PR read off the git tools, a file clicked opening its diff in the
 * chat, and the "Setting up" block from `orrery.session.setup`.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";

import { ChatState, FixtureConnection, OrrerySessionRailComponent, rail } from "../src/public-api";
import { apiRefactor } from "./script";
import { frames, storeAt } from "./fixtures";

@Component({
  standalone: true,
  imports: [OrrerySessionRailComponent],
  template: `<orrery-session-rail [state]="state()" [openIn]="openIn()" [machine]="machine()" [(mode)]="mode" (openChange)="opened.push($event)" />`,
})
class Host {
  readonly state = signal<ChatState | null>(null);
  readonly openIn = signal<readonly string[]>([]);
  mode: "tree" | "flat" = "tree";
  readonly machine = signal<string | null | undefined>(undefined);
  readonly opened: string[] = [];
}

function chat(fs: readonly Frame[]): ChatState {
  const s = new ChatState(new FixtureConnection([]));
  for (const f of fs) s.apply(f);
  return s;
}

function mount(state: ChatState, opts: { openIn?: string[]; machine?: string } = {}) {
  const fixture = TestBed.createComponent(Host);
  fixture.componentInstance.state.set(state);
  fixture.componentInstance.openIn.set(opts.openIn ?? []);
  fixture.componentInstance.machine.set(opts.machine);
  fixture.detectChanges();
  return { fixture, el: fixture.nativeElement as HTMLElement };
}

const setup = (seq: number, value: Record<string, unknown>): Frame =>
  ({ seq, type: "CUSTOM", name: "orrery.session.setup", value }) as unknown as Frame;

afterEach(() => TestBed.resetTestingModule());

describe("the rail model", () => {
  it("takes live changes from the stream: files, totals, kinds, clean dropped", () => {
    const r = rail(storeAt("ui-changes", 3).state(), { machine: "cloud-orrery-1" });
    expect(r.streamed).toBe(true);
    expect(r.changes).toEqual([
      { path: "src/a.rs", add: 2, del: 1, kind: "modified", binary: false },
      { path: "new.rs", add: 12, del: 0, kind: "added", binary: false },
    ]);
    expect(r.changesTotal).toEqual({ files: 2, add: 14, del: 1 });
    expect(r.changesNote).toEqual({ text: "cloud-orrery-1", tone: "live", title: "streaming from cloud-orrery-1" });
    expect(rail(storeAt("ui-changes", 4).state()).changes.map((c) => c.path)).toEqual(["new.rs"]);
  });

  it("reads pushed · PR #12 off the git tool calls", () => {
    const r = rail(storeAt("ui-changes", 14).state(), { machine: "m" });
    expect(r.changesNote).toEqual({ text: "pushed · PR #12", tone: "ok" });
    expect(r.pr).toEqual({ n: 12, url: "https://github.com/o/r/pull/12" });
  });

  it("has no changes before the first event and after the clean set", () => {
    const before = rail(storeAt("ui-changes", 2).state(), { machine: "m" });
    expect(before.streamed).toBe(false);
    expect(before.changes).toEqual([]);
    expect(before.changesNote).toBeNull();
    expect(rail(storeAt("ui-changes").state()).changes).toEqual([]);
  });
});

describe("orrery-session-rail", () => {
  it("lists the live changes as the changes review does (Tree / Flat), and the machine they stream from", () => {
    const { fixture, el } = mount(chat(frames("ui-changes").slice(0, 3)), { openIn: ["cloud-orrery-1 · tmux", "this browser"] });
    const sec = el.querySelector('[aria-label="Live changes"]')!;
    expect(sec.querySelector("h2")!.textContent).toBe("Live changes · 2 files");
    // orr-filetree, as the review's list: a tree by default, folders first.
    const tree = sec.querySelector("orr-filetree")!;
    const files = () => [...tree.querySelectorAll(".o-changes__row:not(.o-changes__row--dir)")];
    expect(files().map((x) => x.getAttribute("data-path"))).toEqual(["src/a.rs", "new.rs"]);
    expect([...tree.querySelectorAll(".o-changes__row--dir")].map((x) => x.getAttribute("data-path"))).toEqual(["src"]);
    expect(files().map((x) => x.getAttribute("data-status"))).toEqual(["M", "A"]);
    // Flat, from the switch on the "Live changes" row (the list draws no head of its own): one row per file, no folders.
    expect(tree.querySelector(".o-changes__head")).toBeNull();
    sec.querySelector<HTMLElement>('.head orr-seg [role="tab"][aria-selected="false"]')!.click();
    fixture.detectChanges();
    expect(fixture.componentInstance.mode).toBe("flat");
    expect(tree.querySelectorAll(".o-changes__row--dir").length).toBe(0);
    expect(files().map((x) => x.getAttribute("data-path")).sort()).toEqual(["new.rs", "src/a.rs"]);
    // The machine alone, on one line; "streaming from …" in its title.
    const live = sec.querySelector(".live")!;
    expect(live.textContent).toBe("cloud-orrery-1");
    expect(live.getAttribute("title")).toBe("streaming from cloud-orrery-1");
  });

  it("says No changes yet when nothing changed", () => {
    for (const n of [2, undefined]) {
      const { el } = mount(chat(frames("ui-changes").slice(0, n)));
      expect(el.querySelector('[aria-label="Live changes"] .empty')!.textContent).toBe("No changes yet.");
      expect(el.querySelectorAll("orr-filetree").length).toBe(0);
      TestBed.resetTestingModule();
    }
  });

  it("links the PR once pushed", () => {
    const { el } = mount(chat(frames("ui-changes").slice(0, 14)), { machine: "cloud-orrery-1" });
    const a = el.querySelector<HTMLAnchorElement>('[aria-label="Live changes"] a.live')!;
    expect(a.textContent).toBe("pushed · PR #12");
    expect(a.getAttribute("href")).toBe("https://github.com/o/r/pull/12");
  });

  it("opens a file's diff in the chat when it is clicked", () => {
    const state = chat(apiRefactor().frames);
    const { fixture, el } = mount(state);
    const edits = state.items().find((i) => i.kind === "edits")!;
    expect(edits.kind === "edits" && edits.open).toBe(false);
    const row = el.querySelector<HTMLElement>('.o-changes__row:not(.o-changes__row--dir)[data-path="api/routes.rs"]')!;
    row.click();
    expect(fixture.componentInstance.opened).toEqual(["api/routes.rs"]);
    const after = state.items().find((i) => i.key === edits.key)!;
    expect(after.kind === "edits" && after.open).toBe(true);
    expect(state.focus()).toEqual({ key: edits.key, n: 1 });
    expect(state.revealFile("nowhere.rs")).toBe(false);
  });

  it("shows Setting up until the first turn, and keeps a failure", () => {
    const state = chat([
      setup(1, { phase: "resolving" }),
      setup(2, { phase: "started", image: "orrery/universal", from_cache: false }),
      setup(3, { phase: "install", line: "added 212 packages" }),
    ]);
    const { fixture, el } = mount(state);
    let sec = el.querySelector('[aria-label="Setting up"]')!;
    expect(sec.querySelector(".live")!.textContent).toBe("installing");
    expect(sec.querySelector(".line")!.textContent).toBe("added 212 packages");
    expect(sec.querySelector("kj-progress-bar")).not.toBeNull();

    state.apply(setup(4, { phase: "setup", report: { from_cache: false, ok: true, committed: "c", steps: [{ dir: ".", cmd: "pnpm install", exit_code: 0 }] } }));
    state.apply(setup(5, { phase: "ready" }));
    fixture.detectChanges();
    sec = el.querySelector('[aria-label="Setting up"]')!;
    expect(sec.querySelector(".sstate")!.textContent).toBe("ready");
    expect(sec.querySelector(".steps .cmd")!.textContent).toBe("pnpm install");

    state.apply({ seq: 6, type: "RUN_STARTED", threadId: "s", runId: "turn-1" } as Frame);
    fixture.detectChanges();
    expect(el.querySelector('[aria-label="Setting up"]')).toBeNull();

    state.apply(setup(7, { phase: "failed", error: "the session's container did not resume: docker: not running" }));
    state.apply({ seq: 8, type: "RUN_STARTED", threadId: "s", runId: "turn-2" } as Frame);
    fixture.detectChanges();
    expect(el.querySelector('[aria-label="Setting up"] .error')!.textContent).toContain("did not resume");
  });
});

describe("touched", () => {
  it("counts every write the live stream reports, even when the +/- counts stay the same", () => {
    const state = new ChatState(new FixtureConnection([]));
    const file = { path: "README.md", kind: "modified", add: 33, del: 33, binary: false, symlink: false };
    const batch = (seq: number) =>
      ({ seq, type: "CUSTOM", name: "orrery.session.changes", value: { changed: [file], files: [file], totals: { files: 1, add: 33, del: 33 } } }) as unknown as Frame;
    expect(state.touched().get("README.md")).toBeUndefined();
    state.apply(batch(1));
    state.apply(batch(2));
    expect(state.touched().get("README.md")).toBe(2);
  });
});
