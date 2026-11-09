/**
 * `custom` — an extension's own surface.
 *
 * With a registered renderer, that renderer draws it. Without one, the
 * fallback does, or else the payload as `key value` lines (decision 0086), so
 * this branch is never a blank hole in a transcript.
 */

import { from } from "@getorrery/cells";
import { Box, Text } from "ink";
import type { ReactElement } from "react";

import { rendererFor } from "../registry.js";
import { SurfaceNode } from "./index.js";
import { drawable, type SurfaceProps } from "./kinds.js";
import { clip, safe } from "../theme.js";

/** Draw a custom surface. */
export function CustomSurface({
  node,
  width,
  active,
  onIntent,
}: SurfaceProps<"custom">): ReactElement {
  const { kind, payload, fallback } = node.kind;
  const Renderer = rendererFor(kind);
  if (Renderer) {
    return (
      <Box width={width} flexDirection="column">
        <Renderer kind={kind} props={payload} payload={payload} width={width} onIntent={onIntent} id={node.id ?? null} />
      </Box>
    );
  }
  return (
    <Box width={width} flexDirection="column">
      <Text dimColor>{clip(`${kind} (no renderer)`, width)}</Text>
      {fallback ? (
        <SurfaceNode node={drawable(fallback)} width={width} active={active} onIntent={onIntent} />
      ) : (
        <Text wrap="wrap">{safe(from.propsText(payload))}</Text>
      )}
    </Box>
  );
}
