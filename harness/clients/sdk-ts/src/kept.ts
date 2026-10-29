/**
 * A session kept in Orrery Cloud (platform decision 0013, plan 12 step 2):
 * the client's three-part cursor, reading the kept log a page at a time, and
 * what the log reads as while its machine is offline.
 *
 * The wire is `GET /api/v1/sessions/:id/log?after=<epoch>,<seq>` (plan 12,
 * "Wire"). Pure data: the caller fetches pages, this decides what to ask for
 * and what is new.
 */

/** Where a client is in a session's history (decision 0013 §6). */
export interface SessionCursor {
  /** The lease epoch the frames were read under (Cloud's `epoch`). */
  epoch?: number;
  /** The last kept entry read from Cloud, `(epoch, seq)` with `epoch` above. */
  entrySeq?: number;
  /** The last live frame's `seq`, from the node's ring. */
  frameSeq?: number;
}

/** One kept entry, decrypted: a row of the node's `sessions.db`. */
export interface KeptEntry {
  epoch: number;
  seq: number;
  /** `branch`, `turn`, `entry` or `event`. */
  kind: string;
  /** `<kind>:<id or seq>`. */
  key: string;
  hash: string;
  at: number;
  body: unknown;
}

/** One page of `GET /sessions/:id/log`. */
export interface KeptPage {
  session_id: string;
  machine_id: string;
  epoch: number;
  lease: "held" | "expired";
  entries: KeptEntry[];
  next: { epoch: number; seq: number } | null;
}

/**
 * How to (re)attach. Within one epoch, resume from the node's ring after
 * `frameSeq`. When the epoch moved (a handoff, a node that restarted or was
 * replaced), the frames held are partial: drop them and read the history
 * again (decision 0013 §6).
 */
export function resumeFrom(cursor: SessionCursor, epoch: number | undefined): { since?: number; replay: boolean } {
  if (epoch === undefined || cursor.epoch === undefined || cursor.epoch === epoch) {
    return cursor.frameSeq === undefined ? { replay: false } : { since: cursor.frameSeq, replay: false };
  }
  return { replay: true };
}

/** The `after=` of a cursor: `<epoch>,<entry_seq>`, or nothing to read from the start. */
export function afterOf(cursor: SessionCursor): string | undefined {
  return cursor.entrySeq === undefined ? undefined : `${cursor.epoch ?? 0},${cursor.entrySeq}`;
}

/**
 * Read the kept log after `cursor` until `next` is null. An entry already in
 * `seen` (by `(epoch, seq)`) is skipped, so pages, polls and a re-read never
 * draw one twice. Returns the new entries and the cursor past them.
 */
export async function readKept(
  page: (after: string | undefined) => Promise<KeptPage>,
  cursor: SessionCursor,
  seen: Set<string>,
): Promise<{ entries: KeptEntry[]; cursor: SessionCursor; page: KeptPage | null }> {
  const fresh: KeptEntry[] = [];
  let at = cursor;
  let last: KeptPage | null = null;
  for (let after = afterOf(cursor), n = 0; n < 1000; n += 1) {
    const p = await page(after);
    last = p;
    for (const e of p.entries) {
      const id = `${e.epoch},${e.seq}`;
      if (seen.has(id)) continue;
      seen.add(id);
      fresh.push(e);
      at = { ...at, epoch: e.epoch, entrySeq: e.seq };
    }
    if (!p.next) break;
    after = `${p.next.epoch},${p.next.seq}`;
  }
  return { entries: fresh, cursor: at, page: last };
}

/** What a kept log reads as: one item per message, reasoning or tool call. */
export type KeptItem =
  | { role: "user" | "assistant" | "thinking"; text: string; key: string }
  | { role: "tool"; name: string; call: string; ok: boolean | null; key: string };

interface Block {
  t?: string;
  text?: string;
  call?: string;
  name?: string;
  outcome?: { t?: string };
  media_type?: string;
}

/**
 * The transcript of kept `turn` entries, the way `orrery replay` reads the
 * same rows: the person's words, the model's prose and reasoning, each tool
 * call and how it settled. Runs, settings and events are not drawn.
 */
export function keptTranscript(entries: readonly KeptEntry[]): KeptItem[] {
  const out: KeptItem[] = [];
  const tools = new Map<string, Extract<KeptItem, { role: "tool" }>>();
  const settle = (call: string | undefined, outcome: { t?: string } | undefined) => {
    const tool = call ? tools.get(call) : undefined;
    if (tool) tool.ok = outcome?.t === "ok" || outcome?.t === "truncated";
  };
  for (const e of entries) {
    if (e.kind !== "turn") continue;
    const row = e.body as { payload?: { t?: string; input?: { text?: string }; content?: Block[]; call?: string; ref?: { name?: string }; outcome?: { t?: string }; text?: string } };
    const p = row?.payload;
    if (!p) continue;
    switch (p.t) {
      case "user":
        out.push({ role: "user", text: p.input?.text ?? "", key: e.key });
        break;
      case "assistant":
        (p.content ?? []).forEach((b, i) => {
          const key = `${e.key}:${i}`;
          if (b.t === "text" && b.text) out.push({ role: "assistant", text: b.text, key });
          else if (b.t === "thinking" && b.text) out.push({ role: "thinking", text: b.text, key });
          else if (b.t === "image") out.push({ role: "assistant", text: `[image ${b.media_type ?? ""}]`.trim(), key });
          else if (b.t === "tool-use" && b.call) {
            const tool = { role: "tool" as const, name: b.name ?? "tool", call: b.call, ok: null, key };
            tools.set(b.call, tool);
            out.push(tool);
          } else if (b.t === "tool-result") settle(b.call, b.outcome);
        });
        break;
      case "tool-result":
        settle(p.call, p.outcome);
        break;
      case "summary":
        if (p.text) out.push({ role: "assistant", text: p.text, key: e.key });
        break;
    }
  }
  return out;
}
