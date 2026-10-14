import { Injectable, inject } from "@angular/core";
import { WebSocketTransport, AGUI_PROTOCOL_VERSION, parseAddress, workspaceRequest } from "@orrery/client";

import { HARNESS_BACKEND } from "../harness-chat/harness-backend";
import { HarnessChatService } from "../harness-chat/harness-chat.service";
import type { ChatTabTarget } from "../models";

/** What to do, per refusal code (`WorkspaceErrorCode`, decision 0051). The node's own words are used when the code is new. */
const FIXES: Record<string, string> = {
  bad_request: "The request was malformed. Update Orrery Harness and the ADE, then try again.",
  no_session: "That session is gone. Pick another one in the rail.",
  no_workspace: "This session has no folder of its own. Start it in a repository.",
  unavailable: "The machine cannot do this now. Check that Orrery Harness is up to date and the node is running.",
  outside_workspace: "That path is outside the session's workspace. Pick a file inside it.",
  not_found: "That file does not exist in the session's workspace. Check the path.",
  not_a_file: "That path is a folder, not a file. Pick a file.",
  too_large: "That file is over 1 MiB, too large to open here. Open it on the machine itself.",
  binary: "That file is binary. Open it with an app that can show it.",
  not_a_repository: "The session's workspace is not a git repository. Run `git init` there first.",
  nothing_to_commit: "Nothing to commit: the workspace is clean. Change a file first.",
  no_identity: "Git does not know who you are on that machine. Run `git config user.name` and `git config user.email` there.",
  no_remote: "The repository has no remote to push to. Add one with `git remote add origin <url>` on that machine.",
  git_missing: "Git is not installed on that machine. Install git there.",
};

/** A refusal of a workspace request, with the fix in the message. */
export class WorkspaceFailure extends Error {
  constructor(
    message: string,
    readonly code: string | undefined,
  ) {
    super(message);
    this.name = "WorkspaceFailure";
  }
}

/** The code of a refusal: the error's own (`ControlError`), or one named in the text the IPC carries (`POST /control: 400 {...}`). */
export function failureCode(e: unknown): string | undefined {
  const own = (e as { code?: unknown } | null)?.code;
  if (typeof own === "string" && own in FIXES) return own;
  const text = e instanceof Error ? e.message : typeof e === "string" ? e : "";
  const named = /^POST \/control: \d+ ([a-z_]+): /.exec(text)?.[1];
  if (named && named in FIXES) return named;
  const json = /"code"\s*:\s*"([a-z_]+)"/.exec(text)?.[1];
  if (json && json in FIXES) return json;
  return Object.keys(FIXES).find((c) => text.includes(c));
}

/** The refusal as the person reads it: what to do. */
export function workspaceFailure(e: unknown): WorkspaceFailure {
  if (e instanceof WorkspaceFailure) return e;
  const code = failureCode(e);
  const raw = e instanceof Error ? e.message : typeof e === "string" ? e : String((e as { message?: unknown } | null)?.message ?? e);
  const said = raw.replace(/^POST \/control:\s*\d+\s*(?:[a-z_]+:\s*)?/, "").trim();
  return new WorkspaceFailure(code ? FIXES[code]! : said || "The request failed. Try again.", code);
}

/**
 * The person's own read, commit and push on a harness session's workspace
 * (decision 0051): `workspace.*` requests on the session's node, over the
 * control path its chat uses: the local node through IPC, a relayed one through
 * a fresh relay connection. Imported lazily (it pulls in `@orrery/client`).
 */
@Injectable({ providedIn: "root" })
export class HarnessWorkspaceService {
  private readonly backend = inject(HARNESS_BACKEND);
  private readonly chat = inject(HarnessChatService);

  /** One request on the session's node; rejects with a {@link WorkspaceFailure}. */
  async send(target: ChatTabTarget, build: (session: string) => ReturnType<typeof workspaceRequest.read>): Promise<unknown> {
    try {
      const address = parseAddress(target.address);
      const request = build(address.session);
      if (target.via === "local") {
        const node = this.chat.node() ?? (await this.chat.localIfRunning());
        if (!node) throw new WorkspaceFailure("The local node is not running. Start it from the session picker.", "unavailable");
        return await this.backend.control(node.http, node.token, request);
      }
      if (!address.machine) throw new Error(`\`${target.address}\` names no machine: a relayed session is \`machine/session\``);
      const ticket = await this.backend.relayTicket(address.machine, address.session);
      const ws = this.backend.WebSocket ? { WebSocket: this.backend.WebSocket } : {};
      const t = new WebSocketTransport({ url: ticket.url, token: ticket.token, ...ws });
      try {
        await t.connect({ format: "json", protocol: AGUI_PROTOCOL_VERSION, machine: address.machine, session: address.session });
        return await t.send(request);
      } finally {
        await t.close();
      }
    } catch (e) {
      throw workspaceFailure(e);
    }
  }

  async read(target: ChatTabTarget, path: string): Promise<string> {
    const file = (await this.send(target, (session) => workspaceRequest.read({ session, path }))) as { text?: string } | null;
    return file?.text ?? "";
  }

  async commit(target: ChatTabTarget, message: string, paths?: string[]): Promise<string> {
    const ask = (session: string) => workspaceRequest.commit(paths ? { session, message, paths } : { session, message });
    const done = (await this.send(target, ask)) as { sha?: string } | null;
    return done?.sha ?? "";
  }

  async push(target: ChatTabTarget): Promise<{ ok: boolean; output: string }> {
    const done = (await this.send(target, (session) => workspaceRequest.push({ session }))) as { ok?: boolean; output?: string } | null;
    return { ok: done?.ok !== false, output: done?.output ?? "" };
  }
}
