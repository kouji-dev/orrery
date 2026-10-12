import { InjectionToken } from "@angular/core";
import { Channel, invoke } from "@tauri-apps/api/core";
import type { WebSocketCtor } from "@orrery/client";

import { FixtureHarnessBackend, type HarnessFixture } from "./fixture-backend";

/**
 * The ADE's side door to the local `orrery node` (platform plan 05), as the
 * webview sees it. The Tauri half is `src-tauri/src/harness/mod.rs`: the
 * node's HTTP listener sends no CORS headers, so `GET /events` and
 * `POST /control` run on the Rust side and the frames come back over a
 * `Channel`, untouched. Loopback only.
 *
 * Specs and the e2e swap the whole thing for a fixture (no node, no network).
 */

/** Where the local node listens (`harness_node_ensure`). */
export interface NodeEndpoint {
  /** `http://127.0.0.1:<port>`. */
  http: string;
  /** `null` on loopback: the node takes local clients without one. */
  token: string | null;
  fingerprint: string;
  pid: number;
  version: string;
  workspace: string;
  /** Whether the ADE started it just now. */
  started: boolean;
}

/** One row of the node's `sessions.list`. */
export interface NodeSessionRow {
  id: string;
  label?: string;
  clients: number;
  last_seq?: number;
  started_ms: number;
}

/** One message on an events stream. */
export type StreamMsg = { t: "frame"; data: string } | { t: "end"; error: string | null };

export interface HarnessBackend {
  /** The local node, started with `orrery node up` when none answers. */
  ensureNode(workspace?: string | null): Promise<NodeEndpoint>;
  /** The local node if one answers; never starts one. */
  nodeStatus(): Promise<NodeEndpoint | null>;
  /** `POST /control` on the local node. */
  control(base: string, token: string | null, body: unknown): Promise<unknown>;
  /** `GET /events?<query>`; resolves with a stream id once the node accepted. */
  events(base: string, token: string | null, query: string, onMsg: (m: StreamMsg) => void): Promise<number>;
  closeEvents(id: number): Promise<void>;
  /** Start a session on the local node; resolves with its id. */
  newSession(base: string, token: string | null): Promise<string>;
  /** The `WebSocket` a relayed session uses (the global one when absent). */
  readonly WebSocket?: WebSocketCtor;
}

/** The real one: Tauri commands. */
export class TauriHarnessBackend implements HarnessBackend {
  ensureNode(workspace?: string | null): Promise<NodeEndpoint> {
    return invoke<NodeEndpoint>("harness_node_ensure", { workspace: workspace ?? null });
  }
  nodeStatus(): Promise<NodeEndpoint | null> {
    return invoke<NodeEndpoint | null>("harness_node_status");
  }
  control(base: string, token: string | null, body: unknown): Promise<unknown> {
    return invoke("harness_control", { base, token, body });
  }
  events(base: string, token: string | null, query: string, onMsg: (m: StreamMsg) => void): Promise<number> {
    const onFrame = new Channel<StreamMsg>();
    onFrame.onmessage = onMsg;
    return invoke<number>("harness_events", { base, token, query, onFrame });
  }
  async closeEvents(id: number): Promise<void> {
    await invoke("harness_events_close", { id });
  }
  newSession(base: string, token: string | null): Promise<string> {
    return invoke<string>("harness_session_new", { base, token });
  }
}

declare const ngDevMode: boolean | undefined;

/** A fixture a dev build picks up from `window.__ORRERY_HARNESS_FIXTURE__` (the e2e sets it before boot). */
interface HarnessWindow {
  __ORRERY_HARNESS_FIXTURE__?: HarnessFixture;
}

export const HARNESS_BACKEND = new InjectionToken<HarnessBackend>("HARNESS_BACKEND", {
  providedIn: "root",
  factory: () => {
    // `ngDevMode` is false in a production build, so the fixture branch is dropped there.
    if (typeof ngDevMode === "undefined" || ngDevMode) {
      const fixture = typeof window === "undefined" ? undefined : (window as unknown as HarnessWindow).__ORRERY_HARNESS_FIXTURE__;
      if (fixture) return new FixtureHarnessBackend(fixture);
    }
    return new TauriHarnessBackend();
  },
});
