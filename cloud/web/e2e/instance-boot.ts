/**
 * What a booked instance needs to really boot on the fake Hetzner (plan 10,
 * test C with `OWN_INSTANCE_BOOT=1`), on Docker Desktop:
 *
 * - a Linux `orrery` (`OWN_LINUX_BIN`, else built in Docker into the volume
 *   `orrery-stack-target`, as `scripts/stack/stack.py` does);
 * - a release served over **https** (install.sh takes plain http from loopback
 *   only), with a throwaway CA the server image trusts;
 * - the server image: `orrery-ubu-cloudinit:24.04` (docs/stack-walkthrough.md
 *   "Instance join on Ubuntu") plus that CA;
 * - a registry holding the glibc stand-in as the universal image.
 *
 * Every container, volume and image made here carries the run's label and is
 * removed by `stop()` — by that label, never by name.
 */
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { type Server, createServer } from "node:https";
import { basename, join } from "node:path";
import { gzipSync } from "node:zlib";

import { REPO } from "../scripts/stack.mjs";

/** The image every fake Hetzner server boots (systemd + cloud-init, NoCloud). */
const BASE_IMAGE = process.env["OWN_BOOT_BASE_IMAGE"] ?? "orrery-ubu-cloudinit:24.04";
const STANDIN_DIR = join(REPO, "harness/core/crates/orrery-cli/tests/docker-node");
/** How a server container reaches this machine's 127.0.0.1 listeners on Docker Desktop. */
export const HOST = "host.docker.internal";
const LABEL_KEY = "orrery.own-e2e";

export interface InstanceBoot {
  /** Variables for `orrery-cloud` (its fake Hetzner boots servers for real). */
  cloudEnv: Record<string, string>;
  /** `<key>=<value>` on every container this run made. */
  label: string;
  /** Lines worth printing at the end. */
  notes: string[];
  stop: () => Promise<void>;
}

function docker(args: string[], opts: { input?: string; timeout?: number } = {}): string {
  const r = spawnSync("docker", args, { encoding: "utf8", input: opts.input, timeout: opts.timeout ?? 120_000, maxBuffer: 64 << 20 });
  if (r.status !== 0) throw new Error(`docker ${args.slice(0, 3).join(" ")} failed (${r.status}): ${(r.stderr || r.stdout || String(r.error ?? "")).slice(-800)}`);
  return r.stdout.trim();
}

/** One-file `.tar.gz` (ustar) at gzip level 1: the debug binary is large. */
function tarGz(name: string, data: Buffer): Buffer {
  const h = Buffer.alloc(512, 0);
  const put = (s: string, off: number, len: number) => h.write(s.slice(0, len), off, "ascii");
  const oct = (n: number, len: number) => n.toString(8).padStart(len - 1, "0") + "\0";
  put(name, 0, 100);
  put(oct(0o755, 8), 100, 8);
  put(oct(0, 8), 108, 8);
  put(oct(0, 8), 116, 8);
  put(oct(data.length, 12), 124, 12);
  put(oct(Math.floor(Date.now() / 1000), 12), 136, 12);
  h.fill(0x20, 148, 156);
  put("0", 156, 1);
  put("ustar\0", 257, 6);
  put("00", 263, 2);
  let sum = 0;
  for (const b of h) sum += b;
  put(sum.toString(8).padStart(6, "0") + "\0 ", 148, 8);
  const pad = Buffer.alloc((512 - (data.length % 512)) % 512, 0);
  return gzipSync(Buffer.concat([h, data, pad, Buffer.alloc(1024, 0)]), { level: 1 });
}

/** The Linux `orrery`: `OWN_LINUX_BIN`, else a debug build in Docker (stack.py's recipe). */
function linuxBin(tmp: string, say: (l: string) => void): string {
  const given = process.env["OWN_LINUX_BIN"];
  if (given) {
    if (!existsSync(given)) throw new Error(`OWN_LINUX_BIN=${given} does not exist`);
    return given;
  }
  const out = join(tmp, "linux");
  mkdirSync(out, { recursive: true });
  say("building a Linux orrery in Docker (rust:1.95-bookworm, volume orrery-stack-target) ...");
  const r = spawnSync(
    "docker",
    ["run", "--rm", "--label", `${LABEL_KEY}=build`, "-v", `${REPO}:/src:ro`, "-v", "orrery-stack-cargo:/usr/local/cargo/registry", "-v", "orrery-stack-target:/target",
      "-v", `${out}:/out`, "-e", "CARGO_TARGET_DIR=/target", "-w", "/src", "rust:1.95-bookworm", "sh", "-c",
      "cargo build -p orrery-cli --bin orrery && cp /target/debug/orrery /out/orrery"],
    { encoding: "utf8", timeout: 3_600_000, maxBuffer: 256 << 20 },
  );
  if (r.status !== 0) throw new Error(`the Linux build failed: ${(r.stderr ?? "").slice(-1500)}`);
  return join(out, "orrery");
}

