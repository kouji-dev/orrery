/**
 * A scripted session for the specs: the prototype's
 * `api-refactor` (design/CloudApp-00-Prototype.dc.html), as the AG-UI frames a
 * node would send — no network, no model. Every frame is the wire's own
 * shape; nothing here is a client-side shortcut.
 */

import type { Frame } from "@getorrery/client";
import type { AnimDef, UiDoc } from "@getorrery/protocol";

/** Builds frames with consecutive `seq`s. */
export class Script {
  private seq = 0;
  readonly frames: Frame[] = [];

  constructor(start = 0) {
    this.seq = start;
  }

  /** The next `seq` this script would use. */
  get next(): number {
    return this.seq + 1;
  }

  ev(event: Record<string, unknown>): this {
    this.seq += 1;
    this.frames.push({ seq: this.seq, ...event } as Frame);
    return this;
  }

  /** An animation definition at `seq` 0, outside the order (decision 0043). */
  anim(def: AnimDef): this {
    this.frames.push({ seq: 0, type: "CUSTOM", name: "orrery.ui.anim", value: def } as unknown as Frame);
    return this;
  }

  ui(doc: UiDoc): this {
    return this.ev({ type: "STATE_SNAPSHOT", snapshot: { ui: doc } });
  }

  patch(...delta: Record<string, unknown>[]): this {
    return this.ev({ type: "STATE_DELTA", delta });
  }

  status(state: string, title: string, sinceMs: number): this {
    return this.patch({ op: "replace", path: "/ui/nodes/status", value: { type: "status", state, title, since_ms: sinceMs } });
  }

  started(turn: string): this {
    return this.ev({ type: "RUN_STARTED", threadId: "api-refactor", runId: turn });
  }

  finished(turn: string): this {
    return this.ev({ type: "RUN_FINISHED", threadId: "api-refactor", runId: turn });
  }

  reasoning(id: string, text: string, fromMs: number, toMs: number): this {
    return this.ev({ type: "REASONING_START", messageId: id, timestamp: fromMs })
      .ev({ type: "REASONING_MESSAGE_START", messageId: id, role: "assistant" })
      .ev({ type: "REASONING_MESSAGE_CONTENT", messageId: id, delta: text })
      .ev({ type: "REASONING_MESSAGE_END", messageId: id })
      .ev({ type: "REASONING_END", messageId: id, timestamp: toMs });
  }

  /** A tool call; with no `result` it stays running. */
  tool(id: string, name: string, args: Record<string, unknown>, result?: string, ok = true): this {
    this.ev({ type: "TOOL_CALL_START", toolCallId: id, toolCallName: name })
      .ev({ type: "TOOL_CALL_ARGS", toolCallId: id, delta: JSON.stringify(args) })
      .ev({ type: "TOOL_CALL_END", toolCallId: id });
    if (result !== undefined) this.result(id, result, ok);
    return this;
  }

  result(id: string, content: string, ok = true): this {
    return this.ev({
      type: "TOOL_CALL_RESULT",
      messageId: `${id}:result`,
      toolCallId: id,
      content,
      outcome: ok ? { t: "ok" } : { t: "error", message: content },
    });
  }

  say(id: string, text: string): this {
    this.ev({ type: "TEXT_MESSAGE_START", messageId: id, role: "assistant" });
    for (const part of text.match(/.{1,48}(\s|$)/gs) ?? [text]) this.ev({ type: "TEXT_MESSAGE_CONTENT", messageId: id, delta: part });
    return this.ev({ type: "TEXT_MESSAGE_END", messageId: id });
  }

  surface(id: string, kind: Record<string, unknown>, status = "done"): this {
    return this.patch({ op: "replace", path: `/surfaces/${id}`, value: { id, status, kind } });
  }

  ask(prompt: string, reason: string, deadlineMs = 120_000): this {
    return this.ev({
      type: "CUSTOM",
      name: "orrery.consent.request",
      value: { prompt: { id: prompt, subject: "ext:builtin", capabilities: [], reason }, deadline_ms: deadlineMs },
    });
  }
}

const ECHO = "Split `api/routes.rs` by resource — users, sessions, billing — and keep the tests green.";

