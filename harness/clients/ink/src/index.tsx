/**
 * The package entry, `@getorrery/client-ink`: the client as a library
 * (`createClient`, decision 0093) and its parts. `src/bin.tsx` is the shipped
 * client, `createClient().run()`: `orrery --ui ink` starts it, and a third
 * party runs the same file by hand against `orrery serve`.
 *
 * Everything it needs arrives in two ways and no others — `--endpoint` or
 * `ORRERY_ENDPOINT` — because that is the whole contract a third-party client
 * has to implement. See the README.
 */

import { render } from "ink";

import { DRAWS } from "./draws.js";
import { AguiSession, connectClient, type ClientChannel, type Frame, type WebSocketCtor } from "@getorrery/client/node";

import { App, type Connection } from "./app.js";
import { probe } from "@getorrery/anim";
import { ready as binderReady } from "@getorrery/bind";
import { framed } from "./cursor.js";
import { setGraphics, setReduced } from "./mark.js";
import { showPictures } from "./picture.js";
import { accessFrom, restoreColours } from "./paint.js";
import { historyDir, keepHistoryIn } from "./screen.js";

export { App, type AppProps, type Connection } from "./app.js";
export { registerRenderer, rendererFor, registered, componentLines, type CustomProps, type CustomRenderer } from "./registry.js";
export { createClient, probeCase, type Client, type ClientOptions, type ComponentProps } from "./client.js";
export { SurfaceNode, COMPONENTS, type Drawable, type SurfaceProps } from "./surfaces/index.js";

/** The lowest Node this client runs on. Ink 5 and vitest 4 both want it. */
export const NODE_FLOOR = "20.19.0";

/** Compare two dotted versions. */
function older(a: string, b: string): boolean {
  const left = a.split(".").map((n) => Number.parseInt(n, 10) || 0);
  const right = b.split(".").map((n) => Number.parseInt(n, 10) || 0);
  for (let i = 0; i < 3; i += 1) {
    if ((left[i] ?? 0) !== (right[i] ?? 0)) return (left[i] ?? 0) < (right[i] ?? 0);
  }
  return false;
}

/** A message a person can act on, rather than a stack trace. */
export class Misconfigured extends Error {}

/** Refuse to start on a Node too old for Ink, saying so plainly. */
export function checkNode(version: string = process.versions.node): void {
  if (older(version, NODE_FLOOR)) {
    throw new Misconfigured(
      `this client needs Node ${NODE_FLOOR} or newer (found ${version}).\n` +
        `Install a newer Node, or run \`orrery\` without \`--ui ink\` for the built-in TUI.`,
    );
  }
}

/** `--endpoint URL`, else `$ORRERY_ENDPOINT`, else a message that says what to do. */
export function resolveEndpoint(argv: string[], env: NodeJS.ProcessEnv): string {
  const at = argv.indexOf("--endpoint");
  const flag = at >= 0 ? argv[at + 1] : undefined;
  const inline = argv.find((a) => a.startsWith("--endpoint="))?.slice("--endpoint=".length);
  const endpoint = flag ?? inline ?? env["ORRERY_ENDPOINT"];
  if (!endpoint) {
    throw new Misconfigured(
      "no endpoint. Pass `--endpoint http://127.0.0.1:PORT` (or `wss://<relay>/client/<machine-id>/<session>` with `--token`) " +
        "or set `ORRERY_ENDPOINT`.\n" +
        "`orrery serve` prints one; `orrery --ui ink` sets it for you; `orrery machines` lists remote ones.",
    );
  }
  return endpoint;
}

/** `--session ID`, else `$ORRERY_SESSION`, else the kernel's default session. */
export function resolveSession(argv: string[], env: NodeJS.ProcessEnv): string {
  const at = argv.indexOf("--session");
  return (at >= 0 ? argv[at + 1] : undefined) ?? env["ORRERY_SESSION"] ?? "default";
}

/** A `Connection` that also knows how to stop its own pump. */
export interface ProcessConnection extends Connection {
  /** Close the frame stream, so `<App>` can unmount. */
  close(): void;
}

/**
 * A `Connection` over an `AguiSession`.
 *
 * One passive subscription, `GET /events`, carries everything: every run —
 * this client's and anybody else's — and the screen the host declares, which
 * the kernel re-sends on every subscription (decision 0002). A turn is started
 * with `turn.submit` and its frames arrive on that same stream. The queue is
 * what turns the subscription into the single stream `<App>` subscribes to
 * once. Nothing here reaches past `@getorrery/client`.
 */
