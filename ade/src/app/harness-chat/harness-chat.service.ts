import { Injectable, inject, signal } from "@angular/core";
import { type ChatConnection, sessionConnection } from "@orrery/chat";
import { AguiSession, parseAddress } from "@orrery/client";

import type { ChatTabTarget } from "../models";
import { HARNESS_BACKEND, type NodeEndpoint, type NodeSessionRow } from "./harness-backend";
import { NodeIpcTransport } from "./node-transport";

/** Where the relay is. The token is held in memory only, until device pairing (platform decision 0008) lands. */
export interface RelaySettings {
  /** `wss://relay.example/attach`. */
  url: string;
  token: string;
  /** The machine last attached to, to prefill the picker. */
  machine: string;
}

export type NodeState = "idle" | "starting" | "ready" | "error";

/** A chat's connection, plus the way to hang it up. */
export interface OpenedChat {
  connection: ChatConnection;
  /** `[machine/]session`, as the chat shows it. */
  address: string;
  /** Where it runs, for the chat's header and the rail's "open in". */
  machine: string;
  close(): Promise<void>;
}

const RELAY_KEY = "orrery.harness.relay";

function loadRelay(): RelaySettings {
  try {
    const raw = globalThis.localStorage?.getItem(RELAY_KEY);
    const v = raw ? (JSON.parse(raw) as Partial<RelaySettings>) : {};
    return { url: v.url ?? "", token: "", machine: v.machine ?? "" };
  } catch {
    return { url: "", token: "", machine: "" };
  }
}

/**
 * The harness side of the ADE's chat (platform plan 05): the local node
 * (started when none runs), its sessions, the relay, and opening a session for
 * `orrery-chat`. A remote session is opened the same way and looks the same.
 */
@Injectable({ providedIn: "root" })
export class HarnessChatService {
  private readonly backend = inject(HARNESS_BACKEND);

  readonly node = signal<NodeEndpoint | null>(null);
  readonly nodeState = signal<NodeState>("idle");
  readonly nodeError = signal<string | null>(null);
  readonly sessions = signal<NodeSessionRow[]>([]);
  readonly relay = signal<RelaySettings>(loadRelay());

  private ensuring: Promise<NodeEndpoint | null> | null = null;

  /** The local node: the one running, or one started now (`orrery node up`). */
  ensureLocal(workspace?: string | null): Promise<NodeEndpoint | null> {
    if (this.node()) return Promise.resolve(this.node());
    this.ensuring ??= (async () => {
      this.nodeState.set("starting");
      this.nodeError.set(null);
      try {
        const node = await this.backend.ensureNode(workspace ?? null);
        this.node.set(node);
        this.nodeState.set("ready");
        await this.refreshSessions();
        return node;
      } catch (e) {
        this.nodeState.set("error");
        this.nodeError.set(message(e));
        return null;
      } finally {
        this.ensuring = null;
      }
    })();
    return this.ensuring;
  }

  /** Forget the node (it stopped, or the person asked to retry). */
  resetLocal(): void {
    this.node.set(null);
    this.nodeState.set("idle");
    this.nodeError.set(null);
    this.sessions.set([]);
  }

  /** The node's `sessions.list`. */
  async refreshSessions(): Promise<void> {
    const node = this.node();
    if (!node) return;
    try {
      const answer = (await this.backend.control(node.http, node.token, { t: "sessions.list" })) as { sessions?: NodeSessionRow[] } | null;
      this.sessions.set(answer?.sessions ?? []);
    } catch (e) {
      this.nodeError.set(message(e));
    }
  }

  /** Start a session on the local node; resolves with its id. */
  async startLocalSession(workspace?: string | null): Promise<string> {
    const node = (await this.ensureLocal(workspace)) ?? this.fail();
    const id = await this.backend.newSession(node.http, node.token);
    await this.refreshSessions();
    return id;
  }

  setRelay(patch: Partial<RelaySettings>): void {
    const next = { ...this.relay(), ...patch };
    this.relay.set(next);
    try {
      globalThis.localStorage?.setItem(RELAY_KEY, JSON.stringify({ url: next.url, machine: next.machine }));
    } catch {
      /* private window: the relay is asked again next time */
    }
  }

  /** Open a session for the chat. Throws, saying what is missing, when it cannot. */
  open(target: ChatTabTarget): OpenedChat {
    if (target.via === "local") {
      const node = this.node();
      if (!node) throw new Error("the local node is not running: start it from the picker");
      const session = AguiSession.over(new NodeIpcTransport(this.backend, node.http, node.token));
      return {
        connection: sessionConnection(session, target.address),
        address: target.address,
        machine: "this machine",
        close: () => session.close(),
      };
    }
    const relay = this.relay();
    if (!relay.url) throw new Error("no relay set: enter the relay's address in the picker");
    const address = parseAddress(target.address);
    if (!address.machine) throw new Error(`\`${target.address}\` names no machine: a relayed session is \`machine/session\``);
    const session = AguiSession.connect(
      { kind: "ws", url: relay.url, ...(relay.token ? { token: relay.token } : {}) },
      this.backend.WebSocket ? { WebSocket: this.backend.WebSocket } : {},
    );
    return {
      connection: sessionConnection(session, target.address),
      address: target.address,
      machine: address.machine,
      close: () => session.close(),
    };
  }

  private fail(): never {
    throw new Error(this.nodeError() ?? "the local node did not start");
  }
}

export function message(e: unknown): string {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}
