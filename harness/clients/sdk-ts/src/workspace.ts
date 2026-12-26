/**
 * The person's own actions on a session's workspace (harness decision 0051):
 * read a file, commit, push. Node-level requests, answered by the node that
 * holds the session, on every transport and through the relay, like
 * `sessions.list`. Not agent tools: no consent prompt; the node audits each
 * as the person's.
 *
 * ```ts
 * const file = await workspaceRead(transport, { session, path: "src/main.rs" });
 * const { sha } = await workspaceCommit(transport, { session, message: "fix the build" });
 * const { ok, output } = await workspacePush(transport, { session });
 * ```
 *
 * A refusal rejects with a {@link ControlError} whose `code` is a
 * {@link WorkspaceErrorCode} (`too_large`, `outside_workspace`,
 * `nothing_to_commit`, `no_remote`, …) and whose message says the fix.
 *
 * A client with a control channel of its own (the desktop app's IPC) builds the
 * request with {@link workspaceRequest} and reads the answer as the types
 * below.
 */

import type {
  WorkspaceCommitted,
  WorkspaceErrorCode,
  WorkspaceFile,
  WorkspacePushed,
} from "@getorrery/protocol";

import { ControlError, type Request, type Transport } from "./transport.js";

export type { WorkspaceCommitted, WorkspaceErrorCode, WorkspaceFile, WorkspacePushed } from "@getorrery/protocol";

/** The `t` of each request. */
export const WORKSPACE_READ = "workspace.read";
export const WORKSPACE_COMMIT = "workspace.commit";
export const WORKSPACE_PUSH = "workspace.push";

/** The largest file `workspace.read` answers with (`orrery_proto::workspace::READ_CAP_BYTES`). */
export const WORKSPACE_READ_CAP_BYTES = 1 << 20;

/** `workspace.read`: one file's text, relative to the session's workspace. */
export interface WorkspaceReadAsk {
  session: string;
  path: string;
  /**
   * The file as git's index holds it, not the disk: the side the live changes
   * are measured against (harness decision 0056). Not in the index (a new
   * file): refused with `not_found`.
   */
  base?: boolean;
}

/** `workspace.commit`: every change, or only `paths`. */
export interface WorkspaceCommitAsk {
  session: string;
  message: string;
  /** Only these paths, relative to the workspace. Absent: every change. */
  paths?: string[];
}

/** `workspace.push`: the session's branch to its remote. */
export interface WorkspacePushAsk {
  session: string;
}

function requestId(): string {
  return globalThis.crypto?.randomUUID?.() ?? `ws-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

/** The wire form of each request, with a fresh `id`. */
export const workspaceRequest = {
  read(ask: WorkspaceReadAsk): Request {
    const req: Request = { t: WORKSPACE_READ, id: requestId(), session: ask.session, path: ask.path };
    if (ask.base) req["base"] = true;
    return req;
  },
  commit(ask: WorkspaceCommitAsk): Request {
    const req: Request = { t: WORKSPACE_COMMIT, id: requestId(), session: ask.session, message: ask.message };
    if (ask.paths !== undefined) req["paths"] = ask.paths;
    return req;
  },
  push(ask: WorkspacePushAsk): Request {
    return { t: WORKSPACE_PUSH, id: requestId(), session: ask.session };
  },
};

/** Read one file of the session's workspace as text. */
export async function workspaceRead(transport: Transport, ask: WorkspaceReadAsk): Promise<WorkspaceFile> {
  return (await transport.send(workspaceRequest.read(ask))) as WorkspaceFile;
}

/** Commit the session's workspace; resolves with the new commit's sha. */
export async function workspaceCommit(transport: Transport, ask: WorkspaceCommitAsk): Promise<WorkspaceCommitted> {
  return (await transport.send(workspaceRequest.commit(ask))) as WorkspaceCommitted;
}

/** Push the session's branch; `ok: false` with git's words when the remote refused it. */
export async function workspacePush(transport: Transport, ask: WorkspacePushAsk): Promise<WorkspacePushed> {
  return (await transport.send(workspaceRequest.push(ask))) as WorkspacePushed;
}

/** The workspace refusal's code, when `error` is one. */
export function workspaceErrorCode(error: unknown): WorkspaceErrorCode | undefined {
  return error instanceof ControlError ? (error.code as WorkspaceErrorCode | undefined) : undefined;
}