/** The screen the host declares (decision 0002): every region the chat draws. */
export function screen(): UiDoc {
  return {
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["banner", "update", "thread", "overlay", "dock", "input", "footer"] },
      banner: {
        type: "banner",
        name: "Orrery",
        harness: "api-refactor",
        version: "0.24.10",
        logo: "orrery",
        workspace: "/work/orrery",
        branch: "agent/api-refactor",
        trusted: true,
        model: "claude · sonnet-4.6",
        provider: "anthropic",
      },
      update: { type: "element", el: "update", props: { state: "available", latest: "0.25.0", current: "0.24.10" } },
      thread: { type: "thread" },
      overlay: { type: "overlay" },
      dock: { type: "dock" },
      input: {
        type: "input",
        mode: "prompt",
        placeholder: "Message main…   / commands · @ files · Enter to send",
        commands: [
          { name: "/model", args: "[provider]", summary: "pick a model" },
          { name: "/compact", summary: "summarise the context" },
          { name: "/permissions", summary: "what may run without asking" },
        ],
      },
      footer: {
        type: "footer",
        model: "claude · sonnet-4.6",
        tokens: 41_200,
        micro_usd: 380_000,
        context: { used: 62_000, limit: 200_000 },
        mode: "default",
        agents: 2,
        views: ["main", "test-writer"],
        view_states: { "test-writer": "done" },
        children: ["status"],
      },
      status: { type: "status", state: "thinking", title: "thinking", since_ms: 0 },
    },
    turns: { "turn-1": { echo: ECHO, steerable: false } },
  } as unknown as UiDoc;
}

/** Up to the first consent prompt: the agent wants to install a dev dependency. */
export function apiRefactor(mark?: AnimDef): { frames: Frame[]; next: number } {
  const s = new Script();
  if (mark) s.anim(mark);
  s.ui(screen())
    .started("turn-1")
    .reasoning(
      "turn-1:reasoning:1",
      "routes.rs mixes users, sessions and billing handlers in 412 lines. Splitting by resource keeps each module under 150 lines, and the tests can share one app fixture.",
      1_000,
      10_000,
    )
    .surface(
      "plan",
      {
        t: "task",
        items: [
          { id: "read", label: "Read routes.rs and its tests", status: "done" },
          { id: "split", label: "Split into users, sessions, billing", status: "done" },
          { id: "fixture", label: "Share one app fixture", status: "running" },
          { id: "deps", label: "Add supertest", status: "pending" },
          { id: "test", label: "Run the API tests", status: "pending" },
        ],
      },
      "running",
    )
    .status("executing", "reading the repository", 10_000)
    .tool("call-1", "builtin.read", { path: "api/routes.rs" }, "412 lines")
    .tool("call-2", "builtin.grep", { pattern: "fn (get|post|delete)_" }, "31 handlers")
    .surface("diff-users", {
      t: "diff",
      path: "api/routes/users.rs",
      hunks: [{ old_start: 0, old_lines: 0, new_start: 1, new_lines: 4, lines: [
        { kind: "add", text: "use axum::{routing::get, Router};" },
        { kind: "add", text: "" },
        { kind: "add", text: "pub fn routes() -> Router<AppState> {" },
        { kind: "add", text: "    Router::new().route(\"/users\", get(list).post(create))" },
      ] }],
    })
    .surface("diff-routes", {
      t: "diff",
      path: "api/routes.rs",
      hunks: [{ old_start: 1, old_lines: 3, new_start: 1, new_lines: 3, lines: [
        { kind: "context", text: "pub fn app(state: AppState) -> Router {" },
        { kind: "remove", text: "    Router::new().route(\"/users\", get(users::list))" },
        { kind: "add", text: "    Router::new().merge(users::routes()).merge(sessions::routes())" },
      ] }],
    })
    .say("turn-1:msg-1", "Split `routes.rs` into three modules. The tests need `supertest` to share one app fixture, so I'll add it as a dev dependency next.")
    .status("waiting", "waiting for you", 22_000)
    .tool("call-3", "builtin.bash", { command: "pnpm add -D supertest && pnpm install" })
    .ask("prompt-1", "bash(pnpm add -D supertest && pnpm install) asks: rule permissions.shell = \"ask\" · network registry.npmjs.org · writes node_modules, pnpm-lock.yaml");
  return { frames: s.frames, next: s.next };
}

/** After the answer: install, run the tests, finish. `allowed` false is the deny path. */
export function apiRefactorAfter(start: number, allowed: boolean): Frame[] {
  const s = new Script(start - 1);
  if (!allowed) {
    s.result("call-3", "denied by you", false).say("turn-1:msg-2", "Understood — I won't install anything. The split is done; the shared fixture waits on a test client.").status("done", "done", 30_000).finished("turn-1");
    return s.frames;
  }
  s.status("executing", "installing dependencies", 24_000)
    .result("call-3", "+ supertest 7.1.4")
    .tool("call-4", "builtin.bash", { command: "pnpm vitest run api/" }, "18/18 passing")
    .patch({ op: "replace", path: "/surfaces/plan/kind/items/2/status", value: "done" })
    .patch({ op: "replace", path: "/surfaces/plan/kind/items/3/status", value: "done" })
    .patch({ op: "replace", path: "/surfaces/plan/kind/items/4/status", value: "done" })
    .say("turn-1:msg-3", "All 18 API tests pass. `routes.rs` is now 12 lines; each resource module is under 100.")
    .status("done", "done", 41_000)
    .patch({ op: "add", path: "/ui/turns/turn-1/ms", value: 41_000 }, { op: "add", path: "/ui/turns/turn-1/tools", value: 4 })
    .finished("turn-1");
  return s.frames;
}
