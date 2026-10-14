/**
 * What keeps a streaming answer cheap, one rule at a time: frames drawn once
 * per animation frame, structural sharing, markdown parsed chunk by chunk.
 */

import { renderMarkdown } from "@kouji-ui/components";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ChatState, FixtureConnection } from "../src/public-api";
import { MarkdownBlocks, chunks } from "../src/lib/markdown.component";
import { sameData, share, shareByKey } from "../src/lib/share";
import { Script, screen } from "./script";

const ticks = () => new Promise((r) => setTimeout(r, 0));

describe("ChatState draws once per animation frame", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("folds a burst of frames into one publish", async () => {
    const asked: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => asked.push(cb));
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    const s = new Script().ui(screen()).started("turn-1").ev({ type: "TEXT_MESSAGE_START", messageId: "m", role: "assistant" });
    for (let i = 0; i < 50; i += 1) s.ev({ type: "TEXT_MESSAGE_CONTENT", messageId: "m", delta: "word " });
    const conn = new FixtureConnection(s.frames);
    const state = new ChatState(conn);
    const publish = vi.spyOn(state as unknown as { publish(): void }, "publish");
    void state.run();
    for (let i = 0; i < 5; i += 1) await ticks();
    // Every frame is read, one animation frame is asked for, and the whole
    // burst is drawn by at most one publish (the frame's, or the fallback
    // timer's when the frame is slow to come).
    expect(state.connected()).toBe(true);
    expect(asked).toHaveLength(1);
    expect(publish.mock.calls.length).toBeLessThanOrEqual(1);
    asked[0]!(0);
    expect(publish).toHaveBeenCalledTimes(1);
    expect(state.state().last_seq).toBe(s.frames.at(-1)!.seq);
    const asst = state.items().find((i) => i.kind === "asst");
    expect(asst && asst.kind === "asst" ? asst.markdown : "").toBe("word ".repeat(50));
    state.stop();
  });

  it("draws at once when the stream ends, and `apply` draws at once", async () => {
    vi.stubGlobal("requestAnimationFrame", () => 0);
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    const s = new Script().ui(screen()).started("turn-1").finished("turn-1");
    const conn = new FixtureConnection(s.frames);
    const state = new ChatState(conn);
    const done = state.run();
    conn.end();
    await done;
    expect(state.ended()).toBe(true);
    expect(state.state().last_seq).toBe(s.frames.at(-1)!.seq);

    const fed = new ChatState(new FixtureConnection([]));
    fed.apply(s.frames[0]!);
    expect(fed.state().last_seq).toBe(s.frames[0]!.seq);
  });

  it("keeps a settled item's identity while the live answer grows", () => {
    const s = new Script().ui(screen()).started("turn-1");
    s.say("a", "First answer.").finished("turn-1").started("turn-2").ev({ type: "TEXT_MESSAGE_START", messageId: "b", role: "assistant" });
    const state = new ChatState(new FixtureConnection([]));
    for (const f of s.frames) state.apply(f);
    const before = state.items();
    const ui = state.ui();
    state.apply(s.ev({ type: "TEXT_MESSAGE_CONTENT", messageId: "b", delta: "more" }).frames.at(-1)!);
    const after = state.items();
    expect(after).not.toBe(before);
    for (const it of after) {
      const was = before.find((b) => b.key === it.key);
      if (it.key.endsWith(":b") || it.key.endsWith(":working")) continue;
      expect(it).toBe(was);
    }
    expect(state.ui()).toBe(ui);
  });
});

describe("share", () => {
  it("returns the old value when equal, a copy where not, never the live object", () => {
    const live = { a: [1, { b: "x" }], c: { d: 2 } };
    const first = share(undefined, live);
    expect(first).toEqual(live);
    expect(first).not.toBe(live);
    expect(share(first, live)).toBe(first);
    live.c.d = 3;
    const second = share(first, live);
    expect(second).not.toBe(first);
    expect(second.a).toBe(first.a);
    expect(second.c).toEqual({ d: 3 });
    expect(second.c).not.toBe(live.c);
    expect(first.c.d).toBe(2);
  });

  it("matches items by key, not position", () => {
    const a = { key: "a", v: 1 };
    const b = { key: "b", v: 2 };
    const out = shareByKey([a, b], [{ key: "new", v: 0 }, { key: "a", v: 1 }, { key: "b", v: 2 }]);
    expect(out[1]).toBe(a);
    expect(out[2]).toBe(b);
    const same = [a, b];
    expect(shareByKey(same, [{ key: "a", v: 1 }, { key: "b", v: 2 }])).toBe(same);
    expect(sameData({ x: [1, { y: 2 }] }, { x: [1, { y: 2 }] })).toBe(true);
    expect(sameData({ x: [1] }, { x: [2] })).toBe(false);
  });
});

const BODIES = [
  "One paragraph.\n\nTwo paragraph.\n\n## A heading\n\nThree.",
  "- a\n- b\n\n- loose c\n\n  continued c\n\nafter the list",
  "1. one\n\n2. two\n\n3. three\n\nDone.",
  "Before.\n\n```rust\nfn a() {}\n\n\nfn b() {}\n```\n\nAfter the fence.\n\n~~~\nx\n\ny\n~~~\n\nEnd.",
  "> quoted\n\n> again\n\n---\n\nText under a rule.",
  "| a | b |\n|---|---|\n| 1 | 2 |\n\nAfter the table.",
  "Uses [a link][ref] here.\n\nMore.\n\n[ref]: https://example.com",
  "Streaming ```code that never clo\n\nses",
];

describe("markdown chunks", () => {
  it("rejoin to the body and render as the whole body does", () => {
    for (const body of BODIES) {
      const cs = chunks(body);
      expect(cs.join("")).toBe(body);
      const whole = renderMarkdown(body);
      const parts = cs.flatMap((c) => renderMarkdown(c));
      const flat = (bs: typeof whole) => bs.map((b) => (b.kind === "code" ? `<code ${b.lang}>${b.code}</code>` : b.html.trim())).join("\n");
      expect(flat(parts).replace(/\s+/g, " ")).toBe(flat(whole).replace(/\s+/g, " "));
    }
  });

  it("parses only the chunk still growing", () => {
    const md = new MarkdownBlocks();
    const first = md.render("Done paragraph.\n\n```ts\nconst a = 1;\n```\n\nGrow");
    const next = md.render("Done paragraph.\n\n```ts\nconst a = 1;\n```\n\nGrowing");
    expect(next[0]).toBe(first[0]);
    expect(next[1]).toBe(first[1]);
    expect(next[2]).not.toBe(first[2]);
  });
});
