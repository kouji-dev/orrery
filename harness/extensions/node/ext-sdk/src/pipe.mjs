// A `pipe:<name>` endpoint (decision 0066 §4): the per-spawn local socket the
// host made for one process — a named pipe on Windows, a Unix socket elsewhere.

import net from "node:net";

/**
 * The socket a `pipe:<name>` endpoint names: `\\.\pipe\<name>` on Windows,
 * the socket's path elsewhere; `undefined` for any other endpoint.
 */
export function pipePath(endpoint, platform = process.platform) {
  if (!endpoint?.startsWith("pipe:")) return undefined;
  const name = endpoint.slice("pipe:".length);
  return platform === "win32" && !name.startsWith("\\\\") ? `\\\\.\\pipe\\${name}` : name;
}

/** Connect to `path` (a socket path, or `{port, host}`), naming `endpoint` if it fails. */
export async function dial(path, endpoint) {
  const socket = typeof path === "string" ? net.createConnection(path) : net.connect(path.port, path.host);
  await new Promise((resolve, reject) => {
    socket.once("connect", resolve);
    socket.once("error", (e) => reject(new Error(`cannot reach the host at ${endpoint} (${e.message})`)));
  });
  return socket;
}
