/**
 * `orrery-client/1` from TypeScript (plan 36 task 10, decision 0038).
 *
 * A client the host started reads `ORRERY_ENDPOINT` (`tcp://host:port` with the
 * `tty` grant, `stdio` without) and `ORRERY_TOKEN`, attaches, and then gets
 * `client/frames` and sends `control/*`. The channel itself is `@orrery/ext`'s
 * `connect` — one implementation of the wire for every Node client — and this
 * file gives it the AG-UI [`Frame`] type.
 */

import { CLIENT_PROTOCOL, connect, type Client, type ConnectOptions } from "@orrery/ext";

import type { Frame } from "./events.js";

export { CLIENT_PROTOCOL };

/** The channel to the host, with frames typed as this package's [`Frame`]. */
export interface ClientChannel extends Omit<Client, "frames"> {
  frames(): AsyncIterable<Frame>;
}

/** Attach over `ORRERY_ENDPOINT` + `ORRERY_TOKEN`, or the `input` / `output` given. */
export async function connectClient(options?: ConnectOptions): Promise<ClientChannel> {
  return (await connect(options)) as unknown as ClientChannel;
}