/** A CA and a certificate for `host.docker.internal`, made by the base image's openssl. */
function tls(dir: string): { ca: string; key: Buffer; cert: Buffer } {
  mkdirSync(dir, { recursive: true });
  const script = [
    "set -e; cd /out",
    'openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.pem -days 2 -subj "/CN=orrery own-e2e CA" -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign" 2>/dev/null',
    `openssl req -newkey rsa:2048 -nodes -keyout key.pem -out srv.csr -subj "/CN=${HOST}" 2>/dev/null`,
    `printf 'subjectAltName=DNS:${HOST}\\nbasicConstraints=CA:FALSE\\nextendedKeyUsage=serverAuth\\n' > ext.cnf`,
    "openssl x509 -req -in srv.csr -CA ca.pem -CAkey ca.key -CAcreateserial -out cert.pem -days 2 -extfile ext.cnf 2>/dev/null",
    "chmod 644 *",
  ].join("; ");
  docker(["run", "--rm", "--label", `${LABEL_KEY}=tls`, "--entrypoint", "sh", "-v", `${dir}:/out`, BASE_IMAGE, "-c", script]);
  return { ca: join(dir, "ca.pem"), key: readFileSync(join(dir, "key.pem")), cert: readFileSync(join(dir, "cert.pem")) };
}

