import { describe, expect, it } from "vitest";

import { type KeptPage, keptTranscript, readKept, resumeFrom } from "../src/kept.js";

const turn = (epoch: number, seq: number, payload: unknown) => ({
  epoch,
  seq,
  kind: "turn",
  key: `turn:${seq}`,
  hash: "h",
  at: seq,
  body: { id: `t${seq}`, payload },
});

describe("the three-part cursor (platform decision 0013 §6)", () => {
  it("resumes from the ring within an epoch and replays when it moved", () => {
    expect(resumeFrom({ epoch: 2, frameSeq: 40 }, 2)).toEqual({ since: 40, replay: false });
    expect(resumeFrom({ epoch: 2, frameSeq: 40 }, 3)).toEqual({ replay: true });
    expect(resumeFrom({}, 1)).toEqual({ replay: false });
  });

  it("reads the kept log page by page, after the cursor, never twice", async () => {
    const all = [1, 2, 3, 4, 5].map((s) => turn(s < 4 ? 1 : 2, s, { t: "user", input: { text: `m${s}` } }));
    const asked: (string | undefined)[] = [];
    const page = async (after: string | undefined): Promise<KeptPage> => {
      asked.push(after);
      const from = after ? Number(after.split(",")[1]) : 0;
      const rest = all.filter((e) => e.seq > from);
      const entries = rest.slice(0, 2);
      const more = rest.length > 2;
      return { session_id: "s", machine_id: "m", epoch: 2, lease: "expired", entries, next: more ? { epoch: entries[1]!.epoch, seq: entries[1]!.seq } : null };
    };
    const seen = new Set<string>(["1,1"]);
    const read = await readKept(page, { epoch: 1, entrySeq: 1 }, seen);
    expect(asked).toEqual(["1,1", "1,3"]);
    expect(read.entries.map((e) => e.seq)).toEqual([2, 3, 4, 5]);
    expect(read.cursor).toEqual({ epoch: 2, entrySeq: 5 });
    // A poll after the same point finds nothing new.
    const again = await readKept(page, { epoch: 1, entrySeq: 1 }, seen);
    expect(again.entries).toEqual([]);
  });
});

describe("what a kept log reads as", () => {
  it("draws the person, the model, reasoning and each tool call as it settled", () => {
    const items = keptTranscript([
      { epoch: 1, seq: 1, kind: "branch", key: "branch:b", hash: "h", at: 0, body: {} },
      turn(1, 2, { t: "user", input: { text: "fix the build" } }),
      turn(1, 3, {
        t: "assistant",
        content: [
          { t: "thinking", text: "look first" },
          { t: "text", text: "Reading it." },
          { t: "tool-use", call: "c1", name: "read", input: {} },
        ],
        usage: {},
      }),
      turn(1, 4, { t: "tool-result", call: "c1", ref: { ext: "core", name: "read" }, outcome: { t: "ok" } }),
    ]);
    expect(items.map((i) => (i.role === "tool" ? `tool ${i.name} ${i.ok}` : `${i.role}: ${i.text}`))).toEqual([
      "user: fix the build",
      "thinking: look first",
      "assistant: Reading it.",
      "tool read true",
    ]);
  });
});
