/**
 * `orrery-session-rail` on a cloud session: "Live changes" from
 * `orrery.session.changes` (the `ui-changes` fixture), the empty state, the
 * pushed PR read off the git tools, a file clicked opening its diff in the
 * chat, and the "Setting up" block from `orrery.session.setup`.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { Frame } from "@orrery/client";

import { ChatState, FixtureConnection, OrrerySessionRailComponent, rail } from "../src/public-api";
import { apiRefactor } from "./script";
import { frames, storeAt } from "./fixtures";

@Component({
  standalone: true,
  imports: [OrrerySessionRailComponent],
  template: `<orrery-session-rail [state]="state()" [openIn]="openIn()" [machine]="machine()" (openChange)="opened.push($event)" />`,
})
class Host {
  readonly state = signal<ChatState | null>(null);
  readonly openIn = signal<readonly string[]>([]);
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
    expect(r.changesNote).toEqual({ text: "streaming from cloud-orrery-1", tone: "live" });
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
  it("lists the live changes with their totals and where they stream from", () => {
    const { el } = mount(chat(frames("ui-changes").slice(0, 3)), { openIn: ["cloud-orrery-1 · tmux", "this browser"] });
    const sec = el.querySelector('[aria-label="Live changes"]')!;
    expect(sec.querySelector("h2")!.textContent).toBe("Live changes · 2 files");
    expect([...sec.querySelectorAll(".change .path")].map((x) => x.textContent)).toEqual(["src/a.rs", "new.rs"]);
    expect([...sec.querySelectorAll(".change")].map((x) => x.getAttribute("data-kind"))).toEqual(["modified", "added"]);
    // The VCS letter of each file, as every changes list draws it (.o-state).
    expect([...sec.querySelectorAll(".change .o-state")].map((x) => [x.getAttribute("data-state"), x.textContent])).toEqual([["M", "M"], ["A", "A"]]);
    expect(sec.querySelector(".totals")!.textContent).toBe("+14−1");
    expect(sec.querySelector(".live")!.textContent).toBe("streaming from cloud-orrery-1");
  });

  it("says No changes yet when nothing changed", () => {
    for (const n of [2, undefined]) {
      const { el } = mount(chat(frames("ui-changes").slice(0, n)));
      expect(el.querySelector('[aria-label="Live changes"] .empty')!.textContent).toBe("No changes yet.");
      expect(el.querySelectorAll(".change").length).toBe(0);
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
    const row = [...el.querySelectorAll<HTMLButtonElement>(".change")].find((b) => b.querySelector(".path")!.textContent === "api/routes.rs")!;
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
