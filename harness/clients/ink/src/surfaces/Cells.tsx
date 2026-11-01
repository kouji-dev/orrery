/**
 * `chart`, `raster`, `image`: drawn in cells by `@getorrery/cells` (decision
 * 0090) and painted row by row, as the fullscreen screen paints them. An image
 * is its `alt` here: no terminal picture yet (see `open.image`).
 */

import { from } from "@getorrery/cells";
import { Box } from "ink";
import type { ReactElement } from "react";

import { Row, detectTheme } from "../paint.js";
import type { SurfaceProps } from "./kinds.js";

/** Draw a chart, raster or image. */
export function CellsSurface<T extends "chart" | "raster" | "image">({ node, width }: SurfaceProps<T>): ReactElement {
  const kind = detectTheme();
  const rows = from.surfaceLines({ kind: node.kind }, {}, width, kind === "mono");
  return (
    <Box flexDirection="column">
      {rows.map((line, i) => (
        <Row key={i} line={line} w={width} kind={kind} now={0} />
      ))}
    </Box>
  );
}
