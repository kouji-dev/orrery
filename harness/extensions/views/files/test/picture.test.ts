// Comments on a picture (decision 0227): the place a press names, where a number stands, whose threads are on it, and
// how the app's picture or the node's is taken.
import { afterEach, describe, expect, it } from "vitest";
import type { Mark } from "@getorrery/app";
import { createDouble, type Double } from "@getorrery/app/testing";
import { isForm, isKept, loadPicture } from "../views/files";
import { BADGE, fit, pinAt, pinsOn, RING, spotOf, whyOff } from "../views/picture";

const SRC = "data:image/png;base64,AAAA";
const KEPT = "C:\\Users\\a\\.orrery\\state\\threads\\pictures\\s-api\\abcdefgh234567ab\\login.png";
let app: Double | undefined;
afterEach(() => app?.uninstall());

describe("a press becomes a percent of the picture", () => {
  const room = { width: 600, height: 400 };

  it("in a wide, a tall and a small one, never drawn over its own pixels", () => {
    expect(fit({ width: 1200, height: 300 }, room)).toEqual({ width: 600, height: 150 });
    expect(fit({ width: 400, height: 1600 }, room)).toEqual({ width: 100, height: 400 });
    expect(fit({ width: 32, height: 16 }, room)).toEqual({ width: 32, height: 16 });
    expect(spotOf({ x: 300, y: 37.5 }, { width: 600, height: 150 })).toEqual({ x: 50, y: 25 });
    expect(spotOf({ x: 33.33, y: 100 }, { width: 100, height: 400 })).toEqual({ x: 33.3, y: 25 });
    expect(spotOf({ x: 8, y: 4 }, { width: 32, height: 16 })).toEqual({ x: 25, y: 25 });
  });

  it("at an edge, and past it", () => {
    expect(spotOf({ x: 0, y: 400 }, room)).toEqual({ x: 0, y: 100 });
    expect(spotOf({ x: -3, y: 9999 }, room)).toEqual({ x: 0, y: 100 });
  });

  it("the number stands up and to the right of its ring, inwards at an edge", () => {
    const mid = pinAt({ x: 50, y: 50 }, room);
    expect(mid.ring).toEqual({ x: 300 - RING / 2, y: 200 - RING / 2 });
    expect([mid.badge.x > 300, mid.badge.y < 200]).toEqual([true, true]);
    for (const spot of [{ x: 100, y: 0 }, { x: 0, y: 0 }, { x: 100, y: 100 }]) {
      const { badge } = pinAt(spot, room);
      expect(badge.x).toBeGreaterThanOrEqual(0);
      expect(badge.y).toBeGreaterThanOrEqual(0);
      expect(badge.x + BADGE).toBeLessThanOrEqual(room.width);
      expect(badge.y + BADGE).toBeLessThanOrEqual(room.height);
    }
  });
});

it("tells the threads of this picture from those of an earlier one of the same file", () => {
  const on = (thread: string, id: string, n: number, state: Mark["state"] = "open"): Mark => ({ thread, state, place: { file: "shots/login.png", picture: { id, x: 1, y: 1, n } }, comments: 1, toSend: 1, by: { kind: "person", label: "You", face: "YO", tone: 0 } });
  const lines: Mark = { ...on("d", "now", 1), place: { file: "shots/login.png", lines: [1, 1] } };
  const all = [on("b", "now", 2), on("a", "now", 1), on("c", "before", 1), on("e", "now", 3, "resolved"), lines];
  expect(pinsOn(all, "now").map((m) => m.thread)).toEqual(["a", "b"]);
  expect(pinsOn(all, undefined)).toEqual([]);
});

it("says why a picture takes no comment", () => {
  const said = "its session runs on another computer: comment on pictures of this computer only";
  expect(whyOff("a.gif", { old: false, session: true })).toContain("png or jpg");
  expect(whyOff("a.png", { old: true, session: true })).toContain("newer Orrery");
  expect(whyOff("a.png", { old: false, session: false, said: "no session is open" })).toContain("start one there");
  expect(whyOff("a.PNG", { old: false, session: true, said })).toBe(said);
});

describe("the picture that is shown", () => {
  it("is the app's, with the id its comments name", async () => {
    const ask = async () => ({ ok: true as const, value: { id: "a1", src: SRC, width: 2, height: 1, file: "a.jpg", kept: false, session: "s-api" } });
    expect(await loadPicture("/p/a.jpg", "s-api", ask)).toEqual({ ok: true, text: "", image: { src: SRC, bytes: 3, id: "a1", file: "a.jpg", size: { width: 2, height: 1 }, kept: false, session: "s-api" } });
  });

  it("is the node's when the app refuses it, with the app's reason", async () => {
    app = createDouble({ answers: { "image /p/a.png": SRC } }).install();
    const ask = async () => ({ ok: false as const, refused: { why: "too large", fix: "Make it smaller" } });
    expect(await loadPicture("/p/a.png", "s-api", ask)).toMatchObject({ ok: true, image: { src: SRC, why: "too large: Make it smaller", session: "s-api" } });
    // An app from before asks nothing, and a gif is never asked about.
    expect(await loadPicture("/p/a.png", "s-api", undefined)).toEqual({ ok: true, text: "", image: { src: SRC, bytes: 3 } });
  });

  it("a copy of the app's that neither gives says what the app said", async () => {
    app = createDouble({}).install();
    expect([isKept(KEPT), isKept("C:\\p\\threads\\pictures\\login.png")]).toEqual([true, false]);
    const refused = { why: "this picture is gone", fix: "Close it" };
    expect(await loadPicture(KEPT, undefined, async () => ({ ok: false as const, refused }))).toEqual({ ok: false, ...refused });
  });

  it("opens with its comments on when it is asked so", () => {
    expect([isForm("comment"), isForm("zoom")]).toEqual([true, false]);
  });
});
