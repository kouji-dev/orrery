import { Injectable, inject, signal } from "@angular/core";
import { type ChatConnection, type Reattach, sessionConnection } from "@orrery/chat";
import { AGUI_PROTOCOL_VERSION, AguiSession, type Moved, WebSocketTransport, parseAddress, resumeFrom } from "@orrery/client";

import { CloudService } from "../cloud/cloud.service";

import type { ChatTabTarget } from "../models";
import { HARNESS_BACKEND, type NewSession, type NewSessionAsk, type NodeEndpoint, type NodeSessionRow } from "./harness-backend";
import { NodeIpcTransport } from "./node-transport";

export type NodeState = "idle" | "starting" | "ready" | "error";

/** A chat's connection, plus the way to hang it up. */
/** How a chat is opened. */
export interface OpenOptions {
  /**
   * The session's epoch moved while the stream was down (a handoff, a node replaced): the frames
   * held are partial. The chat stops; this redraws it from scratch (decision 0013 §6).
   */
  onReplay?: () => void;
}

export interface OpenedChat {
  connection: ChatConnection;
  /** `[machine/]session`, as the chat shows it. */
  address: string;
  /** Where it runs, for the chat's header and the rail's "open in". */
  machine: string;
  /** The session underneath (the deck watches it for prompts). */
  session: AguiSession;
  close(): Promise<void>;
}

