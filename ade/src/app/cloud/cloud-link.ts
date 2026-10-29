import { backoffMs } from "@orrery/client/cloud-events";

import type { CloudError } from "../harness-chat/harness-backend";

/**
 * The ADE's one Cloud connection, as the status bar and Settings show it
 * (platform plan 14 step 6): the event stream's state when Cloud has one, else
 * what the last poll said.
 */
export type CloudLink =
  | { state: "signed_out" }
  | { state: "connecting" }
  | { state: "connected" }
  | { state: "unreachable"; retryAt: number; message: string }
  | { state: "sign_in_again"; message: string };

/** What the link is after the stream (or a poll) failed on reconnect attempt `attempt` (0-based). */
export function linkAfterFailure(e: CloudError, attempt: number, now: number): CloudLink {
  if (e.code === "not_signed_in") return { state: "signed_out" };
  if (e.code === "unauthorized") return { state: "sign_in_again", message: e.message };
  return { state: "unreachable", retryAt: now + backoffMs(attempt), message: e.message };
}

/** A refusal that means "this Cloud has no event stream" (an older cloud): poll instead. */
export function noEventStream(e: CloudError): boolean {
  return e.code === "refused" && /\b(HTTP 404|not_found|HTTP 405)\b/.test(e.message);
}

/** The status bar's words for the link; `now` for the retry countdown. */
export function linkLabel(l: CloudLink, now: number): string {
  switch (l.state) {
    case "signed_out":
      return "Cloud: signed out";
    case "connecting":
      return "Cloud: connecting…";
    case "connected":
      return "Cloud";
    case "unreachable": {
      const s = Math.max(0, Math.ceil((l.retryAt - now) / 1000));
      return s > 0 ? `Cloud unreachable · retry in ${s}s` : "Cloud unreachable · retrying…";
    }
    case "sign_in_again":
      return "Cloud: sign in again";
  }
}

/** What clicking the item leads to, for its tooltip. */
export function linkHint(l: CloudLink): string {
  switch (l.state) {
    case "signed_out":
      return "Not signed in to Orrery Cloud: open Settings → Orrery Cloud to sign in";
    case "connecting":
      return "Connecting to Orrery Cloud";
    case "connected":
      return "Connected to Orrery Cloud: changes from your other screens show here at once";
    case "unreachable":
      return `Orrery Cloud did not answer (${l.message}); the ADE retries on its own. Open Settings → Orrery Cloud to retry now`;
    case "sign_in_again":
      return `${l.message}. Open Settings → Orrery Cloud to sign in again`;
  }
}
