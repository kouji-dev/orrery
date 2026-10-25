import type { KeptPage } from "@orrery/client";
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
  /** What it has cost so far (USD), off its footer; `null` when the provider does not price it. */
  cost_usd?: number | null;
  /** How full its context window is, 0–100, off its footer; `null` when the host knows no limit. */
  ctx_pct?: number | null;
  /** What it is doing: `idle`, `running`, `waiting`, `done`, `failed`, `hibernated`. */
  state?: string;
  /** The repository it was started on (`sessions.new { repo }`): what it is about, not its worktree. */
  repo?: { repo: string; branch: string; workspace: string } | null;
  /** The node's own session, opened when it started (where a bare `attach` lands). */
  default?: boolean;
}

/** What `harness_session_new` answers: the node's `sessions.new` reply, or the list-diff fallback (id only). */
export interface NewSession {
  id: string;
  machine?: string | null;
  repo?: string | null;
  branch?: string | null;
  /** The node took the first prompt itself (`sessions.new` with a `prompt`); the fallback cannot. */
  prompted?: boolean;
}

/** What a new session is asked for (`sessions.new`). */
export interface NewSessionAsk {
  repo?: string | null;
  branch?: string | null;
  agent?: string | null;
  prompt?: string | null;
}

/** Whether the ADE is signed in to Orrery Cloud (`cloud_status`; never the token). */
export interface CloudStatus {
  signedIn: boolean;
  relayUrl?: string | null;
  cloudUrl?: string | null;
  accountId?: string | null;
  /** The ADE's node home is joined to this same Cloud (platform decision 0023). */
  joined?: boolean;
  /** A dev build: "Use this computer" is yes without asking. */
  devBuild?: boolean;
}

/** One message on the Cloud event stream (`cloud_events`): raw `text/event-stream` text, then the end. */
export type CloudEventMsg = { t: "chunk"; data: string } | { t: "end"; error: string | null };

/** What `POST /sessions/:id/continue` answers (platform decision 0023 §4). */
export interface CloudContinue {
  action: "attach" | "powering_on" | "start_node" | string;
  machine_id: string;
  instance_id?: string | null;
  /** `start_node`: the command to run on that computer. */
  command?: string | null;
}

/** The signed-in Cloud account (`cloud_me` → `GET /me`), the fields the ADE uses. */
export interface CloudAccount {
  id?: string;
  name?: string | null;
  github_login?: string | null;
  email?: string | null;
}

/** A started device-code sign-in (`cloud_login_start`). */
export interface LoginStart {
  userCode: string;
  verificationUri: string;
  verificationUriComplete?: string | null;
  expiresIn: number;
  interval: number;
  deviceCode: string;
  cloudUrl: string;
}

/** One poll (`cloud_login_poll`). */
export interface LoginPoll {
  state: "pending" | "slow_down" | "denied" | "expired" | "signed_in";
  message?: string | null;
}

/** A machine on the account (`GET /machines`, cloud/server/README.md). */
export interface CloudMachine {
  id: string;
  name: string;
  kind?: string;
  os?: string | null;
  presence: "online" | "offline" | "needs";
  repos?: string[];
  active_sessions?: number;
  /** When Cloud last heard from it (Unix seconds): "offline since …". */
  last_seen_at?: number | null;
}

/** A move as Orrery Cloud reports it (`POST|GET /sessions/:id/handoff`, platform decision 0014). */
export interface CloudHandoff {
  state: "asked" | "ready" | "claimed" | "done" | "failed" | string;
  step?: string | null;
  error?: string | null;
  code?: string | null;
  target: { machine_id: string; name: string };
  detail?: { files?: string[] } | null;
}

/** A session summary (`GET /sessions`). */
export interface CloudSession {
  machine_id: string;
  id: string;
  title?: string | null;
  repo?: string | null;
  agent?: string | null;
  state: "running" | "waiting" | "done" | "failed" | "idle" | string;
  needs_you?: boolean;
  updated_at?: number;
  /** What the session has cost so far, as its node's heartbeat reported it. */
  cost_usd?: number | null;
  /** How full its context window is, 0–100, as its node's heartbeat reported it. */
  ctx_pct?: number | null;
  /** Entries its node had not pushed to Cloud yet (platform decision 0013): "n not synced". */
  unsynced?: number | null;
}

