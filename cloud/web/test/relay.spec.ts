/** The chat's relay attach, Web Push key decoding and display-currency figures. Pure helpers. */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "../src/app/api/cloud-api";
import { duration, shown, shownMonthly } from "../src/app/lib/format";
import { usageLine } from "../src/app/lib/views";
import { isIos, vapidBytes } from "../src/app/state/pwa";
import type { RelayToken } from "../src/app/state/relay-token";
import { RelayConnection, START_WAIT_MS, explainRelayError, sideText, wsUrl } from "../src/app/state/session-streams";

describe("relay attach", () => {
  it("turns the server's attach_url into a WebSocket URL on this origin", () => {
    expect(wsUrl("ws://localhost:4310", "/relay/attach/m1/s1")).toBe("ws://localhost:4310/relay/attach/m1/s1");
    expect(wsUrl("wss://cloud.example", "relay/attach/m1/s1")).toBe("wss://cloud.example/relay/attach/m1/s1");
    expect(wsUrl("ws://x", "https://relay.example/client/m/s")).toBe("wss://relay.example/client/m/s");
    expect(wsUrl("ws://x", "wss://relay.example/client/m/s")).toBe("wss://relay.example/client/m/s");
  });

  it("says what to do for each refusal", () => {
    const url = "ws://localhost:4310";
    const starting = explainRelayError("ws ws://h/relay/attach/m/s: refused: this node has no session `s`; `sessions.list` names them", url);
    expect(starting).toMatchObject({ retry: "soon", badToken: false });
    expect(starting.message).toMatch(/starting/);

    const offline = explainRelayError("ws ws://h/x: refused: machine `m` is offline (no node of yours is connected to this relay as it): start it there with `orrery node up`", url);
    expect(offline.retry).toBe("soon");
    expect(offline.message).toMatch(/^The machine is offline\. .*orrery node up/);

    const token = explainRelayError("ws ws://h/x: refused: unknown, revoked or expired token", url);
    expect(token).toMatchObject({ badToken: true, retry: "now" });
    // The relay's own words for a refused (or expired, 30 days unused) browser token.
    for (const words of [
      "refused: your client token was not accepted (revoked or expired): sign in again with `orrery login <relay>`",
      "refused: token expired (unused for 30 days): sign in again",
    ]) {
      expect(explainRelayError(`ws ws://h/x: ${words}`, url)).toMatchObject({ badToken: true, retry: "now" });
    }

    const down = explainRelayError("ws ws://h/x: closed before the HelloAck (1006)", url);
    expect(down.retry).toBe("soon");
    expect(down.message).toMatch(/relay is unreachable \(ws:\/\/localhost:4310\)/);

    // What a browser says for a relay that is down: an error, with no close code.
    expect(explainRelayError("ws ws://h/x: could not open the WebSocket (refused, unreachable, or a certificate this process does not trust)", url)).toMatchObject({ retry: "soon", message: down.message });
    for (const code of [1001, 1006, 1011, 1012, 1013, 4408, 4429]) {
      expect(explainRelayError(`ws ws://h/x: closed (${code} going away)`, url), String(code)).toMatchObject({ retry: "soon", badToken: false });
    }

    expect(explainRelayError("ws ws://h/x: refused: you may not attach to that machine", url)).toMatchObject({ retry: "never", message: "you may not attach to that machine" });
    // Refusals that pass: the node is cloning, the control plane is restarting.
    for (const why of ["the session `s1` is still being created on this machine (cloning the repository); attach again in a moment", "the relay could not check your token: connection refused"]) {
      expect(explainRelayError(`ws ws://h/x: refused: ${why}`, url)).toEqual({ retry: "soon", message: why, badToken: false });
    }
  });
});

/** The browser's WebSocket, driven by the test. */
class FakeSocket {
  static all: FakeSocket[] = [];
  static get last(): FakeSocket {
    return FakeSocket.all[FakeSocket.all.length - 1]!;
  }
  readyState = 0;
  binaryType = "";
  sent: Record<string, unknown>[] = [];
  private readonly on: Record<string, ((e: unknown) => void)[]> = {};
  constructor(readonly url: string) {
    FakeSocket.all.push(this);
  }
  addEventListener(type: string, f: (e: unknown) => void): void {
    (this.on[type] ??= []).push(f);
  }
  private fire(type: string, e: unknown): void {
    for (const f of this.on[type] ?? []) f(e);
  }
  send(text: string): void {
    this.sent.push(JSON.parse(text) as Record<string, unknown>);
  }
  say(value: unknown): void {
    this.fire("message", { data: JSON.stringify(value) });
  }
  attach(): void {
    this.readyState = 1;
    this.fire("open", {});
    this.say({ protocol: "1.0" });
  }
  refuse(why: string): void {
    this.readyState = 1;
    this.fire("open", {});
    this.say({ refused: why });
  }
  fail(): void {
    this.fire("error", {});
  }
  close(code = 1000): void {
    if (this.readyState === 3) return;
    this.readyState = 3;
    this.fire("close", { code, reason: "" });
  }
}

