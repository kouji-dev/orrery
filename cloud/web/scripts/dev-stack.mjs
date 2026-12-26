// `pnpm -C cloud/web dev:stack`: the web app against the real stack.
//
//   orrery-cloud   http://127.0.0.1:8787  CLOUD_DEV=1, file DB in cloud/web/.dev/
//   orrery-relay   http://127.0.0.1:8790  (nodes dial it; the chat reaches it through /relay/attach)
//   ng serve       http://localhost:4310  /api → cloud, /relay/attach → relay /client
//
// Ports: CLOUD_WEB_PORT, CLOUD_PORT, RELAY_PORT. Ctrl C stops all three
// (each by its own handle). The sign-in link is printed as `SIGN IN →`.

import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

import { fromEnvFile } from "./env-file.mjs";

import { MAGIC_LINK, WEB, start, startServers } from "./stack.mjs";

// GITHUB_* from cloud/.env when present; the process env wins; values never printed.
const envFile = join(WEB, "..", ".env");
if (existsSync(envFile)) {
  const got = fromEnvFile(readFileSync(envFile, "utf8"));
  Object.assign(process.env, got);
  if (Object.keys(got).length) process.stdout.write(`loaded from cloud/.env: ${Object.keys(got).join(", ")}
`);
}

const webPort = Number(process.env.CLOUD_WEB_PORT ?? 4310);
const cloudPort = Number(process.env.CLOUD_PORT ?? 8787);
const relayPort = Number(process.env.RELAY_PORT ?? 8790);

const onLine = (tag, line) => {
  process.stdout.write(`[${tag}] ${line}\n`);
  const m = MAGIC_LINK.exec(line);
  if (m) process.stdout.write(`\n  SIGN IN → ${m[1]}\n\n`);
};

const stack = await startServers({ webPort, cloudPort, relayPort }, onLine);
const ng = start("web", process.execPath, [join(WEB, "node_modules/@angular/cli/bin/ng.js"), "serve", "--port", String(webPort), "--host", "localhost"], {
  cwd: WEB,
  env: { CLOUD_PORT: String(cloudPort), RELAY_PORT: String(relayPort) },
  onLine,
});

const { env } = stack;
process.stdout.write(`
  Orrery Cloud (dev)  ${env.webUrl}
  API                 ${env.cloudUrl}   relay ${env.relayUrl}
  database            ${env.cloud.CLOUD_DATABASE_URL}
  the desktop app dev build joins its own node to this Cloud (once; the database is kept), so start the desktop app and it is online.
  another computer    orrery node join ${env.relayUrl} --cloud ${env.cloudUrl}   (a second run says "already joined")

`);

let stopping = false;
const stop = () => {
  if (stopping) return;
  stopping = true;
  if (ng.exitCode === null) ng.kill();
  stack.stop();
  setTimeout(() => process.exit(0), 500);
};
process.on("SIGINT", stop);
process.on("SIGTERM", stop);
for (const p of [ng, ...stack.procs]) p.on("exit", (code) => !stopping && (process.stdout.write(`a process exited (${code}); stopping\n`), stop()));
