/** The chat's relay attach, Web Push key decoding and display-currency figures. Pure helpers. */
import { describe, expect, it } from "vitest";

import { duration, shown, shownMonthly } from "../src/app/lib/format";
import { usageLine } from "../src/app/lib/views";
import { vapidBytes } from "../src/app/state/pwa";
import { explainRelayError, sideText, wsUrl } from "../src/app/state/session-streams";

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

    expect(explainRelayError("ws ws://h/x: refused: you may not attach to that machine", url)).toMatchObject({ retry: "never", message: "you may not attach to that machine" });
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
