/**
 * The `fullscreen` layout (decision 0002): the whole screen, drawn from the
 * document the host declared.
 *
 * The regions are the layout node's — banner, thread, dock, input, footer.
 * The banner opens the thread and scrolls away with it. While something waits
 * on an answer and the layout declares a dock (decision 0004), it is drawn
 * there, directly above the input, under its title — not in the thread; once
 * answered the host closes it into one line of the thread. The thread is windowed:
 * at most `WINDOW` items are rendered, the newest last, in a box that clips
 * its top, so a long session costs what the screen shows. PgUp/PgDn move the
 * window by a few items; the view follows the newest item unless moved.
 */

import { Box, Text, useInput } from "ink";
import { useEffect, useState, type ReactElement } from "react";

import { DETACHED_TURN, type StoreState, type SurfaceStore, type SurfaceView, type TurnView } from "@orrery/client";
import type { UiDoc } from "@orrery/protocol";

import { Composer } from "./composer.js";
import { ConsentBar } from "./consent.js";
import { askingSurface, pendingPrompt } from "./focus.js";
import { NodeView, activeNode, type UiNode } from "./nodes.js";
import { clip } from "./theme.js";
import { SurfaceNode } from "./surfaces/index.js";
import { Turn } from "./turn.js";

/**
 * Whether anything runs that Esc would stop (decision 0005): any turn not yet
 * settled — not only the one the store calls live, which a refused run
 * settling beside a running one clears.
 */
export function anyRunning(state: StoreState): boolean {
  return state.turns.some((t) => !t.settled && t.id !== DETACHED_TURN);
}

/** The most thread items ever rendered at once. */
export const WINDOW = 50;
/** How far PgUp/PgDn move the window, in items. */
const PAGE = 5;

/** The spinner's frames: the design's states, as a glyph. */
const SPIN = ["·", "✢", "✳", "∗", "✻", "✽", "✻", "∗", "✳", "✢"];

/** What the thread holds, oldest first. */
type Item =
  | { kind: "banner"; node: Extract<UiNode, { type: "banner" }> }
  | { kind: "turn"; turn: TurnView }
  | { kind: "notice"; id: string };

/** The one node of a type, if the document has it. */
function nodeOf<T extends UiNode["type"]>(doc: UiDoc, type: T): Extract<UiNode, { type: T }> | null {
  const found = Object.values(doc.nodes).find((n) => n.type === type);
  return (found as Extract<UiNode, { type: T }> | undefined) ?? null;
}

/** Whether the layout declares a dock (decision 0004). */
function hasDock(doc: UiDoc): boolean {
  return (doc.nodes[doc.root]?.children ?? []).some((id) => doc.nodes[id]?.type === "dock");
}

/** A docked surface's title - a stack's, which the dock's header says - and
 * the surface without it. */
function dockParts(surface: SurfaceView): { title: string | null; body: SurfaceView } {
  if (surface.kind.t !== "stack" || !surface.kind.title) return { title: null, body: surface };
  const { title, ...rest } = surface.kind;
  return { title, body: { ...surface, kind: { ...rest, title: null } } as SurfaceView };
}

/** The dock's rule: the title, then a line to the edge. */
function rule(title: string | null, width: number): string {
  if (!title) return "─".repeat(Math.max(0, width));
  const head = clip(`── ${title} `, width);
  return head + "─".repeat(Math.max(0, width - head.length));
}

/** Whether the document declares a layout this client draws. */
export function declaresFullscreen(state: StoreState): boolean {
  const doc = state.ui;
  if (!doc) return false;
  const root = doc.nodes[doc.root];
  return root?.type === "layout";
}

/** Everything the layout needs to reach the session. */
export interface FullscreenProps {
  store: SurfaceStore;
  width: number;
  height: number;
  onSubmit: (text: string) => void;
  onCommand: (name: string, args?: string) => void;
  onCancel: () => void;
  onIntent: (surface: string, value: unknown) => void;
  onAnswer: (prompt: string, answer: string) => void;
  onAct: (node: string, action: string, value: unknown) => void;
  /** The most thread items rendered at once. `WINDOW` unless a test says. */
  window?: number;
}