/** Start everything a server boots against; `cloudEnv` goes to `orrery-cloud`. */
export async function instanceBoot(tmp: string, say: (l: string) => void): Promise<InstanceBoot> {
  const run = basename(tmp);
  const label = `${LABEL_KEY}=${run}`;
  const image = `orrery-own-e2e-ubu:${run.toLowerCase().replace(/[^a-z0-9_.-]/g, "-")}`;
  const notes: string[] = [];
  const cleanups: (() => Promise<void> | void)[] = [];
  const stop = async () => {
    for (const c of cleanups.reverse()) {
      try {
        await c();
      } catch (e) {
        say(`cleanup: ${String(e)}`);
      }
    }
  };
  try {
    docker(["version", "--format", "{{.Server.Version}}"], { timeout: 30_000 });
    docker(["image", "inspect", BASE_IMAGE], { timeout: 30_000 });
  } catch (e) {
    throw new Error(`OWN_INSTANCE_BOOT=1 needs Docker and the image ${BASE_IMAGE} (docs/stack-walkthrough.md "Instance join on Ubuntu"): ${String(e)}`);
  }
  // Every container labelled with this run's label (the servers, the registry), with the servers' disks.
  cleanups.push(() => {
    const ids = docker(["ps", "-aq", "--filter", `label=${label}`]).split(/\s+/).filter(Boolean);
    const disks = docker(["ps", "-a", "--filter", `label=${label}`, "--filter", "label=orrery.fake-hetzner.server", "--format", "{{.Names}}"]).split(/\s+/).filter(Boolean);
    if (ids.length) docker(["rm", "-f", "-v", ...ids]);
    for (const n of disks) spawnSync("docker", ["volume", "rm", `${n}-docker`, `${n}-containerd`], { encoding: "utf8" });
    say(`docker: removed ${ids.length} container(s) labelled ${label}`);
  });

  try {
    const bin = linuxBin(tmp, say);
    const certs = tls(join(tmp, "boot-tls"));

    // The server image: the base plus the CA (as the landing site's certificate would be trusted).
    const ctx = join(tmp, "boot-image");
    mkdirSync(ctx, { recursive: true });
    writeFileSync(join(ctx, "ca.crt"), readFileSync(certs.ca));
    writeFileSync(
      join(ctx, "Dockerfile"),
      `FROM ${BASE_IMAGE}\nCOPY ca.crt /usr/local/share/ca-certificates/orrery-own-e2e.crt\nRUN if command -v update-ca-certificates >/dev/null; then update-ca-certificates; fi\nLABEL ${label}\n`,
    );
    say(`server image ${image} ...`);
    docker(["build", "-q", "-t", image, ctx], { timeout: 600_000 });
    cleanups.push(() => void spawnSync("docker", ["rmi", "-f", image], { encoding: "utf8" }));

    // The universal image: the glibc stand-in, in a registry the servers pull from.
    say("registry + stand-in image ...");
    const reg = docker(["run", "-d", "--label", label, "-p", "0:5000", "registry:2"]);
    const regPort = Number(/:(\d+)\s*$/m.exec(docker(["port", reg, "5000/tcp"]))?.[1]);
    if (!regPort) throw new Error("the registry published no port");
    docker(["build", "-q", "-t", "orrery-stack:standin", STANDIN_DIR], { timeout: 900_000 });
    // Published on every interface (as walkthrough.py does): Docker Desktop's engine pushes
    // to `localhost:<port>` from its VM, which a port published on 127.0.0.1 only does not reach.
    const pushTag = `localhost:${regPort}/orrery-standin:1`;
    docker(["tag", "orrery-stack:standin", pushTag]);
    cleanups.push(() => void spawnSync("docker", ["rmi", pushTag], { encoding: "utf8" }));
    for (let i = 0; ; i += 1) {
      try {
        docker(["push", "-q", pushTag], { timeout: 300_000 });
        break;
      } catch (e) {
        if (i >= 10) throw e;
        await new Promise((r) => setTimeout(r, 1000));
      }
    }
    const daemon = join(tmp, "boot-daemon.json");
    writeFileSync(daemon, JSON.stringify({ "insecure-registries": [`${HOST}:${regPort}`] }));

    // The release, over https as the landing site serves it: install.sh with this
    // release's manifest as LATEST_URL (the one line that differs), the manifest, the archive.
    say("release archive ...");
    const archiveName = "orrery-0.0.0-e2e-x86_64-unknown-linux-musl.tar.gz";
    const archive = tarGz("orrery", readFileSync(bin));
    const sha = createHash("sha256").update(archive).digest("hex");
    let base = "";
    const release: Server = createServer({ key: certs.key, cert: certs.cert }, (req, res) => {
      const path = (req.url ?? "/").split("?")[0];
      say(`release ${req.method} ${path}`);
      if (path === "/install.sh") {
        const src = readFileSync(join(REPO, "landing/install.sh"), "utf8").replace(/^LATEST_URL=.*$/m, `LATEST_URL="${base}/harness-latest.json"`);
        return void res.writeHead(200, { "content-type": "text/plain" }).end(src);
      }
      if (path === "/harness-latest.json")
        return void res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ version: "0.0.0-e2e", targets: { "x86_64-unknown-linux-musl": { url: `${base}/${archiveName}`, sha256: sha, size: archive.length } } }));
      if (path === `/${archiveName}`) return void res.writeHead(200, { "content-type": "application/gzip", "content-length": archive.length }).end(archive);
      return void res.writeHead(404).end();
    });
    await new Promise<void>((r) => release.listen(0, "127.0.0.1", r));
    const relPort = (release.address() as { port: number }).port;
    base = `https://${HOST}:${relPort}`;
    cleanups.push(() => new Promise<void>((r) => release.close(() => r())));
    notes.push(`boot: ${image} (${BASE_IMAGE} + CA), registry 127.0.0.1:${regPort}, release ${base} (${(archive.length / 1e6).toFixed(0)} MB)`);

    return {
      label,
      notes,
      stop,
      cloudEnv: {
        FAKE_HETZNER_BOOT: `docker:${image}`,
        FAKE_HETZNER_HOST_ALIAS: HOST,
        FAKE_HETZNER_DOCKER_CONFIG: daemon,
        FAKE_HETZNER_LABEL: label,
        // The fake rewrites 127.0.0.1 in the user data to the host alias.
        CLOUD_INSTALL_URL: `https://127.0.0.1:${relPort}/install.sh`,
        CLOUD_IMAGE: `${HOST}:${regPort}/orrery-standin:1`,
      },
    };
  } catch (e) {
    await stop();
    throw e;
  }
}

/** A command as root on a booted server (its container). */
export function inServer(container: string, cmd: string[], input?: string): { code: number | null; out: string } {
  const r = spawnSync("docker", ["exec", ...(input !== undefined ? ["-i"] : []), "-e", "HOME=/root", container, ...cmd], { encoding: "utf8", input, timeout: 120_000 });
  return { code: r.status, out: `${r.stdout ?? ""}${r.stderr ?? ""}` };
}

