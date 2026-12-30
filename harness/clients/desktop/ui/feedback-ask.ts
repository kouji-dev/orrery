// The action `orrery.feedback` run by an agent (`src/feedback.rs`): the host asks the person here, every time, in the
// confirm dialog (`lifecycle.ts`'s queue), with the kind and the whole message as it will be sent (hidden characters
// written out by the host; a long one scrolls in the dialog). Only a press on Send allows it: Cancel, Esc, a press
// outside and Enter all say no. There is no "always allow".
import { call, on } from "app/orrery.js";
import { say } from "app/state.js";
import { confirm } from "./lifecycle.js";
import type { Question } from "./bits.js";

/** What the host asks: the ask's id, the kind, the message as shown. */
export interface FeedbackAsk {
  id: number;
  kind: string;
  shown: string;
}

/** The question for one ask; `answer` gets the person's yes or no. */
export function feedbackQuestion(a: FeedbackAsk, answer: (allow: boolean) => void): Question {
  return {
    title: "Send this feedback to Orrery's makers?",
    text: `An agent asks to send it. Kind: ${a.kind}\n\n${a.shown}\n\nSent with it: Orrery's version and your system's name. Nothing is sent unless you press Send.`,
    yes: "Send",
    act: () => answer(true),
    no: () => answer(false),
  };
}

/** Shows each ask the host sends, and tells the host this window can ask. */
export function watchFeedbackAsks() {
  on("feedback.ask", (a: FeedbackAsk) =>
    confirm({
      caller: true,
      ...feedbackQuestion(a, (allow) =>
        void call<{ ok: boolean }>("feedback", { op: "answer", id: a.id, allow }).then(
          (r) => {
            if (allow && !r?.ok) say("✗ Too late: the agent's question had ended, so nothing was sent. Ask the agent to run it again.");
          },
          () => undefined,
        ),
      ),
    }),
  );
  void call("feedback", { op: "asker" }).catch(() => undefined);
}
