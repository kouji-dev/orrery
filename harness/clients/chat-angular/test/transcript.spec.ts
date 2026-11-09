/**
 * The transcript as data: each design item kind, from the conformance
 * scenarios the terminal clients replay.
 */

import { describe, expect, it } from "vitest";

import { type StoreState, conformance } from "@getorrery/client";

import { type TranscriptItem, type TranscriptLocal, pendingPrompts, settledLine, steerable, transcript } from "../src/public-api";
import { scenario, storeAt } from "./fixtures";

function state(name: string): StoreState {
  return conformance.replay(scenario(name)).state();
}

function kinds(items: TranscriptItem[]): string[] {
  return items.map((i) => i.kind);
}

const local = (over: Partial<TranscriptLocal> = {}): TranscriptLocal => ({
  toggled: new Set<string>(),
  echoes: new Map<string, string>(),
  answering: new Set<string>(),
  ...over,
});

describe("transcript", () => {
  it("a command's lead line is not drawn again under the bubble that already says it", () => {
    const st = structuredClone(state("text-only")) as StoreState;
    const turn = st.turns[0]!;
    const lead = { id: "lead", status: "done", kind: { t: "text", value: "/mods:create a PR board", style: "muted" } };
    (turn.surfaces as unknown[]).unshift(lead);
    const items = transcript(st, local({ echoes: new Map([[turn.id, "/mods:create a PR board"]]) }));
    expect(kinds(items)).toEqual(["user", "asst", "event"]);
    // Without a bubble (another client typed it, no echo), the line is the only trace: kept.
    expect(kinds(transcript(st))).not.toEqual(["asst", "event"]);
  });

  it("a text turn is one assistant message, closed with its outcome", () => {
    const items = transcript(state("text-only"));
    expect(kinds(items)).toEqual(["asst", "event"]);
    expect(items[0]).toMatchObject({ kind: "asst", streaming: false });
    expect((items[1] as { text: string }).text).toMatch(/^done · /);
  });

  it("a tool row says what happened to the context, in words", () => {
    const tools = transcript(state("tool-notes")).find((i) => i.kind === "tools") as Extract<TranscriptItem, { kind: "tools" }>;
    expect(tools.rows.map((r) => [r.label, r.cmd, r.meta])).toEqual([
      ["Skill", "review-checklist", "loaded · 3 tok"],
      ["Search", "create a jira issue", "2 tools loaded"],
      ["bash", "pnpm test", "cut · in a file"],
      ["read", "src/stripe.ts", "cleared · read again if needed"],
    ]);
    expect(tools.rows[2]!.note).toBe("cut for the model · .orrery/output/a.txt");
  });

  it("a tool call is a tools card whose row names the tool and its main argument", () => {
    const items = transcript(state("tool-call"));
    const tools = items.find((i) => i.kind === "tools") as Extract<TranscriptItem, { kind: "tools" }>;
    expect(tools.rows).toHaveLength(1);
    expect(tools.rows[0]).toMatchObject({ glyph: "✓", tone: "ok" });
    expect(tools.title).toBe("ran 1 tool");
    expect(tools.open).toBe(false);
  });

  it("two calls open at once are one card with two rows", () => {
    const items = transcript(state("tool-args-interleaved"));
    const tools = items.filter((i) => i.kind === "tools") as Extract<TranscriptItem, { kind: "tools" }>[];
    expect(tools).toHaveLength(1);
    expect(tools[0]!.rows).toHaveLength(2);
  });

  it("a running card starts open, and a person's toggle closes it", () => {
    const s = storeAt("ui-consent", 4).state();
    const tools = transcript(s).find((i) => i.kind === "tools") as Extract<TranscriptItem, { kind: "tools" }>;
    expect(tools.rows[0]).toMatchObject({ glyph: "●", tone: "live", running: true, label: "write", cmd: "docs/a.md" });
    expect(tools.title).toBe("running write");
    expect(tools.open).toBe(true);
    const closed = transcript(s, local({ toggled: new Set([tools.key]) })).find((i) => i.kind === "tools") as { open: boolean };
    expect(closed.open).toBe(false);
  });

  it("a diff is the edited-files card with counts and numbered lines, folded until opened", () => {
    const items = transcript(state("diff-surface"));
    const e = items.find((i) => i.kind === "edits") as Extract<TranscriptItem, { kind: "edits" }>;
    expect(e.title).toBe("edited 1 file");
    expect(e.files[0]).toMatchObject({ name: "src/lib.rs" });
    expect(e.add).toBeGreaterThan(0);
    expect(e.diff.some((d) => d.kind === "add" && d.sign === "+")).toBe(true);
    expect(e.open).toBe(false);
    const opened = transcript(state("diff-surface"), local({ toggled: new Set([e.key]) })).find((i) => i.kind === "edits") as { open: boolean };
    expect(opened.open).toBe(true);
  });

  it("reasoning is a fold, labelled with how long it took", () => {
    const r = transcript(state("reasoning-folded")).find((i) => i.kind === "reason") as Extract<TranscriptItem, { kind: "reason" }>;
    expect(r.label).toMatch(/^Thought for \d+s$/);
    expect(r.open).toBe(false);
    expect(r.text.length).toBeGreaterThan(0);
  });

  it("a pending prompt is the consent card; settled, it is an event line", () => {
    const all = scenario("ui-consent").steps.flatMap((x) => (x.kind === "event" ? [x.frame] : []));
    const s = storeAt("ui-consent", 6);
    let items = transcript(s.state());
    const card = items.find((i) => i.kind === "consent") as Extract<TranscriptItem, { kind: "consent" }>;
    expect(card.prompt.id).toBe("prompt-1");
    expect(card.queued).toBe(1);
    expect(card.title).toBe("Allow write?");
    expect(card.cmd).toBe("docs/a.md");
    expect(card.detail).toBe("write(./docs/a.md) asks: rule write(./docs/**)");
    expect(kinds(items)).not.toContain("working");
    // The first answered by the user: the second becomes the card.
    s.apply(all[6]!);
    items = transcript(s.state());
    expect(items.find((i) => i.kind === "event")).toMatchObject({ text: "Always allowed · by you · first answer wins", tone: "ok" });
    expect((items.find((i) => i.kind === "consent") as { prompt: { id: string } }).prompt.id).toBe("prompt-2");
    // The second goes to the deadline's fallback.
    for (const f of all.slice(7)) s.apply(f);
    items = transcript(s.state());
    expect(kinds(items)).not.toContain("consent");
    expect(items.filter((i) => i.kind === "event").map((i) => (i as { text: string }).text)).toContain("denied — no answer in 60 s");
  });

  it("marks a card this client answered as waiting for the host's word", () => {
    const items = transcript(storeAt("ui-consent", 6).state(), local({ answering: new Set(["prompt-1"]) }));
    expect(items.find((i) => i.kind === "consent")).toMatchObject({ answering: true });
  });

  it("a cancelled turn ends interrupted, never done", () => {
    const items = transcript(state("cancel-midturn"));
    expect((items.at(-1) as { text: string }).text).toMatch(/^interrupted · /);
  });

  it("a live turn with nothing pending ends with the working line", () => {
    const items = transcript(storeAt("text-only", 2).state());
    expect(items.at(-1)).toMatchObject({ kind: "working", text: "thinking" });
  });

  it("echoes what this client typed when the host sends no echo", () => {
    const s = state("text-only");
    const id = s.turns[0]!.id;
    const items = transcript(s, local({ echoes: new Map([[id, "hello there"]]) }));
    expect(items[0]).toMatchObject({ kind: "user", text: "hello there" });
  });

  it("puts the thread's own nodes after the turns", () => {
    expect(transcript(storeAt("ui-screen", 3).state()).filter((i) => i.kind === "node")).toEqual([{ kind: "node", key: "node:notice-1", id: "notice-1" }]);
  });

  it("words a fallback and another screen's answer", () => {
    expect(settledLine({ id: "p", reason: "", deadline_ms: 30_000, resolved: { answer: "deny", by: "fallback" } })!.text).toBe("denied — no answer in 30 s");
    expect(settledLine({ id: "p", reason: "", deadline_ms: 0, resolved: { answer: "allow-once", by: "phone" } })!.text).toBe("Allowed once · by phone · first answer wins");
    expect(settledLine({ id: "p", reason: "", deadline_ms: 60_000, resolved: { answer: "deny", by: "cancelled" } })).toEqual({ text: "denied — the run was stopped", tone: "warn" });
    expect(pendingPrompts(state("text-only"))).toEqual([]);
  });

  it("a run that says it takes input is steerable; any other run queues", () => {
    const s = state("text-only");
    expect(steerable(s)).toBe(true);
    expect(steerable({ ...s, live: "x" })).toBe(false);
    expect(steerable({ ...s, live: "x", ui: { root: "r", nodes: {}, turns: { x: { steerable: true } } } })).toBe(true);
  });
});
