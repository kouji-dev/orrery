/**
 * The UI document's content nodes (decision 0002, Tier 2), drawn.
 *
 * A `surface` node is the surface library's, drawn by `<SurfaceNode>`. The
 * kinds 0002 added — a navigable list, a button, a command and its output, a
 * collapsible group — are drawn here. The newest list or button in the thread
 * is the one the host is waiting on: it takes ↑↓, Enter and Esc, and answers
 * with a node intent, never a state write.
 */

import { Box, Text, useInput } from "ink";
import { useState, type ReactElement } from "react";

import type { UiDoc } from "@orrery/protocol";

import { SurfaceNode, drawable } from "./surfaces/index.js";
import { clip } from "./theme.js";

/** One node of the document, as the generated protocol spells it. */
export type UiNode = UiDoc["nodes"][string];

/** What pressing, choosing and escaping send. */
export interface NodeActions {
  onAct?: (node: string, action: string, value: unknown) => void;
  onCancel?: () => void;
}

/** A list the host waits on: a cursor over what can be chosen. */
function ListNode({
  id,
  node,
  width,
  active,
  onAct,
  onCancel,
}: {
  id: string;
  node: Extract<UiNode, { type: "list" }>;
  width: number;
  active: boolean;
} & NodeActions): ReactElement {
  const items = node.items ?? [];
  const enabled = items.filter((i) => !i.disabled).map((i) => i.value);
  const start = enabled.includes(node.selected ?? "") ? (node.selected as string) : (enabled[0] ?? "");
  const [at, setAt] = useState(start);

  useInput(
    (_input, key) => {
      if (key.escape) {
        onCancel?.();
        return;
      }
      if (enabled.length === 0) return;
      const pos = Math.max(0, enabled.indexOf(at));
      if (key.upArrow) setAt(enabled[(pos + enabled.length - 1) % enabled.length]!);
      else if (key.downArrow) setAt(enabled[(pos + 1) % enabled.length]!);
      else if (key.return && node.action) onAct?.(id, node.action, at);
    },
    { isActive: active && node.action !== undefined && node.action !== null },
  );

  return (
    <Box flexDirection="column" width={width}>
      {items.map((item) => {
        const on = item.value === at;
        const detail = item.detail ? `  ${item.detail}` : "";
        return (
          <Text
            key={item.value}
            dimColor={item.disabled ?? false}
            color={active && on ? "cyan" : undefined}
            bold={on && !item.disabled}
          >
            {clip(`${on ? "› " : "  "}${item.label}${detail}`, width)}
          </Text>
        );
      })}
    </Box>
  );
}

/** A button the host waits on: Enter presses it. */
function ButtonNode({
  id,
  node,
  active,
  onAct,
  onCancel,
}: {
  id: string;
  node: Extract<UiNode, { type: "button" }>;
  active: boolean;
} & NodeActions): ReactElement {
  useInput(
    (_input, key) => {
      if (key.escape) onCancel?.();
      else if (key.return) onAct?.(id, node.action, null);
    },
    { isActive: active },
  );
  return (
    <Text bold color={active ? "cyan" : undefined}>
      [ {node.label} ]
    </Text>
  );
}

/** Any node of the thread. */
export function NodeView({
  doc,
  id,
  width,
  active = false,
  depth = 0,
  onAct,
  onCancel,
}: {
  doc: UiDoc;
  id: string;
  width: number;
  /** Whether this is the node the host is waiting on. */
  active?: boolean;
  depth?: number;
} & NodeActions): ReactElement | null {
  const node = doc.nodes[id];
  if (!node) return null;
  switch (node.type) {
    case "surface":
      return <SurfaceNode node={drawable(node.surface)} width={width} />;
    case "list":
      return (
        <ListNode id={id} node={node} width={width} active={active} onAct={onAct} onCancel={onCancel} />
      );
    case "button":
      return <ButtonNode id={id} node={node} active={active} onAct={onAct} onCancel={onCancel} />;
    case "command": {
      const mark =
        node.status === "running" || node.status === "pending"
          ? "…"
          : node.status === "failed"
            ? "✗"
            : node.status === "cancelled"
              ? "⊘"
              : "✓";
      return (
        <Box flexDirection="column" width={width}>
          <Text>{clip(`${mark} $ ${node.line}`, width)}</Text>
          {(node.output ?? "")
            .split("\n")
            .filter((l) => l.length > 0)
            .map((line, n) => (
              <Text key={n} dimColor>
                {clip(`  ${line}`, width)}
              </Text>
            ))}
          {typeof node.exit === "number" ? (
            <Text color={node.exit === 0 ? "green" : "red"}>{`  exit ${node.exit}`}</Text>
          ) : null}
        </Box>
      );
    }
    case "collapsible":
      return (
        <Box flexDirection="column" width={width}>
          <Text bold>{clip(`${node.open ? "▾" : "▸"} ${node.title}`, width)}</Text>
          {node.open
            ? (node.children ?? []).map((child) => (
                <Box key={child} marginLeft={2}>
                  <NodeView doc={doc} id={child} width={Math.max(4, width - 2)} depth={depth + 1} />
                </Box>
              ))
            : null}
        </Box>
      );
    default:
      // Structure nodes are the layout's; one here is a host bug, said loudly.
      return <Text color="yellow">⚠ {node.type} is structure, not content: the layout draws it</Text>;
  }
}

/** The node the host is waiting on: the newest list with an action, or
 * button, in the dock (decision 0004), else in the thread. */
export function activeNode(doc: UiDoc | undefined): string | null {
  if (!doc) return null;
  const thread = Object.values(doc.nodes).find((n) => n.type === "thread");
  const dock = Object.values(doc.nodes).find((n) => n.type === "dock");
  const children = [...(thread?.children ?? []), ...(dock?.children ?? [])];
  for (let i = children.length - 1; i >= 0; i -= 1) {
    const node = doc.nodes[children[i]!];
    if (!node) continue;
    if ((node.type === "list" && node.action) || node.type === "button") return children[i]!;
  }
  return null;
}