describe("a live attach that drops", () => {
  const TEN_MINUTES = 10 * 60_000;
  let statuses: { text: string | null; stuck: boolean }[];
  let seen: number[];
  let ended: boolean;
  let conn: RelayConnection;
  let mint: () => Promise<string>;
  let forgotten: number;
  const last = () => statuses[statuses.length - 1];
  const tick = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
  const frame = (seq: number) => ({ seq, type: "RUN_STARTED", threadId: "s1", runId: `t${seq}` });

  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("WebSocket", FakeSocket);
    FakeSocket.all = [];
    statuses = [];
    seen = [];
    ended = false;
    mint = async () => "occ_ticket";
    forgotten = 0;
    const token = { get: () => mint(), forget: () => void (forgotten += 1) } as unknown as RelayToken;
    conn = new RelayConnection(() => "ws://h/relay/attach/m1/s1", token, "m1", "s1", (text, stuck = false) => statuses.push({ text, stuck }));
    void (async () => {
      for await (const f of conn.frames()) seen.push(f.seq!);
      ended = true;
    })();
    await tick();
  });
  afterEach(async () => {
    await conn.close();
    await tick();
    expect(ended).toBe(true);
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("re-attaches after ten healthy minutes, from the last frame seen", async () => {
    FakeSocket.last.attach();
    FakeSocket.last.say(frame(7));
    await tick(TEN_MINUTES);
    FakeSocket.last.close(1006);
    await tick();
    expect(last()).toEqual({ text: "Reconnecting… Lost the relay (ws://h).", stuck: false });
    await tick(1000);
    expect(FakeSocket.all).toHaveLength(2);
    FakeSocket.last.attach();
    await tick();
    expect(FakeSocket.last.sent[0]).toMatchObject({ session: "s1", since: 7 });
    // Attached with nothing new to replay: the line goes all the same.
    expect(last()).toEqual({ text: null, stuck: false });
    FakeSocket.last.say(frame(8));
    await tick();
    expect(seen).toEqual([7, 8]);
  });

  it.each([1000, 1001, 1005, 1012, 1013])("retries close code %i", async (code) => {
    FakeSocket.last.attach();
    await tick(TEN_MINUTES);
    FakeSocket.last.close(code);
    await tick(1000);
    expect(FakeSocket.all).toHaveLength(2);
    expect(last()!.stuck).toBe(false);
  });

  it("asks for a new ticket at every dial: the relay takes one once", async () => {
    FakeSocket.last.refuse("this machine has no session `s1` and is not creating one (waited 10s)");
    await tick(1000);
    expect(FakeSocket.all).toHaveLength(2);
    expect(forgotten).toBe(2);
  });

  it("waits out a session the machine is still creating, past 90 s", async () => {
    for (let i = 0; i < 5; i++) {
      await tick(45_000);
      FakeSocket.last.refuse("the session `s1` is still being created on this machine (cloning the repository); attach again in a moment");
      await tick();
      expect(last()!.stuck).toBe(false);
      await tick(8000);
    }
    expect(FakeSocket.all).toHaveLength(6);
  });

  it("holds a message typed during a drop for the next attach; leaving says it was not sent", async () => {
    FakeSocket.last.attach();
    await tick();
    FakeSocket.last.close(1006);
    await tick();
    const sent = conn.submit("hello").catch(() => undefined);
    await tick(1000);
    FakeSocket.last.attach();
    await tick();
    const request = FakeSocket.last.sent[1]!;
    expect(request).toMatchObject({ t: "turn.submit", input: { text: "hello" } });
    FakeSocket.last.say({ t: "reply", reqId: request["id"], ok: true, value: { turn: "t1" } });
    expect(await sent).toBe("t1");

    FakeSocket.last.close(1006);
    await tick();
    const lost = expect(conn.submit("again")).rejects.toThrow("send it again");
    await conn.close();
    await lost;
  });

  it("does not retry a refusal on its own; Reconnect does", async () => {
    FakeSocket.last.refuse("you may not attach to that machine");
    await tick();
    expect(last()).toEqual({ text: "Not connected. you may not attach to that machine", stuck: true });
    window.dispatchEvent(new Event("online"));
    await tick(TEN_MINUTES);
    expect(FakeSocket.all).toHaveLength(1);
    conn.reconnect();
    await tick();
    expect(FakeSocket.all).toHaveLength(2);
  });

  it("gives up 90 s after the drop, keeps the stream open, and dials at once when the network is back", async () => {
    FakeSocket.last.attach();
    await tick(TEN_MINUTES);
    FakeSocket.last.close(1006);
    for (let t = 0; t < START_WAIT_MS + 20_000 && !last()?.stuck; t += 500) {
      await tick(500);
      if (FakeSocket.last.readyState === 0) FakeSocket.last.fail();
    }
    await tick();
    expect(last()).toMatchObject({ stuck: true });
    expect(last()!.text).toMatch(/^Not connected\. The relay is unreachable/);
    expect(ended).toBe(false);
    const dials = FakeSocket.all.length;
    await tick(TEN_MINUTES);
    expect(FakeSocket.all).toHaveLength(dials);
    window.dispatchEvent(new Event("online"));
    await tick();
    expect(FakeSocket.all).toHaveLength(dials + 1);
  });

  it("waits out a relay ticket the network could not fetch; a refused one stops", async () => {
    FakeSocket.last.attach();
    mint = async () => {
      throw new Error("No relay ticket for this session: unreachable", { cause: new ApiError(0, "unreachable", "unreachable") });
    };
    FakeSocket.last.close(1006);
    await tick(3000);
    expect(last()!.stuck).toBe(false);
    mint = async () => {
      throw new Error("No relay ticket for this session: machine not found", { cause: new ApiError(404, "not_found", "machine not found") });
    };
    await tick(8000);
    expect(last()).toEqual({ text: "Not connected. No relay ticket for this session: machine not found", stuck: true });
  });
});