export function sessionConnection(session: AguiSession): ProcessConnection & { ready: Promise<void> } {
  const waiting: Frame[] = [];
  let wake: (() => void) | null = null;
  let open = true;
  // Settled by the first frame, or by the error that ended the subscription
  // before any: over a WebSocket the connection is only made here, so a
  // refused token or an untrusted certificate shows up nowhere else.
  const settle: { arrived: () => void; failed: (error: Error) => void } = {
    arrived: () => {},
    failed: () => {},
  };
  const ready = new Promise<void>((resolve, reject) => {
    settle.arrived = resolve;
    settle.failed = reject;
  });
  // A caller that never awaits `ready` must not see an unhandled rejection.
  ready.catch(() => {});

  const push = (frame: Frame): void => {
    settle.arrived();
    waiting.push(frame);
    const resume = wake;
    wake = null;
    resume?.();
  };

  // The subscription runs for the life of the connection.
  void (async () => {
    try {
      for await (const frame of session.events()) {
        if (!open) return;
        push(frame);
      }
      settle.failed(new Error("the stream ended before the first frame"));
    } catch (error) {
      // The kernel went away: the stream ends, and so does the app.
      settle.failed(error instanceof Error ? error : new Error(String(error)));
    }
    open = false;
    const resume = wake as (() => void) | null;
    wake = null;
    resume?.();
  })();

  return {
    ready,
    async *frames(): AsyncIterable<Frame> {
      while (open) {
        while (waiting.length > 0) yield waiting.shift()!;
        if (!open) return;
        await new Promise<void>((resolve) => {
          wake = resolve;
        });
      }
    },
    close(): void {
      open = false;
      const resume = wake;
      wake = null;
      resume?.();
    },
    attach: (s, since) => session.attach(s, since),
    // The frames arrive on the subscription; `run` would show this client
    // only its own turn, and not the screen.
    submit: (text: string) => session.submit(text),
    cancel: (turn) => session.cancel(turn),
    answer: (prompt, answer) => session.answer(prompt, answer),
    intent: (surface, value) => session.intent(surface, value),
    uiIntent: (node, action, value) => session.uiIntent(node, action, value),
    command: (name, args) => session.command(name, args),
    watch: (ext, key, onChange) => session.watch(ext, key, onChange),
    get conn() {
      return session.conn;
    },
  };
}