/** The screen. */
export function Fullscreen({
  store,
  width,
  height,
  onSubmit,
  onCommand,
  onCancel,
  onIntent,
  onAnswer,
  onAct,
  window = WINDOW,
}: FullscreenProps): ReactElement {
  const state = store.state();
  const doc = state.ui as UiDoc;
  const banner = nodeOf(doc, "banner");
  const thread = nodeOf(doc, "thread");
  const input = nodeOf(doc, "input");
  const status = nodeOf(doc, "status");

  // Rows up from the newest item; 0 follows.
  const [back, setBack] = useState(0);
  // When the state last moved, on this client's clock: the seconds it shows.
  const [since, setSince] = useState(() => Date.now());
  const [, tick] = useState(0);
  const said = status ? `${status.state}|${status.title}` : "";
  useEffect(() => setSince(Date.now()), [said]);
  const running =
    status?.state === "loading" ||
    status?.state === "thinking" ||
    status?.state === "executing" ||
    status?.state === "waiting";
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => tick((n) => n + 1), 250);
    return () => clearInterval(timer);
  }, [running]);

  const live = state.live === null ? null : (store.turn(state.live) ?? null);
  const prompt = pendingPrompt(state);
  const asking = askingSurface(live);
  const waitingOn = prompt || asking ? null : activeNode(doc);
  const focus = prompt ? "consent" : asking ? "surface" : waitingOn ? "node" : "composer";

  // The dock: what waits on an answer, out of the thread and above the input.
  const docking = hasDock(doc);
  const dockNode = nodeOf(doc, "dock");
  const dockedSurface = docking ? asking : null;
  const dockedNodes = docking && !dockedSurface
    ? [...(dockNode?.children ?? []), ...(waitingOn && !(dockNode?.children ?? []).includes(waitingOn) ? [waitingOn] : [])]
    : [];

  // Reasoning a person opened (decision 0005): view state, never sent.
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set());
  const newestThought = [...state.turns].reverse().find((t) => t.reasoning)?.id ?? null;
  const busy = anyRunning(state);

  const items: Item[] = [];
  if (banner) items.push({ kind: "banner", node: banner });
  for (const turn of state.turns) items.push({ kind: "turn", turn });
  for (const id of thread?.children ?? []) {
    if (!dockedNodes.includes(id)) items.push({ kind: "notice", id });
  }

  useInput((input, key) => {
    if (key.pageUp) setBack((b) => Math.min(Math.max(0, items.length - 1), b + PAGE));
    else if (key.pageDown) setBack((b) => Math.max(0, b - PAGE));
    else if (key.ctrl && input === "o" && newestThought) {
      // Ctrl+O opens or folds the newest reasoning. Ink reads no mouse, so
      // this key is the click.
      setOpen((was) => {
        const next = new Set(was);
        if (!next.delete(newestThought)) next.add(newestThought);
        return next;
      });
    }
  });

  const end = Math.max(0, items.length - back);
  const shown = items.slice(Math.max(0, end - window), end);
  const seconds = Math.floor((Date.now() - since) / 1000);
  const echo = (turn: TurnView): string | undefined => doc.turns?.[turn.id]?.echo ?? undefined;

  const statusLine = status && running
    ? `${SPIN[Math.floor(Date.now() / 120) % SPIN.length]} ${status.title} · ${seconds}s`
    : null;
  const masked = input?.mode === "secret";
  const docked = dockedSurface ? dockParts(dockedSurface) : null;

  return (
    <Box flexDirection="column" width={width} height={height}>
      <Box
        flexDirection="column"
        justifyContent="flex-end"
        overflow="hidden"
        flexGrow={1}
        flexShrink={1}
        minHeight={1}
      >
        {shown.map((item) => {
          switch (item.kind) {
            case "banner":
              return (
                <Box key="banner" flexDirection="column" flexShrink={0} marginBottom={1}>
                  <Text bold color="magenta">
                    {clip(`◆ ${item.node.name}`, width)}
                  </Text>
                  <Text dimColor>{clip(`v${item.node.version} · ${item.node.workspace}`, width)}</Text>
                  {item.node.trusted ? null : (
                    <Text color="yellow">
                      {clip("untrusted: its own configuration is not in force (orrery trust grant)", width)}
                    </Text>
                  )}
                  <Text color={item.node.model ? "green" : "yellow"}>
                    {clip(item.node.model ?? "no model yet: /providers to set one up", width)}
                  </Text>
                </Box>
              );
            case "turn":
              return (
                <Box key={item.turn.id} flexDirection="column" flexShrink={0}>
                  {echo(item.turn) ? <Text dimColor>{clip(`> ${echo(item.turn)}`, width)}</Text> : null}
                  <Turn
                    turn={item.turn}
                    width={width}
                    active={focus === "surface" && item.turn.id === live?.id}
                    hide={dockedSurface?.id}
                    open={open.has(item.turn.id)}
                    onIntent={onIntent}
                  />
                </Box>
              );
            case "notice":
              return (
                <Box key={item.id} flexShrink={0} marginBottom={1}>
                  <NodeView
                    doc={doc}
                    id={item.id}
                    width={width}
                    active={focus === "node" && item.id === waitingOn}
                    onAct={onAct}
                    onCancel={onCancel}
                  />
                </Box>
              );
            default:
              return null;
          }
        })}
      </Box>
      <Text color={status?.state === "waiting" ? "yellow" : "cyan"}>
        {statusLine ? clip(statusLine, width) : back > 0 ? clip("↓ more below · pgdn to follow", width) : " "}
      </Text>
      {docked || dockedNodes.length > 0 ? (
        <Box flexDirection="column" flexShrink={0}>
          <Text bold>{rule(docked?.title ?? null, width)}</Text>
          {docked ? (
            <SurfaceNode node={docked.body} width={width} active={focus === "surface"} onIntent={onIntent} />
          ) : (
            dockedNodes.map((id) => (
              <NodeView
                key={id}
                doc={doc}
                id={id}
                width={width}
                active={focus === "node" && id === waitingOn}
                onAct={onAct}
                onCancel={onCancel}
              />
            ))
          )}
        </Box>
      ) : null}
      {prompt ? (
        <ConsentBar
          prompt={prompt}
          width={width}
          active={focus === "consent"}
          onAnswer={onAnswer}
          onCancel={onCancel}
        />
      ) : null}
      <Composer
        active={focus === "composer"}
        busy={busy}
        placeholder={input?.placeholder}
        masked={masked}
        label={input?.label}
        hint={input?.hint}
        width={width}
        onSubmit={onSubmit}
        onCommand={onCommand}
        onCancel={onCancel}
      />
      <Text dimColor>
        {clip(
          `${busy ? "esc to interrupt · ^C cancel · ^D stop and quit" : "/ for commands · pgup/pgdn scroll · ^D quit"}${
            newestThought ? " · ctrl+o thinking" : ""
          }${banner?.model ? ` · ${banner.model}` : ""}`,
          width,
        )}
      </Text>
    </Box>
  );
}
