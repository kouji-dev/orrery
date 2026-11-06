// Decisions 0115 and 0120, from Node: how an agent is first constructed, and what
// a checkpoint rebuilds, are the person's to decide.
//
// - `review-mode` answers the top: what Orrery's default would send, plus one
//   section. It is asked at the start and at each checkpoint, and at each turn
//   boundary with `everyTurn`.
// - `review-summary` answers a compaction, and says what the top holds after it.
//   Its answer comes first: the builder is not asked at that checkpoint.

import { defineExtension } from "@getorrery/ext";

const prose = (message) =>
  (message.content ?? []).filter((b) => b.t === "text").map((b) => b.text).join(" ");

export default defineExtension({
  contextBuilder: {
    name: "review-mode",
    top({ reason, sections, focus }) {
      const mode = { name: "mode", text: `Review only. Change nothing. (asked at ${reason})` };
      return focus ? [...sections, mode, { name: "asked", text: focus }] : [...sections, mode];
    },
  },

  compactor: {
    name: "review-summary",
    compact({ plan, instructions }) {
      const said = plan.messages.map(prose).filter(Boolean).join(" / ").slice(0, 400);
      return {
        summary: `Reviewed so far: ${said}`,
        top: [
          { name: "base", text: "You review code." },
          { name: "mode", text: `Review only, after a compaction. ${instructions ?? ""}`.trim() },
        ],
      };
    },
  },
});
