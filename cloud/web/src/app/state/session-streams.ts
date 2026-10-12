import { Injectable, InjectionToken, inject } from "@angular/core";
import { type ChatConnection, sessionConnection } from "@orrery/chat";
import { AguiSession } from "@orrery/client";

/**
 * Where the relay's client endpoint is. The relay (platform plan 02) is in the
 * same binary as the control plane when self-hosted, so the default is this
 * origin's `/relay/attach`; a deployment can point elsewhere with
 * `<meta name="orrery-relay" content="wss://relay.example.dev/attach">`.
 *
 * API gap: cloud/server does not expose the relay URL (nor the relay's client
 * endpoint) yet.
 */
export const RELAY_URL = new InjectionToken<string>("RELAY_URL", {
  providedIn: "root",
  factory: () => {
    const meta = typeof document === "undefined" ? null : document.querySelector('meta[name="orrery-relay"]');
    const fromMeta = meta?.getAttribute("content");
    if (fromMeta) return fromMeta;
    if (typeof location === "undefined") return "ws://127.0.0.1:8787/relay/attach";
    const scheme = location.protocol === "https:" ? "wss" : "ws";
    return `${scheme}://${location.host}/relay/attach`;
  },
});

/** Opens a session's stream for the chat. Swapped for a fixture in specs. */
export interface SessionStreams {
  open(machine: string, session: string): ChatConnection;
}

export const SESSION_STREAMS = new InjectionToken<SessionStreams>("SESSION_STREAMS", {
  providedIn: "root",
  factory: () => inject(RelayStreams),
});

/**
 * A session through the relay, over WebSocket: the relay carries the
 * session's AG-UI stream and nothing else (platform invariant 5). The browser
 * cannot set a header on a WebSocket; the web session cookie goes with the
 * upgrade on the same origin.
 */
@Injectable({ providedIn: "root" })
export class RelayStreams implements SessionStreams {
  private readonly url = inject(RELAY_URL);

  open(machine: string, session: string): ChatConnection {
    const agui = AguiSession.connect(this.url);
    return sessionConnection(agui, `${machine}/${session}`);
  }
}
