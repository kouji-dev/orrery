/**
 * `orrery-client/1` from TypeScript (plan 36 task 10, decision 0038).
 *
 * A client the host started reads `ORRERY_ENDPOINT` (`pipe:<name>` with the
 * `tty` grant — a named pipe on Windows, a Unix socket elsewhere, decision
 * 0066 §4 — `stdio` without) and `ORRERY_TOKEN`, attaches, and then gets
 * `client/frames` and sends `control/*`. The channel itself is `@getorrery/ext`'s
 * `connect` — one implementation of the wire for every Node client — and this
 * file gives it the AG-UI [`Frame`] type.
 */

import net from "node:net";

import { CLIENT_PROTOCOL, connect, type Client, type ConnectOptions } from "@getorrery/ext";

import { type Frame, frameOf } from "./events.js";

export { CLIENT_PROTOCOL };

/** The channel to the host, with frames typed as this package's [`Frame`]. */
export interface ClientChannel extends Omit<Client, "frames"> {
  frames(): AsyncIterable<Frame>;
}

/**
 * The socket a `pipe:<name>` endpoint names: `\\.\pipe\<name>` on Windows,
 * the socket's path elsewhere; `undefined` for any other endpoint.
 */
export function pipePath(endpoint: string, platform: string = process.platform): string | undefined {
  if (!endpoint.startsWith("pipe:")) return undefined;
  const name = endpoint.slice("pipe:".length);
  return platform === "win32" && !name.startsWith("\\\\") ? `\\\\.\\pipe\\${name}` : name;
}

/** Attach over `ORRERY_ENDPOINT` + `ORRERY_TOKEN`, or the `input` / `output` given. */
export async function connectClient(options: ConnectOptions = {}): Promise<ClientChannel> {
  const endpoint = (options.env ?? process.env)["ORRERY_ENDPOINT"] ?? "";
  const path = options.input && options.output ? undefined : pipePath(endpoint);
  // `tcp://` and `stdio` are `@getorrery/ext`'s to open; a pipe is opened here.
  if (path !== undefined) {
    const socket = net.createConnection(path);
    await new Promise<void>((resolve, reject) => {
      socket.once("connect", resolve);
      socket.once("error", (e) => reject(new Error(`cannot reach the host at ${endpoint} (${e.message})`)));
    });
    options = { ...options, input: socket, output: socket };
  }
  const channel = (await connect(options)) as unknown as ClientChannel;
  const raw = channel.frames.bind(channel);
  channel.frames = async function* () {
    for await (const f of raw()) {
      const frame = frameOf(f);
      if (frame) yield frame;
    }
  };
  return channel;
}