function reqId(): string {
  return globalThis.crypto?.randomUUID?.() ?? `req-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

/**
 * The harness side of the ADE's chat (platform plan 05): the local node
 * (started when none runs), its sessions, and opening a session for
 * `orrery-chat` — on this machine over IPC, or on another one through the
 * relay with the sign-in `CloudService` holds. A remote session is opened the
 * same way and looks the same.
 *
 * Imported only from lazily loaded code (the chat panel, the deck's
 * watchers): `@orrery/client` stays out of the initial bundle.
 */
@Injectable({ providedIn: "root" })
export class HarnessChatService {
  private readonly backend = inject(HARNESS_BACKEND);
  private readonly cloud = inject(CloudService);

  readonly node = signal<NodeEndpoint | null>(null);
  readonly nodeState = signal<NodeState>("idle");
  readonly nodeError = signal<string | null>(null);
  readonly sessions = signal<NodeSessionRow[]>([]);

  private ensuring: Promise<NodeEndpoint | null> | null = null;

  /**
   * The local node: the one running, or one started now (`orrery node up`).
   * A node remembered from earlier is asked again first: it may have stopped
   * or been restarted on another port since (`orrery node down` / `up`, a
   * crash), and a stale address only fails later, at `POST /control`.
   */
  ensureLocal(workspace?: string | null): Promise<NodeEndpoint | null> {
    this.ensuring ??= (async () => {
      try {
        if (this.node() && (await this.stillRunning())) return this.node();
        this.nodeState.set("starting");
        this.nodeError.set(null);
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

  /** The local node if one already runs; never starts one (the deck asks this). */
  async localIfRunning(): Promise<NodeEndpoint | null> {
    return (await this.stillRunning()) ? this.node() : null;
  }

  /**
   * Ask `node.json` again and keep what it says: the node now answering
   * (another port after a restart), or none (forgotten, so the picker offers
   * to start one). True when a node answers.
   */
  private async stillRunning(): Promise<boolean> {
    let live: NodeEndpoint | null = null;
    try {
      live = await this.backend.nodeStatus();
    } catch {
      live = null;
    }
    if (!live) {
      if (this.node()) this.resetLocal();
      return false;
    }
    const known = this.node();
    if (!known || known.http !== live.http || known.pid !== live.pid) {
      this.node.set({ ...live, started: false });
      this.nodeState.set("ready");
      if (known) await this.refreshSessions();
    }
    return true;
  }

  /** One file of a local session's workspace against its HEAD (the changes review). */
  fileDiff(workspace: string, path: string): Promise<{ old: string; new: string }> {
    return this.backend.fileDiff(workspace, path);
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

  /** Start a session on the local node, in `ask.repo` when the node takes it (`sessions.new`). */
  async startLocalSession(ask: NewSessionAsk = {}): Promise<NewSession> {
    const node = (await this.ensureLocal(ask.repo)) ?? this.fail();
    const made = await this.backend.newSession(node.http, node.token, ask);
    await this.refreshSessions();
    return made;
  }

  /**
   * Start a session on another machine, through the relay: `sessions.new`
   * on `/client/<machine>`. A node without it refuses; then the old way, a
   * `Hello` naming the session `new`, and the id is the one `sessions.list`
   * gained.
   */
  async startRelaySession(machine: string, ask: NewSessionAsk = {}): Promise<NewSession> {
    const ticket = await this.backend.relayTicket(machine, null);
    const ws = this.backend.WebSocket ? { WebSocket: this.backend.WebSocket } : {};
    const t = new WebSocketTransport({ url: ticket.url, token: ticket.token, ...ws });
    try {
      await t.connect({ format: "json", protocol: AGUI_PROTOCOL_VERSION, machine });
      let refused: unknown = null;
      try {
        const v = (await t.send({ t: "sessions.new", id: reqId(), repo: ask.repo ?? null, branch: ask.branch ?? null, agent: ask.agent ?? null, prompt: ask.prompt ?? null })) as Partial<NewSession> | null;
        if (v?.id) return { id: v.id, machine: v.machine ?? machine, repo: v.repo ?? null, branch: v.branch ?? null, prompted: !!ask.prompt?.trim() };
      } catch (e) {
        // An older node does not know `sessions.new`: fall back to the list
        // diff. A node that knows it and refused (a repository that is not
        // one, say) is kept: when the fallback fails too, the person reads
        // the node's own reason, not the fallback's.
        refused = e;
      }
      try {
        return await this.listDiffSession(t, machine);
      } catch (e) {
        throw refused ? new Error(`\`${machine}\` did not start the session: ${message(refused)}`) : e;
      }
    } finally {
      await t.close();
    }
  }

  /** `sessions.new` on a node too old for it: open `new`, the id is the one `sessions.list` gained. */
  private async listDiffSession(t: WebSocketTransport, machine: string): Promise<NewSession> {
    const ws = this.backend.WebSocket ? { WebSocket: this.backend.WebSocket } : {};
    const ids = async (): Promise<string[]> => (((await t.send({ t: "sessions.list", id: reqId() })) as { sessions?: { id: string }[] } | null)?.sessions ?? []).map((s) => s.id);
    const before = await ids();
    const fresh = await this.backend.relayTicket(machine, "new");
    const opener = new WebSocketTransport({ url: fresh.url, token: fresh.token, ...ws });
    await opener.connect({ format: "json", protocol: AGUI_PROTOCOL_VERSION, machine, session: "new" });
    const after = await ids();
    await opener.close();
    const id = after.find((x) => !before.includes(x));
    if (!id) throw new Error(`\`${machine}\` started a session but \`sessions.list\` does not name it`);
    return { id, machine, repo: null, branch: null, prompted: false };
  }

  /**
   * Open a session for the chat. Throws, saying what is missing, when it cannot. A stream that
   * drops is attached again by itself from the last frame seen, with the backoff (plan 14 step 6).
   */
  async open(target: ChatTabTarget, since?: number, options: OpenOptions = {}): Promise<OpenedChat> {
    if (target.via === "local") {
      const node = this.node();
      if (!node) throw new Error("the local node is not running: start it from the picker");
      const session = AguiSession.over(new NodeIpcTransport(this.backend, node.http, node.token));
      const connection = sessionConnection(session, target.address, since, (moved) => this.follow(moved), this.reattach(target, target.address, options));
      return { connection, address: target.address, machine: "this machine", session, close: () => connection.close?.() ?? session.close() };
    }
    const address = parseAddress(target.address);
    if (!address.machine) throw new Error(`\`${target.address}\` names no machine: a relayed session is \`machine/session\``);
    const session = await this.relaySession(address.machine, address.session);
    const connection = sessionConnection(session, target.address, since, (moved) => this.follow(moved), this.reattach(target, address.session, options));
    return { connection, address: target.address, machine: target.machineName ?? address.machine, session, close: () => connection.close?.() ?? session.close() };
  }

  private async relaySession(machine: string, session: string): Promise<AguiSession> {
    const ticket = await this.backend.relayTicket(machine, session);
    return AguiSession.connect({ kind: "ws", url: ticket.url, token: ticket.token }, this.backend.WebSocket ? { WebSocket: this.backend.WebSocket } : {});
  }

  /**
   * How a dropped stream comes back (decisions 0013 §6, 0018): a fresh session on the same
   * writer, from the last frame seen; within the epoch the chat was opened in. Another epoch:
   * `onReplay` redraws from scratch. A session gone, or a machine gone offline (the kept view
   * takes over): stop. Anything else throws, and is tried again after the backoff.
   */
  private reattach(target: ChatTabTarget, id: string, options: OpenOptions): Reattach {
    const epochAtOpen = this.cloud.epochs()[id];
    return async (since) => {
      if (resumeFrom({ epoch: epochAtOpen, frameSeq: since }, this.cloud.epochs()[id]).replay) {
        options.onReplay?.();
        return null;
      }
      if (target.via === "local") {
        const node = (await this.localIfRunning()) ?? (await this.ensureLocal());
        if (!node) throw new Error("the local node is not back yet");
        await this.refreshSessions();
        if (!this.sessions().some((r) => r.id === id)) return null;
        return AguiSession.over(new NodeIpcTransport(this.backend, node.http, node.token));
      }
      const { machine } = parseAddress(target.address);
      await this.cloud.refresh();
      if (this.cloud.machineById().get(machine!)?.presence === "offline") return null;
      return this.relaySession(machine!, id);
    };
  }

  /**
   * The session moved to another machine (platform decision 0014): the same
   * id there, through the relay, with a ticket for it. `null` without a
   * sign-in: the chat keeps the move's line and stops.
   */
  private async follow(moved: Moved): Promise<AguiSession | null> {
    try {
      const ticket = await this.backend.relayTicket(moved.machine, moved.session);
      return AguiSession.connect({ kind: "ws", url: ticket.url, token: ticket.token }, this.backend.WebSocket ? { WebSocket: this.backend.WebSocket } : {});
    } catch {
      return null;
    }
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
