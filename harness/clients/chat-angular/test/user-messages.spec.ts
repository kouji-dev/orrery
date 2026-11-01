/**
 * The person's messages (harness decision 0053): every prompt is on the
 * session's stream as `orrery.user.message`, so a second client, a late
 * joiner and a resumed session show what was asked — and the client that
 * sent it draws it once, its own echo matched to it.
 */

import { describe, expect, it } from "vitest";

import { type Frame, USER_MESSAGE } from "@getorrery/client";

import { ChatState, FixtureConnection } from "../src/public-api";
import { Script } from "./script";

function userMessage(s: Script, run: string, text: string, attachments: unknown[] = []): Script {
  return s.ev({ type: "CUSTOM", name: USER_MESSAGE, value: { id: `${run}:user`, role: "user", content: text, run_id: run, attachments, steer: false } });
}

function turn(s: Script, run: string, text: string, answer: string): Script {
  return userMessage(s, run, text).started(run).say(`${run}:m`, answer).finished(run);
}

const users = (state: ChatState) =>
  state
    .items()
    .filter((i) => i.kind === "user")
    .map((i) => (i as { text: string }).text);

function fed(frames: readonly Frame[], state = new ChatState(new FixtureConnection([]))): ChatState {
  for (const f of frames) state.apply(f);
  return state;
}

describe("the person's messages", () => {
  it("a message another client sent is drawn, with its files", () => {
    const s = new Script();
    userMessage(s, "t1", "look at this", [{ type: "image", filename: "shot.png" }]).started("t1").say("t1:m", "A screenshot.").finished("t1");
    const state = fed(s.frames);
    expect(users(state)).toEqual(["look at this"]);
    const item = state.items().find((i) => i.kind === "user") as { files?: readonly string[] };
    expect(item.files).toEqual(["shot.png"]);
  });

  it("history replays every prompt before its answer, each once and in order", () => {
    const s = new Script();
    turn(s, "t1", "first question", "first answer");
    turn(s, "t2", "second question", "second answer");
    const state = fed(s.frames);
    expect(users(state)).toEqual(["first question", "second question"]);
    const kinds = state.items().filter((i) => i.kind === "user" || i.kind === "asst").map((i) => i.kind);
    expect(kinds).toEqual(["user", "asst", "user", "asst"]);
  });

  it("the sender's own message is drawn once", async () => {
    const conn = new FixtureConnection([]);
    const state = new ChatState(conn);
    await state.send("hello");
    expect(conn.sent).toEqual([{ t: "submit", text: "hello" }]);
    const s = new Script();
    turn(s, "t1", "hello", "hi there");
    fed(s.frames, state);
    expect(users(state)).toEqual(["hello"]);
  });

  it("another client's message in between does not take the sender's echo", async () => {
    const conn = new FixtureConnection([]);
    const state = new ChatState(conn);
    await state.send("mine");
    const s = new Script();
    turn(s, "t1", "theirs", "answer one");
    turn(s, "t2", "mine", "answer two");
    fed(s.frames, state);
    expect(users(state)).toEqual(["theirs", "mine"]);
  });
});
