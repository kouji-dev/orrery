/**
 * One turn, drawn.
 *
 * A settled turn goes through `<Static>` and is printed once; the live one is
 * redrawn. Same component either way, so scrollback and the live region cannot
 * drift apart.
 */

import { Box, Text } from "ink";
import type { ReactElement } from "react";

import { choosingLine, thoughtMs, type ReasoningView, type TurnView } from "@getorrery/client";

import { askingSurface } from "./focus.js";
import { SurfaceNode } from "./surfaces/index.js";
import { clip, safe, statusColour, statusGlyph, roleColour } from "./theme.js";

/**
 * A turn's reasoning as one folded line (decision 0005): `✻ Thinking… 3s ▸`
 * while it streams, `✻ Thought for 8s ▸` once done, `▾` when open.
 */
export function thoughtLine(r: ReasoningView, open: boolean, now: number): string {
  const arrow = open ? "▾" : "▸";
  if (!r.complete) {
    const secs = r.started_ms === null ? 0 : Math.max(0, Math.floor((now - r.started_ms) / 1000));
    return `✻ Thinking… ${secs}s ${arrow}`;
  }
  const ms = thoughtMs(r);
  if (ms !== null && ms >= 1000) return `✻ Thought for ${Math.round(ms / 1000)}s ${arrow}`;
  const n = Math.max(1, r.text.trim().split("\n").length);
  return `✻ Thought (${n} line${n === 1 ? "" : "s"}) ${arrow}`;
}

export function Turn({
  turn,
  width,
  active = false,
  hide,
  open = false,
  conn = 0,
  onIntent,
}: {
  turn: TurnView;
  width: number;
  active?: boolean;
  /** Whether a person opened its reasoning. View state, never sent. */
  open?: boolean;
  /** A surface drawn elsewhere - in the dock (decision 0004) - and not here. */
  hide?: string;
  /** This client's connection (decision 0058): another's question is read-only. */
  conn?: number;
  onIntent?: (surface: string, value: unknown) => void;
}): ReactElement {
  const asking = active ? askingSurface(turn, conn) : null;
  return (
    <Box flexDirection="column" marginBottom={1}>
      <Text dimColor>
        ── {turn.id} {turn.settled ? "" : "…"}
      </Text>
      {turn.reasoning ? (
        <Box flexDirection="column" marginBottom={1}>
          <Text dimColor>{clip(thoughtLine(turn.reasoning, open, Date.now()), width)}</Text>
          {open ? (
            <Box paddingLeft={2}>
              <Text dimColor italic>
                {safe(turn.reasoning.text.trim())}
              </Text>
            </Box>
          ) : null}
        </Box>
      ) : null}
      {turn.surfaces.filter((s) => s.id !== hide).map((surface) => (
        <Box key={surface.id} flexDirection="row">
          <Text color={statusColour(surface.status)}>{statusGlyph(surface.status)} </Text>
          <Box flexDirection="column">
            <SurfaceNode
              node={surface}
              width={Math.max(4, width - 2)}
              active={asking?.id === surface.id}
              onIntent={onIntent}
            />
            {choosingLine(surface.requester, conn) !== null && surface.status !== "done" ? (
              <Text dimColor>{clip(choosingLine(surface.requester, conn)!, Math.max(4, width - 2))}</Text>
            ) : null}
          </Box>
        </Box>
      ))}
      {turn.cancelled && !turn.error ? <Text color={roleColour("attn")}>⨯ interrupted</Text> : null}
      {turn.error ? (
        <Text color={roleColour("del")}>
          error: {safe(turn.error.message)}
          {turn.error.code ? ` (${turn.error.code})` : ""}
        </Text>
      ) : null}
    </Box>
  );
}

