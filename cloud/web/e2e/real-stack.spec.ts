/**
 * The web app against the real stack (no mocks): `orrery-cloud` (CLOUD_DEV,
 * a fresh file database), `orrery-relay`, the dev server with its proxy, and
 * an `orrery` node joined with a device code and run with the fixture
 * provider (no paid API).
 *
 *   ORRERY_REAL_STACK=1 pnpm -C cloud/web exec playwright test e2e/real-stack.spec.ts
 *
 * Sign in by magic link (read off the server's log) → approve the node's
 * pairing code at /pair → the machine shows online → New session (repo,
 * Run on, agent, first message) → the fixture turn in the chat through the
 * relay → answer its consent → the next turn.
 */
import type { ChildProcess } from "node:child_process";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { expect, test } from "@playwright/test";

import { MAGIC_LINK, REPO, WEB, build, orreryCopy, start, startServers, waitHttp } from "../scripts/stack.mjs";

const REAL = process.env["ORRERY_REAL_STACK"] === "1";
const STREAMS = join(REPO, "harness/clients/conformance/streams");
const PORTS = { webPort: Number(process.env["REAL_WEB_PORT"] ?? 4321), cloudPort: Number(process.env["REAL_CLOUD_PORT"] ?? 8797), relayPort: Number(process.env["REAL_RELAY_PORT"] ?? 8799) };

test.skip(!REAL, "set ORRERY_REAL_STACK=1 to run against orrery-cloud, orrery-relay and a node");
test.describe.configure({ mode: "serial", timeout: 300_000 });

interface Stack {
  web: string;
  relay: string;
  cloud: string;
  tmp: string;
  repo: string;
  exe: string;
  env: Record<string, string>;
  ws: string;
  log: string[];
  procs: ChildProcess[];
  stopServers: () => void;
}

let S: Stack;

