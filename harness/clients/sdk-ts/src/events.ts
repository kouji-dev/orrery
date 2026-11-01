/**
 * The AG-UI events this client understands, and the frame that carries our seq.
 *
 * The tags come from `@ag-ui/core`'s own `EventType`, not from a list retyped
 * here: that is what makes "an existing AG-UI client works unmodified" checkable
 * rather than asserted. The surface half comes from `@getorrery/protocol`, which is
 * generated from `orrery-proto`. Nothing in this file is a hand-written frame
 * type.
 */

import { EventType } from "@ag-ui/core";
import type { Outcome, SurfaceKind } from "@getorrery/protocol";

/** The `Custom` name a consent prompt rides under. */
export const CONSENT_REQUEST = "orrery.consent.request";
/** The `Custom` name a consent resolution rides under. */
export const CONSENT_RESOLVED = "orrery.consent.resolved";
/** The `Custom` name a turn's cancellation rides under. */
export const TURN_CANCELLED = "orrery.turn.cancelled";
/**
 * The `Custom` name a placement rides under (decisions 0086, 0088): the
 * `Placed` fields, its `surface`, and `text`, its text form, for a client that
 * draws no panes. The store does not keep it; the UI document holds the same.
 */
export const PLACED = "orrery.placed";
/** The `Custom` name a placement's removal rides under: `{id, owner}`. */
export const UNPLACED = "orrery.unplaced";

/**
 * One RFC 6902 op, and nothing else (harness decision 0072): a stock AG-UI
 * client drops a delta holding an op it does not know. Streamed text is an
 * `add` onto `…/kind/chunks`, which the store folds into `kind.value`.
 */
export type PatchOp =
  | { op: "replace"; path: string; value: unknown }
  | { op: "add"; path: string; value: unknown }
  | { op: "remove"; path: string };

/** An AG-UI event, as `orrery-agui` encodes it. */
export type AguiEvent =
  | { type: typeof EventType.RUN_STARTED; threadId: string; runId: string }
  | {
      type: typeof EventType.RUN_FINISHED;
      threadId: string;
      runId: string;
      result?: unknown;
      outcome?: { type: string };
      usage?: unknown[];
    }
  | {
      type: typeof EventType.RUN_ERROR;
      message: string;
      code?: string | null;
      result?: unknown;
      usage?: unknown[];
    }
  | { type: typeof EventType.STEP_STARTED; stepName: string }
  | { type: typeof EventType.STEP_FINISHED; stepName: string }
  | {
      type: typeof EventType.TEXT_MESSAGE_START;
      messageId: string;
      role: string;
      /** The extension segment this message belongs to (decision 0076 §3). */
      subagentRunId?: string;
    }
  | {
      type: typeof EventType.TEXT_MESSAGE_CONTENT;
      messageId: string;
      delta: string;
    }
  | { type: typeof EventType.TEXT_MESSAGE_END; messageId: string }
  | {
      type: typeof EventType.TOOL_CALL_START;
      toolCallId: string;
      toolCallName: string;
      parentMessageId?: string;
      subagentRunId?: string;
    }
  | { type: typeof EventType.TOOL_CALL_ARGS; toolCallId: string; delta: string }
  | { type: typeof EventType.TOOL_CALL_END; toolCallId: string }
  | {
      type: typeof EventType.TOOL_CALL_RESULT;
      messageId: string;
      toolCallId: string;
      content: string;
      outcome?: Outcome;
    }
  | { type: typeof EventType.REASONING_START; messageId: string; timestamp?: number }
  | {
      type: typeof EventType.REASONING_MESSAGE_START;
      messageId: string;
      role: string;
    }
  | {
      type: typeof EventType.REASONING_MESSAGE_CONTENT;
      messageId: string;
      delta: string;
    }
  | { type: typeof EventType.REASONING_MESSAGE_END; messageId: string }
  | { type: typeof EventType.REASONING_END; messageId: string; timestamp?: number }
  | {
      type: typeof EventType.SUBAGENT_STARTED;
      subagentRunId: string;
      /** `<ext>.model` or `<ext>.agent`. */
      name: string;
      description?: string;
      parentToolCallId?: string;
    }
  | {
      type: typeof EventType.SUBAGENT_FINISHED;
      subagentRunId: string;
      result?: unknown;
      outcome?: { type: string };
    }
  | { type: typeof EventType.SUBAGENT_ERROR; subagentRunId: string; message: string; code?: string | null }
  | { type: typeof EventType.STATE_SNAPSHOT; snapshot: unknown }
  | { type: typeof EventType.STATE_DELTA; delta: PatchOp[] }
  | { type: typeof EventType.CUSTOM; name: string; value: Record<string, unknown> };

/**
 * An AG-UI event with our `seq` on it.
 *
 * `seq` is assigned once, per session, at the differ's output — never per
 * connection — so it is on the frame rather than implied by the order a socket
 * happened to deliver things in. `mergedFrom` is the first seq a coalesced
 * frame stands for, without which a merge and a lost frame look the same.
 */
export type Frame = AguiEvent & { seq: number; merged_from?: number };

/**
 * A frame as it arrives, made a [`Frame`]: Orrery's extras ride in AG-UI's
 * `metadata.orrery` on the wire (`seq`, `merged_from`, a tool result's
 * `outcome`, a failed run's `result`) and sit beside the event here. A frame
 * recorded with them beside the event already passes through. `null` when it
 * carries no `seq`, so is not a frame.
 */
export function frameOf(raw: unknown): Frame | null {
  if (typeof raw !== "object" || raw === null) return null;
  const { metadata, ...event } = raw as Record<string, unknown> & {
    metadata?: { orrery?: Record<string, unknown> };
  };
  const out: Record<string, unknown> = { ...(metadata?.orrery ?? {}), ...event };
  return typeof out["seq"] === "number" ? (out as Frame) : null;
}

/** The first sequence number a frame accounts for. */
export function firstSeq(frame: Frame): number {
  return frame.merged_from ?? frame.seq;
}

/** A surface kind we can still name after a patch has been applied to it. */
export type Kind = SurfaceKind;