/** Which way in an endpoint is: the client role's channel, or `serve`'s HTTP listener. */
export function endpointKind(endpoint: string): "channel" | "http" | "ws" {
  if (/^wss?:\/\//.test(endpoint)) return "ws";
  return /^https?:\/\//.test(endpoint) ? "http" : "channel";
}

/** `--token T` (or `--token=T`), else `$ORRERY_CLOUD_TOKEN` (the client token `orrery login` stores in ~/.orrery/cloud.json). */
export function resolveToken(argv: string[], env: NodeJS.ProcessEnv): string | undefined {
  const at = argv.indexOf("--token");
  const flag = at >= 0 ? argv[at + 1] : undefined;
  const inline = argv.find((a) => a.startsWith("--token="))?.slice("--token=".length);
  return flag || inline || env["ORRERY_CLOUD_TOKEN"] || undefined;
}

/**
 * A `Connection` over `orrery-client/1` (plan 36 task 10, decision 0038): the
 * channel an installed Ink package is handed in `ORRERY_ENDPOINT`. Attaching
 * happened when the channel connected, so `attach` only means something as a
 * re-attach from a `seq`.
 */
export function channelConnection(channel: ClientChannel): ProcessConnection {
  return {
    frames: () => channel.frames(),
    close: () => channel.close(),
    attach: async (_session, since) => {
      if (since !== undefined) await channel.reattach(since);
    },
    submit: (text) => channel.submit(text),
    // The channel has one turn in flight, so a cancel names none.
    cancel: async () => {
      await channel.cancel();
    },
    answer: async (prompt, answer) => {
      await channel.consent(prompt, answer);
    },
    intent: async (surface, value) => {
      await channel.intent(surface, value);
    },
    uiIntent: async (node, action, value) => {
      await channel.uiIntent(node, action, value);
    },
    command: async (name, args) => {
      await channel.command(name, args);
    },
    watch: (ext, key, onChange) => channel.watch(ext, key, onChange),
  };
}

/**
 * Attach over a WebSocket (the relay, or a node's `/ws`) and wait for the
 * first frame, so a refusal is a sentence before the screen opens, never an
 * empty screen that waits forever. The connection is only made when the
 * frames are asked for; a browser-style socket reports neither the HTTP
 * status nor the TLS error, so the message names every likely cause.
 */
export async function connectWs(
  endpoint: string,
  id: string,
  token: string | undefined,
  env: NodeJS.ProcessEnv,
  options: { WebSocket?: WebSocketCtor } = {},
): Promise<ProcessConnection> {
  const session = AguiSession.connect(endpoint, { ...(token ? { token } : {}), ...options });
  session.declare("ink", DRAWS);
  let connection: (ProcessConnection & { ready: Promise<void> }) | null = null;
  try {
    await session.attach(id);
    connection = sessionConnection(session);
    await connection.ready;
    return connection;
  } catch (error) {
    connection?.close();
    const tls =
      endpoint.startsWith("wss://") && !env["NODE_EXTRA_CA_CERTS"]
        ? "If the relay's certificate is from a private CA (a dev stack's `cloud.tls_ca`), trust it: NODE_EXTRA_CA_CERTS=<ca.pem>. "
        : "";
    throw new Error(
      `cannot attach through ${endpoint} (${error instanceof Error ? error.message : String(error)}). ` +
        (token ? "The token may be wrong or expired. " : "No token: pass `--token` or set `ORRERY_CLOUD_TOKEN`. ") +
        tls +
        "Run `orrery login` to sign in, and `orrery machines` to see which machines are online.",
    );
  }
}

/** Start. */
export async function main(argv = process.argv.slice(2), env = process.env): Promise<void> {
  checkNode();
  // The WebAssembly binder (decision 0095) compiles while the session connects; awaited
  // before the first draw. The catch only defers a failure to that await.
  const binder = binderReady();
  binder.catch(() => {});
  const endpoint = resolveEndpoint(argv, env);
  const id = resolveSession(argv, env);
  let connection: ProcessConnection;
  if (endpointKind(endpoint) === "ws") {
    connection = await connectWs(endpoint, id, resolveToken(argv, env), env);
  } else if (endpointKind(endpoint) === "http") {
    // `orrery serve` by hand: the HTTP listener.
    const session = AguiSession.connect(endpoint);
    // No manifest over HTTP: say what Ink draws, so the host knows it can
    // answer consent (decision 0041 §2).
    session.declare("ink", DRAWS);
    try {
      await session.attach(id);
    } catch (error) {
      // `fetch failed` on its own tells a person nothing they can act on.
      throw new Error(
        `cannot reach the kernel at ${endpoint} (${
          error instanceof Error ? error.message : String(error)
        }). Is \`orrery serve\` still running?`,
      );
    }
    connection = sessionConnection(session);
  } else {
    // Started by the host as an installed package: `orrery-client/1` on the
    // channel it named, proved by `ORRERY_TOKEN`.
    connection = channelConnection(
      await connectClient({
        env: { ...env, ORRERY_ENDPOINT: endpoint, ORRERY_SESSION: id },
        cols: process.stdout.columns,
        rows: process.stdout.rows,
      }),
    );
  }
  // The whole screen, the layout the host declares (decision 0002): the
  // alternate screen, given back on the way out, whatever the way out is.
  await binder;
  // `[ui] motion` and `[ui] screenReader`, as the host wrote them (decision 0003).
  const access = accessFrom(env);
  setReduced(access.reducedMotion);
  const tty = process.stdout.isTTY === true;
  // A screen reader keeps the primary screen: what settled stays in scrollback to be read.
  const fullscreen = tty && !access.screenReader;
  // What the terminal can show (decision 0043): asked once, 200 ms at most,
  // before Ink takes the keyboard; ORRERY_GRAPHICS=none skips it.
  if (tty && process.stdin.isTTY === true) {
    const caps = await probe({ input: process.stdin, write: (s) => process.stdout.write(s) });
    // The mark's image plays on its own clock: reduced motion draws the still pixel mark instead.
    setGraphics({ protocol: access.reducedMotion ? null : caps.protocol, cell: { w: caps.cellPx[0], h: caps.cellPx[1] } });
    // A catalog `image` as a picture where the terminal shows its type (as ratatui).
    showPictures(caps.protocol);
    keepHistoryIn(historyDir());
  }
  // The cursor hidden through every frame, each frame one synchronized update
  // (decision 0033 §3); given back, shown, on the way out.
  let unframe: (() => void) | null = null;
  const leave = (): void => {
    unframe?.();
    unframe = null;
    restoreColours((s) => process.stdout.write(s));
    if (fullscreen) process.stdout.write("\x1b[?1049l");
  };
  if (fullscreen) {
    process.stdout.write("\x1b[?1049h");
    unframe = framed(process.stdout);
    process.on("exit", leave);
  }
  // The exit summary (element L2·35) goes to the normal screen, after it is
  // given back.
  let summary = "";
  const app = render(
    <App
      connection={connection}
      session={id}
      screenReader={access.screenReader}
      onLeave={(text) => {
        summary = text;
      }}
    />,
    { exitOnCtrlC: false },
  );
  try {
    await app.waitUntilExit();
  } finally {
    connection.close();
    leave();
    if (summary !== "") process.stdout.write(`${summary}\n`);
  }
}