/** Where the relay's socket for one `machine[/session]` is, and the token for its `Hello` (`cloud_relay_ticket`). */
export interface RelayTicket {
  url: string;
  token: string;
}

/** One provider kind this machine's harness can set up (`orrery --json providers`; never the fixture). */
export interface ProviderKind {
  /** The name `orrery providers add` takes: `anthropic`, `ollama`. */
  id: string;
  kind: string;
  label: string;
  /** Where its key comes from, in the harness's words (`not needed`, `none`, `ANTHROPIC_API_KEY`…). */
  key: string;
  setUp: boolean;
  inUse: boolean;
  /** The environment variables it reads a key from. */
  reads: string[];
}

/** This machine's providers (`harness_providers`): the kinds, and `[providers] default` if one is set. */
export interface ProvidersState {
  kinds: ProviderKind[];
  default: string | null;
}

/** A provider set up on this machine (`harness_provider_set` → `orrery providers add <kind> --use …`). */
export interface ProviderAsk {
  kind: string;
  /** The key itself, or `$VAR` (the file then holds only the name). */
  apiKey?: string | null;
  /** `baseUrl`: where an endpoint provider listens (`openai-compat`, `vllm`; `ollama` when not local). */
  baseUrl?: string | null;
  model?: string | null;
  /** `providers.<kind>.reasoning` (harness decision 0049): off, low, medium, high. */
  reasoning?: string | null;
  /** Ask the provider for its models with the key before saving (default true). */
  verify?: boolean;
}

/** What the user config holds after `harness_provider_set`, read back from it. */
export interface ProviderSaved {
  default: string;
  model: string | null;
  reasoning: string | null;
  /** Whether `apiKey` is in the file (never its value). */
  hasKey: boolean;
  /** The user layer's file. */
  file: string;
}

/**
 * An events stream the node accepted: its id, and the node's connection for it
 * (`x-orrery-conn`, harness decision 0058; `null` from a node too old to say).
 */
export interface EventsOpened {
  id: number;
  conn: number | null;
}

/** One message on an events stream. */
export type StreamMsg = { t: "frame"; data: string } | { t: "end"; error: string | null };