describe("installing on iOS", () => {
  it("knows an iPhone and an iPad that calls itself a Mac", () => {
    expect(isIos("Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) Safari/604.1", 5)).toBe(true);
    expect(isIos("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605.1.15", 5)).toBe(true);
    expect(isIos("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605.1.15", 0)).toBe(false);
    expect(isIos("Mozilla/5.0 (Linux; Android 15) Chrome/140 Mobile", 5)).toBe(false);
  });
});

describe("a changed file's sides", () => {
  it("refuses a staged side from a node that ignored base, and reads line ends as LF", () => {
    expect(sideText({ text: "a\r\nb\r\n", base: true }, true)).toBe("a\nb\n");
    expect(sideText({ text: "a\r\n" }, false)).toBe("a\n");
    expect(() => sideText({ text: "same as disk" }, true)).toThrow(/too old .* update orrery/);
  });
});

describe("web push", () => {
  it("decodes a base64url VAPID key", () => {
    const bytes = vapidBytes("BAEC_w");
    expect([...bytes]).toEqual([4, 1, 2, 255]);
  });
});

describe("display currency", () => {
  it("shows the server's converted figure, marked when approximate, else the EUR amount", () => {
    expect(shown({ currency: "USD", cents: 902, rate: 1.08, approximate: true }, 835)).toBe("≈$9.02");
    expect(shown({ currency: "EUR", cents: 835, rate: 1, approximate: false }, 835)).toBe("€8.35");
    expect(shown(undefined, 835)).toBe("€8.35");
    expect(shownMonthly({ currency: "JPY", cents: 1353, rate: 162, approximate: true }, 835)).toBe("≈¥1353/mo");
    expect(shown({ currency: "CHF", cents: 793, rate: 0.95, approximate: true }, 835)).toBe("≈CHF 7.93");
  });

  it("formats uptime and session usage", () => {
    expect(duration(93_600)).toBe("1d 2h");
    expect(duration(3_900)).toBe("1h 5m");
    expect(duration(null)).toBe("—");
    expect(usageLine({ tokens: { input: 12_400, output: 3_000 }, cost_usd: 0.083 })).toBe("12.4k in · 3k out · $0.08");
    expect(usageLine({})).toBe("");
  });
});
