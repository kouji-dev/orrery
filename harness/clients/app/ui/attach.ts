// One shown terminal's subscription, as the shell keeps it (decision 0166, plan 60 "the parts"): attach with a
// snapshot, detach when it leaves for good, and whose size the terminal has. The host (`attach.rs`) checks the
// node's subscription, orders the chunks and acknowledges them; this side draws. Pure, no import: `attach.test.ts`
// runs it under node.

export type Size = { cols: number; rows: number };
/** The node's size when another client decided it (`pty`), beside the one this client asked for (`mine`). */
export type Elsewhere = { pty: Size; mine: Size };

/** The node, as one terminal hears it: its requests, and its frames for that terminal only. */
export interface AttachHost {
  ask<T = any>(json: { t: string; [k: string]: unknown }): Promise<T>;
  on(kind: "terminal.output" | "terminal.exit" | "terminal.state" | "terminal.size", cb: (frame: any) => void): () => void;
}

/** What the terminal does with what comes. */
export interface AttachSink {
  /** A screen drawn anew comes next (a snapshot, a resync, a replay): forget the colours, caret and modes read. */
  reset(): void;
  output(text: string): void;
  /** The state, and what its needs-you asks (decision 0173; none: it asks nothing said). */
  state(state: unknown, ask?: unknown): void;
  exit(): void;
  /** Another client's size holds (draw that grid, say so), or none does any more. */
  sized(by: Elsewhere | null): void;
  failed(error: unknown): void;
}

const same = (a: Size | null, b: Size | null) => !!a && !!b && a.cols === b.cols && a.rows === b.rows;
const sizeOf = (v: any): Size | null => (v && v.cols > 0 && v.rows > 0 ? { cols: Number(v.cols), rows: Number(v.rows) } : null);

export function attachTerminal(terminal: string, host: AttachHost, sink: AttachSink) {
  let mine: Size | null = null;
  let pty: Size | null = null;
  let elsewhere = false;
  // A size heard while an attach is in flight: the node applied this client's own resize after it answered, and
  // the answer (the size before it) can reach the shell after that event.
  let flying = false;
  let heard: Size | null = null;
  const tell = () => {
    const now = !!pty && !!mine && !same(pty, mine);
    if (now === elsewhere && !now) return;
    elsewhere = now;
    sink.sized(now ? { pty: pty!, mine: mine! } : null);
  };
  const stops = [
    host.on("terminal.output", (f) => {
      // Reset before the snapshot, never between it and the chunks after it: a snapshot can end inside an escape.
      if (f.reset) sink.reset();
      sink.output(String(f.text ?? ""));
    }),
    host.on("terminal.exit", () => sink.exit()),
    host.on("terminal.state", (f) => sink.state(f.state, f.ask)),
    host.on("terminal.size", (f) => {
      pty = sizeOf(f) ?? pty;
      if (flying) heard = pty;
      tell();
    }),
  ];
  let gone = false;
  return {
    /** Attach (again: a reload, a reconnect): a new snapshot. */
    attach() {
      if (gone) return;
      flying = true;
      heard = null;
      host.ask<{ state?: string; ask?: unknown; size?: Size }>({ t: "terminal.attach", terminal, v: 2 }).then(
        (r) => {
          flying = false;
          if (r?.state) sink.state(r.state, r.ask);
          // shortcut: the size heard meanwhile wins only when it is this client's own (the race above); another
          // client's heard just before a re-attach loses to the answer, right or not, until the next size event.
          if (!same(heard, mine)) pty = sizeOf(r?.size) ?? pty;
          tell();
        },
        (e) => ((flying = false), sink.failed(e)),
      );
    },
    /** The terminal was laid out at `s`: `true` to ask the node for it. While another client's size is drawn the
     *  terminal is laid out at (about) that grid: not this client's size.
     *  shortcut: a pane resized meanwhile is told to the node once the other size ends (the box is whole again). */
    resized(s: Size): boolean {
      if (elsewhere) return false;
      mine = s;
      tell();
      return true;
    },
    /** The person typed: this client decides the size again. The size to ask for once more, if another holds. */
    typed(): Size | null {
      if (!elsewhere) return null;
      pty = mine;
      tell();
      return mine;
    },
    /** It left for good (its tab closed): the node stops streaming it here. Not for a terminal only hidden. */
    detach() {
      if (gone) return;
      gone = true;
      stops.forEach((stop) => stop());
      host.ask({ t: "terminal.detach", terminal }).catch(() => undefined);
    },
  };
}