export interface HarnessBackend {
  /** The local node, started with `orrery node up` when none answers. */
  ensureNode(workspace?: string | null): Promise<NodeEndpoint>;
  /** The local node if one answers; never starts one. */
  nodeStatus(): Promise<NodeEndpoint | null>;
  /**
   * `POST /control` on the local node. `conn` (an [`EventsOpened`]'s) makes it
   * that subscription's request: without it the node refuses a consent answer
   * or an answer to a question (harness decision 0058).
   */
  control(base: string, token: string | null, body: unknown, conn?: number | null): Promise<unknown>;
  /** `GET /events?<query>`; resolves with the stream's id and connection once the node accepted. */
  events(base: string, token: string | null, query: string, onMsg: (m: StreamMsg) => void): Promise<EventsOpened>;
  closeEvents(id: number): Promise<void>;
  /** Start a session on the local node (`sessions.new`, or the list-diff fallback). */
  newSession(base: string, token: string | null, ask?: NewSessionAsk): Promise<NewSession>;
  /** Orrery Cloud: the sign-in (`ade/src-tauri/src/cloud`). */
  cloudStatus(): Promise<CloudStatus>;
  cloudLoginStart(relay: string, cloud?: string | null): Promise<LoginStart>;
  cloudLoginPoll(relay: string, cloudUrl: string, deviceCode: string): Promise<LoginPoll>;
  cloudLogout(): Promise<void>;
  cloudMachines(): Promise<{ machines: CloudMachine[] }>;
  cloudSessions(): Promise<{ sessions: CloudSession[] }>;
  /**
   * One page of a session Orrery Cloud keeps (`GET /sessions/:id/log?after=<epoch>,<seq>`,
   * platform decision 0013): what an offline machine's session is read from. Absent: an older ADE side.
   */
  cloudSessionLog?(session: string, after?: string): Promise<KeptPage>;
  /** Ask Orrery Cloud to move a session to `to` (platform decision 0014). Absent: an older ADE side. */
  cloudHandoff?(session: string, to: string): Promise<CloudHandoff>;
  /** Where that move stands. */
  cloudHandoffStatus?(session: string): Promise<CloudHandoff>;
  /** `GET /me`: the signed-in account. Absent: the chat names the person by the OS user. */
  cloudMe?(): Promise<{ account?: CloudAccount | null }>;
  /** The person logged in to this computer (`USERNAME` / `USER`); null when unknown. */
  osUserName?(): Promise<string | null>;
  /** Whether Orrery Cloud gives `machine` a default provider (account or machine layer). Absent: unknown. */
  cloudMachineHasProvider?(machine: string): Promise<boolean>;
  relayTicket(machine: string, session?: string | null): Promise<RelayTicket>;
  /**
   * `GET /events` on Orrery Cloud (platform decision 0024), resuming after `lastEventId`.
   * Resolves with the stream's id once Cloud accepted; a refusal is the error
   * (`unauthorized: …`). Absent: an older ADE side (the fleet keeps polling).
   */
  cloudEvents?(lastEventId: string | null, onMsg: (m: CloudEventMsg) => void): Promise<number>;
  cloudEventsClose?(id: number): Promise<void>;
  /** "Use this computer as a machine in Cloud": join the ADE's node home, restart its node. True when it joined now. */
  cloudJoinThisComputer?(): Promise<boolean>;
  /** `POST /sessions/:id/continue`. */
  cloudSessionContinue?(session: string): Promise<CloudContinue>;
  /**
   * One file of a local session's workspace against its HEAD (`harness_file_diff`):
   * the old and new text the changes review diffs. This machine only.
   */
  fileDiff(workspace: string, path: string): Promise<{ old: string; new: string }>;
  /**
   * This machine's providers, through its harness CLI (`orrery providers`,
   * `orrery config explain providers.default`). Fails with `harness_missing: …`
   * when there is no harness.
   */
  providers(): Promise<ProvidersState>;
  /**
   * Set a provider up on this machine and make it the one in use: `orrery
   * providers add <kind> --use …` writes the user layer's keys, then reads
   * them back (harness decision 0003).
   */
  setProvider(ask: ProviderAsk): Promise<ProviderSaved>;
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
  control(base: string, token: string | null, body: unknown, conn?: number | null): Promise<unknown> {
    return invoke("harness_control", { base, token, conn: conn ?? null, body });
  }
  events(base: string, token: string | null, query: string, onMsg: (m: StreamMsg) => void): Promise<EventsOpened> {
    const onFrame = new Channel<StreamMsg>();
    onFrame.onmessage = onMsg;
    return invoke<EventsOpened>("harness_events", { base, token, query, onFrame });
  }
  async closeEvents(id: number): Promise<void> {
    await invoke("harness_events_close", { id });
  }
  newSession(base: string, token: string | null, ask: NewSessionAsk = {}): Promise<NewSession> {
    return invoke<NewSession>("harness_session_new", {
      base,
      token,
      repo: ask.repo ?? null,
      branch: ask.branch ?? null,
      agent: ask.agent ?? null,
      prompt: ask.prompt ?? null,
    });
  }
  cloudStatus(): Promise<CloudStatus> {
    return invoke<CloudStatus>("cloud_status");
  }
  cloudLoginStart(relay: string, cloud?: string | null): Promise<LoginStart> {
    return invoke<LoginStart>("cloud_login_start", { relay, cloud: cloud ?? null });
  }
  cloudLoginPoll(relay: string, cloudUrl: string, deviceCode: string): Promise<LoginPoll> {
    return invoke<LoginPoll>("cloud_login_poll", { relay, cloudUrl, deviceCode });
  }
  async cloudLogout(): Promise<void> {
    await invoke("cloud_logout");
  }
  cloudMachines(): Promise<{ machines: CloudMachine[] }> {
    return invoke("cloud_machines");
  }
  cloudSessionLog(session: string, after?: string): Promise<KeptPage> {
    return invoke("cloud_session_log", { session, after: after ?? null });
  }
  cloudHandoff(session: string, to: string): Promise<CloudHandoff> {
    return invoke("cloud_session_handoff", { session, to });
  }
  cloudHandoffStatus(session: string): Promise<CloudHandoff> {
    return invoke("cloud_session_handoff_status", { session });
  }
  cloudSessions(): Promise<{ sessions: CloudSession[] }> {
    return invoke("cloud_sessions");
  }
  cloudMe(): Promise<{ account?: CloudAccount | null }> {
    return invoke("cloud_me");
  }
  osUserName(): Promise<string | null> {
    return invoke<string | null>("os_user_name");
  }
  cloudMachineHasProvider(machine: string): Promise<boolean> {
    return invoke("cloud_machine_has_provider", { machine });
  }
  relayTicket(machine: string, session?: string | null): Promise<RelayTicket> {
    return invoke<RelayTicket>("cloud_relay_ticket", { machine, session: session ?? null });
  }
  cloudEvents(lastEventId: string | null, onMsg: (m: CloudEventMsg) => void): Promise<number> {
    const onChunk = new Channel<CloudEventMsg>();
    onChunk.onmessage = onMsg;
    return invoke<number>("cloud_events", { lastEventId, onChunk });
  }
  async cloudEventsClose(id: number): Promise<void> {
    await invoke("cloud_events_close", { id });
  }
  cloudJoinThisComputer(): Promise<boolean> {
    return invoke<boolean>("cloud_join_this_computer");
  }
  cloudSessionContinue(session: string): Promise<CloudContinue> {
    return invoke<CloudContinue>("cloud_session_continue", { session });
  }