/** Wait for a line matching `re` in the captured log (from `from` on). */
async function logLine(re: RegExp, from = 0, ms = 30_000): Promise<RegExpExecArray> {
  const until = Date.now() + ms;
  while (Date.now() < until) {
    for (let i = from; i < S.log.length; i += 1) {
      const m = re.exec(S.log[i]!);
      if (m) return m;
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`no log line matching ${re} in ${ms / 1000} s; last lines:\n${S.log.slice(-25).join("\n")}`);
}

test.beforeAll(async () => {
  test.setTimeout(600_000);
  // REAL_STACK_SKIP_BUILD=1: use the binaries already in the target directory.
  if (!process.env["REAL_STACK_SKIP_BUILD"]) build(["orrery-cloud", "orrery-relay", "orrery-cli"]);
  const tmp = mkdtempSync(join(tmpdir(), "orrery-webstack-"));
  const log: string[] = [];
  const onLine = (tag: string, line: string) => {
    log.push(`[${tag}] ${line}`);
    if (process.env["REAL_STACK_LOG"]) process.stdout.write(`[${tag}] ${line}\n`);
  };
  const servers = await startServers({ ...PORTS, dataDir: join(tmp, "cloud"), skipBuild: true }, onLine);
  const procs: ChildProcess[] = [...servers.procs];
  const ng = start("web", process.execPath, [join(WEB, "node_modules/@angular/cli/bin/ng.js"), "serve", "--port", String(PORTS.webPort), "--host", "localhost"], {
    cwd: WEB,
    env: { CLOUD_PORT: String(PORTS.cloudPort), RELAY_PORT: String(PORTS.relayPort) },
    onLine,
  });
  procs.push(ng);
  await waitHttp(servers.env.webUrl, 180_000);

  // The node's own home, workspace and a git repository for the session.
  const home = join(tmp, "home");
  const ws = join(tmp, "ws");
  const repo = join(tmp, "repo");
  for (const d of [join(home, ".orrery"), join(home, "ProgramData"), ws, repo]) mkdirSync(d, { recursive: true });
  writeFileSync(join(repo, "README.md"), "# fixture repo\n");
  const git = (...args: string[]) => execFileSync("git", args, { cwd: repo, stdio: "pipe" });
  git("init", "-q", "-b", "main");
  git("-c", "user.email=e2e@example.com", "-c", "user.name=e2e", "add", ".");
  git("-c", "user.email=e2e@example.com", "-c", "user.name=e2e", "commit", "-q", "-m", "init");
  const env: Record<string, string> = {
    HOME: home,
    USERPROFILE: home,
    ProgramData: join(home, "ProgramData"),
    COMPUTERNAME: "webstack-node",
    HOSTNAME: "webstack-node",
    NO_COLOR: "1",
  };
  const exe = orreryCopy(join(tmp, "bin"));
  execFileSync(exe, ["--workspace", ws, "trust", "grant", ws], { env: { ...process.env, ...env }, stdio: "pipe" });
  execFileSync(exe, ["--workspace", ws, "trust", "grant", repo], { env: { ...process.env, ...env }, stdio: "pipe" });

  S = { web: servers.env.webUrl, relay: servers.env.relayUrl, cloud: servers.env.cloudUrl, tmp, repo, exe, env, ws, log, procs, stopServers: servers.stop };
});

test.afterAll(async () => {
  if (!S) return;
  for (const p of S.procs) if (p.exitCode === null && !p.killed) p.kill();
  S.stopServers();
  await new Promise((r) => setTimeout(r, 500));
  if (process.env["REAL_STACK_KEEP"]) {
    process.stdout.write(`kept ${S.tmp}
`);
    return;
  }
  try {
    rmSync(S.tmp, { recursive: true, force: true });
  } catch {
    /* a file still held; the OS cleans tmp */
  }
});

test("sign in by magic link → pair a node → start a session → fixture turn in the chat → answer consent", async ({ page }) => {
  test.setTimeout(300_000);

  // 1 · Sign in: the dev mailer prints the link to the server's log.
  await page.goto(`${S.web}/machines`);
  await expect(page).toHaveURL(/\/sign-in/);
  // GitHub is not configured on this server: the page says so instead of leaving for raw JSON.
  await page.getByRole("button", { name: "Continue with GitHub" }).click();
  await expect(page.getByRole("alert")).toContainText("GitHub sign-in is off on this server");
  const mark = S.log.length;
  await page.getByLabel("Email").fill("e2e@example.com");
  await page.getByRole("button", { name: "Email me a sign-in link" }).click();
  await expect(page.getByRole("heading", { name: "Check your inbox" })).toBeVisible();
  const link = (await logLine(MAGIC_LINK, mark))[1]!;
  await page.goto(link);
  await expect(page).toHaveURL(/\/machines$/);
  await expect(page.locator("#main").getByText("No machines yet.")).toBeVisible();

  // A permission rule in the user layer, written as the web app writes keys
  // (cookie session + X-CSRF-Token): the node fetches it when it joins
  // (deny, then ask, then allow), so a commit asks for consent.
  const csrf = (await page.context().cookies()).find((c) => c.name === "orrery_csrf")?.value ?? "";
  const put = await page.request.put(`${S.web}/api/v1/config`, {
    data: { keys: [{ key: "permissions.ask", value: ["tool(git.commit)"] }] },
    headers: { "X-CSRF-Token": csrf },
  });
  expect(put.status(), await put.text()).toBe(200);

  // 2 · Pair a node: `orrery node join` prints a code; approve it at /pair?code=.
  let joinErr = "";
  const joiner = start("join", S.exe, ["--workspace", S.ws, "node", "join", S.relay, "--cloud", S.cloud], {
    env: S.env,
    onLine: (t, l) => {
      joinErr += l + "\n";
      S.log.push(`[${t}] ${l}`);
    },
  });
  S.procs.push(joiner);
  const until = Date.now() + 30_000;
  let code: string | null = null;
  while (!code && Date.now() < until) {
    code = /approve the code ([A-Z0-9]{4}-[A-Z0-9]{4})/.exec(joinErr)?.[1] ?? null;
    if (!code) await new Promise((r) => setTimeout(r, 200));
  }
  expect(code, joinErr).toBeTruthy();
  await page.goto(`${S.web}/pair?code=${code}`);
  await expect(page.getByText("A machine wants to join your account")).toBeVisible();
  await page.getByRole("button", { name: "Approve" }).click();
  await expect(page.getByText("is paired")).toBeVisible();
  const joined = await new Promise<number | null>((resolve) => (joiner.exitCode !== null ? resolve(joiner.exitCode) : joiner.on("exit", resolve)));
  expect(joined, joinErr).toBe(0);

  // 3 · Run the node, fixture provider only: the first message gets a plain
  // turn; the next one (sent from the web chat) commits, which asks.
  const call = "0192f3a0-0000-7000-8000-0000000000c1";
  const commit = join(S.tmp, "commit.jsonl");
  writeFileSync(
    commit,
    [
      { t: "started", id: "msg_commit" },
      { t: "text-delta", text: "I will commit the notes." },
      { t: "tool-use-start", call, name: "git.commit" },
      { t: "tool-use-delta", call, json_fragment: JSON.stringify({ message: "add notes", paths: ["notes.md"] }) },
      { t: "tool-use-end", call },
      { t: "done", stop: "tool-use" },
    ]
      .map((l) => JSON.stringify(l))
      .join("\n") + "\n",
  );
  const text = join(STREAMS, "text-turn.jsonl");
  const fixtures = [text, commit, text, text, text, text].flatMap((f) => ["--provider", `fixture:${f}`]);
  const node = start("node", S.exe, ["--workspace", S.ws, "--state-dir", join(S.ws, ".orrery"), ...fixtures, "node", "run"], {
    env: S.env,
    onLine: (t, l) => S.log.push(`[${t}] ${l}`),
  });
  S.procs.push(node);

  await page.goto(`${S.web}/machines`);
  const card = page.locator("article.machine-card");
  await expect(card).toHaveCount(1, { timeout: 30_000 });
  await expect(card).toContainText("online", { timeout: 60_000 });

  // 4 · New session: repo first, then Run on, the agent, the first message.
  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await dialog.locator("#ns-repo").fill(S.repo);
  await dialog.getByRole("radio").first().click();
  await dialog.locator("textarea").fill("What is in here?");
  await dialog.getByRole("button", { name: "Start session" }).click();
  await expect(page).toHaveURL(/\/sessions\/[^/]+\/[^/?]+$/, { timeout: 15_000 });

  // 5 · The chat attaches through the relay (the late-join snapshot first), then
  // a message from the web: its turn asks for consent on this screen.
  const transcript = page.getByRole("log", { name: "Transcript" });
  await expect(transcript).toHaveAttribute("data-empty", "false", { timeout: 90_000 });
  await expect(page.locator(".session-status")).toHaveCount(0, { timeout: 90_000 });
  const input = page.getByRole("textbox", { name: "Message" });
  await input.fill("Commit the notes.");
  await input.press("Enter");
  await expect(transcript.getByRole("article", { name: "You" }).last()).toContainText("Commit the notes.", { timeout: 30_000 });
  await expect(transcript).toContainText("I will commit the notes.", { timeout: 60_000 });

  // 6 · Answer the consent from the web: the node settles it and the turn goes on.
  const consent = page.locator('[aria-label="Permission request"]').first();
  await expect(consent).toBeVisible({ timeout: 30_000 });
  await expect(consent).toContainText("commit");
  await consent.getByRole("button", { name: "Deny" }).click();
  await expect(page.locator('[aria-label="Permission request"]').getByRole("button", { name: "Deny" })).toHaveCount(0, { timeout: 30_000 });
  await expect(transcript).toContainText("three crates: proto, provider and kernel.", { timeout: 60_000 });
});
