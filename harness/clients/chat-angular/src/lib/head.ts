import { from } from "@getorrery/cells";
import type { Node, UiDoc } from "@getorrery/protocol";

import type { ChatState } from "./chat-state";
import { footerNode } from "./rail";

type Banner = Extract<Node, { type: "banner" }>;

/**
 * What the Tier 1 `banner` says about a session, read once for every host.
 * `orrery-chat` draws it as its header; a host that draws its own header
 * (the desktop app's deck: `<orrery-chat [banner]="false">`) draws these same facts
 * there, so the person sees one header, not two.
 */
export interface ChatHead {
  /** The harness's name, else the product's (`Orrery`), else the address. */
  title: string;
  workspace: string | null;
  branch: string | null;
  /** False when the workspace's own configuration is not in force. */
  trusted: boolean;
  model: string | null;
  /** `idle`, `thinking`, `waiting` (a consent is pending), … the mark's state. */
  state: string;
  /** The word beside it: `needs you`, `connecting`, `disconnected`, `refused`, or the state. */
  stateLabel: string;
  /** `12.3k tok · $0.42`, or "" before the first count. */
  cost: string;
  /** Context used, 0–100, when the host reports it. */
  ctxPct: number | null;
  /** The banner's error line, when the host set one. */
  error: string | null;
  /** A turn is running: a host header offers Stop. */
  live: boolean;
}

/** The banner node in a UI document, when the host declared one. */
export function bannerNode(doc: UiDoc | undefined): Banner | null {
  for (const n of Object.values(doc?.nodes ?? {})) if (n.type === "banner") return n as Banner;
  return null;
}

/** The header facts for `s`; `address` names the session before the banner arrives. */
export function chatHead(s: ChatState, address?: string | null): ChatHead {
  const b = bannerNode(s.ui());
  const f = footerNode(s.state());
  const st = s.status();
  const state = s.pending().length > 0 ? "waiting" : st ? st.state : s.live() ? "thinking" : "idle";
  const stateLabel = s.refused() ? "refused" : s.error() ? "disconnected" : !s.connected() ? "connecting" : state === "waiting" ? "needs you" : state;
  const cost: string[] = [];
  if (f?.tokens != null) cost.push(`${from.kilo(f.tokens)} tok`);
  if (f?.micro_usd != null) cost.push(from.usd(f.micro_usd));
  return {
    title: b ? b.harness || b.name : (address ?? "Orrery"),
    workspace: b?.workspace ?? null,
    branch: b?.branch ?? null,
    trusted: b ? !!b.trusted : true,
    model: f?.model ?? b?.model ?? null,
    state,
    stateLabel,
    cost: cost.join(" · "),
    ctxPct: f?.context && f.context.limit > 0 ? Math.round((f.context.used / f.context.limit) * 100) : null,
    error: b?.error ?? null,
    live: !!s.live(),
  };
}