  fileDiff(workspace: string, path: string): Promise<{ old: string; new: string }> {
    return invoke<{ old: string; new: string }>("harness_file_diff", { workspace, path });
  }

  providers(): Promise<ProvidersState> {
    return invoke<ProvidersState>("harness_providers");
  }

  setProvider(ask: ProviderAsk): Promise<ProviderSaved> {
    return invoke<ProviderSaved>("harness_provider_set", {
      kind: ask.kind,
      apiKey: ask.apiKey ?? null,
      baseUrl: ask.baseUrl ?? null,
      model: ask.model ?? null,
      reasoning: ask.reasoning ?? null,
      verify: ask.verify ?? true,
    });
  }
}

/** A cloud error, split: `code` is what the Rust side put first (`not_signed_in`, `unauthorized`, `unreachable`, `refused`). */
export interface CloudError {
  code: "not_signed_in" | "unauthorized" | "unreachable" | "refused" | "other";
  message: string;
}

export function cloudError(e: unknown): CloudError {
  const text = e instanceof Error ? e.message : typeof e === "string" ? e : e && typeof e === "object" && "message" in e ? String((e as { message: unknown }).message) : String(e);
  const m = /^(not_signed_in|unauthorized|unreachable|refused):\s*(.*)$/s.exec(text);
  return m ? { code: m[1] as CloudError["code"], message: m[2]! } : { code: "other", message: text };
}

declare const ngDevMode: boolean | undefined;

/** A fixture a dev build picks up from `window.__ORRERY_HARNESS_FIXTURE__` (the e2e sets it before boot). */
interface HarnessWindow {
  __ORRERY_HARNESS_FIXTURE__?: HarnessFixture;
  /** The scripted node, for an e2e to play another client (answer a prompt elsewhere, say). */
  __ORRERY_HARNESS__?: FixtureHarnessBackend;
}

export const HARNESS_BACKEND = new InjectionToken<HarnessBackend>("HARNESS_BACKEND", {
  providedIn: "root",
  factory: () => {
    // `ngDevMode` is false in a production build, so the fixture branch is dropped there.
    if (typeof ngDevMode === "undefined" || ngDevMode) {
      const fixture = typeof window === "undefined" ? undefined : (window as unknown as HarnessWindow).__ORRERY_HARNESS_FIXTURE__;
      if (fixture) {
        const backend = new FixtureHarnessBackend(fixture);
        (window as unknown as HarnessWindow).__ORRERY_HARNESS__ = backend;
        return backend;
      }
    }
    return new TauriHarnessBackend();
  },
});
