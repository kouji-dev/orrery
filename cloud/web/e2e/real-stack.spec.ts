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
 *
 * Then GitHub sign-in against a protocol-faithful stand-in GitHub
 * (`e2e/fake-github.ts`): the server is restarted on the same database with
 * `GITHUB_OAUTH_BASE`/`GITHUB_API_BASE` pointing at it → "Continue with
 * GitHub" → the consent page → back signed in, linked to the magic-link
 * account by its verified primary email; again (same account); a tampered
 * `state`, a callback replayed in another browser and a Cancel each land on
 * `/sign-in?error=` with what to do. A real GitHub OAuth app stays the owner's step.
 */
import type { ChildProcess } from "node:child_process";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { type BrowserContext, type Page, expect, test } from "@playwright/test";

import { MAGIC_LINK, REPO, WEB, build, orreryCopy, stackEnv, start, startServers, waitHttp } from "../scripts/stack.mjs";
import { type FakeGitHub, startFakeGitHub } from "./fake-github";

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
  /** The running `orrery-cloud` (restarted with GitHub on), its copy and its env. */
  cloudProc: ChildProcess;
  cloudExe: string;
  cloudEnv: Record<string, string>;
  onLine: (tag: string, line: string) => void;
  /** The account the magic link signed in to. */
  accountId?: string;
  github?: FakeGitHub;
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

  S = {
    web: servers.env.webUrl,
    relay: servers.env.relayUrl,
    cloud: servers.env.cloudUrl,
    tmp,
    repo,
    exe,
    env,
    ws,
    log,
    procs,
    stopServers: servers.stop,
    cloudProc: servers.cloud,
    cloudExe: join(tmp, "cloud", "bin", `orrery-cloud${process.platform === "win32" ? ".exe" : ""}`),
    cloudEnv: stackEnv({ ...PORTS, dataDir: join(tmp, "cloud") }).cloud,
    onLine,
  };
});

test.afterAll(async () => {
  if (!S) return;
  await S.github?.close();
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
  // The link opens a page naming the account; only its button signs in
  // (security review I2: a mail scanner's fetch spends nothing).
  await page.goto(link);
  await expect(page.getByRole("heading", { name: "Sign in to Orrery" })).toBeVisible();
  await expect(page.getByText("e2e@example.com")).toBeVisible();
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(/\/machines$/);
  await expect(page.locator("#main").getByText("No machines yet.")).toBeVisible();
  const me = await page.request.get(`${S.web}/api/v1/me`);
  expect(me.status(), await me.text()).toBe(200);
  S.accountId = ((await me.json()) as { account: { id: string } }).account.id;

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

test("GitHub sign-in against a stand-in GitHub: consent → signed in and linked; again; tampered state, other browser and Cancel refused", async ({ browser }) => {
  test.setTimeout(240_000);
  expect(S.accountId, "the first test signs in by magic link").toBeTruthy();

  // A stand-in GitHub, and the server restarted on the same database with GitHub on.
  const clientId = "Iv1.e2e0000000000001";
  const clientSecret = "e2e-client-secret-0001";
  const gh = await startFakeGitHub({
    clientId,
    clientSecret,
    user: { id: 4242, login: "octo-e2e", name: "Octo E2E" },
    emails: [
      { email: "octo-secondary@example.com", primary: false, verified: true },
      { email: "e2e@example.com", primary: true, verified: true },
    ],
  });
  S.github = gh;
  if (S.cloudProc.exitCode === null) {
    const exited = new Promise((r) => S.cloudProc.once("exit", r));
    S.cloudProc.kill();
    await exited;
  }
  const cloud = start("cloud", S.cloudExe, [], {
    env: {
      ...S.cloudEnv,
      GITHUB_CLIENT_ID: clientId,
      GITHUB_CLIENT_SECRET: clientSecret,
      GITHUB_OAUTH_BASE: gh.url,
      GITHUB_API_BASE: gh.url,
      // Each attempt below is three or four calls to the `github` rate-limit group.
      CLOUD_RATE_LIMIT: "200",
    },
    onLine: S.onLine,
  });
  S.procs.push(cloud);
  S.cloudProc = cloud;
  await waitHttp(`${S.cloud}/healthz`, 30_000);

  const meOf = async (ctx: BrowserContext) => {
    const r = await ctx.request.get(`${S.web}/api/v1/me`);
    expect(r.status(), await r.text()).toBe(200);
    return ((await r.json()) as { account: { id: string; email: string | null; github_login: string | null } }).account;
  };

  /** A fresh browser on the sign-in page, through "Continue with GitHub" to the consent page. */
  const toConsent = async () => {
    const ctx = await browser.newContext();
    const page = await ctx.newPage();
    await page.goto(`${S.web}/machines`);
    await expect(page).toHaveURL(/\/sign-in/);
    await page.getByRole("button", { name: "Continue with GitHub" }).click();
    await expect(page).toHaveURL((u) => u.toString().startsWith(`${gh.url}/login/oauth/authorize?`));
    await expect(page.getByRole("heading", { name: "Authorize Orrery Cloud" })).toBeVisible();
    await expect(page.getByTestId("gh-scope")).toHaveText("read:user user:email");
    const authorize = new URL(page.url());
    expect(authorize.searchParams.get("client_id")).toBe(clientId);
    // The callback is CLOUD_BASE_URL's.
    expect(authorize.searchParams.get("redirect_uri")).toBe(`${S.web}/api/v1/auth/github/callback`);
    expect(authorize.searchParams.get("state")).toMatch(/^ocs_.{20,}/);
    return { ctx, page };
  };

  const refusedWith = async (page: Page, text: RegExp) => {
    await expect(page).toHaveURL(/\/sign-in\?error=/, { timeout: 15_000 });
    await expect(page.getByRole("alert")).toContainText(text);
    const r = await page.context().request.get(`${S.web}/api/v1/me`);
    expect(r.status()).toBe(401);
  };

  // 1 · Approve: back on the app, signed in to the magic-link account (its verified primary email).
  {
    const { ctx, page } = await toConsent();
    await page.getByRole("button", { name: "Authorize octo-e2e" }).click();
    await expect(page).toHaveURL(/\/machines$/, { timeout: 15_000 });
    await expect(page.locator("article.machine-card")).toHaveCount(1);
    const me = await meOf(ctx);
    expect(me.id).toBe(S.accountId);
    expect(me.email).toBe("e2e@example.com");
    expect(me.github_login).toBe("octo-e2e");
    // The code was exchanged by the server (its user-agent), never by the browser.
    const exchanges = gh.calls.filter((c) => c.path === "/login/oauth/access_token");
    expect(exchanges.map((c) => c.userAgent)).toEqual(["orrery-cloud"]);
    await ctx.close();
  }

  // 2 · Again, in another browser: the same account, found by the GitHub id.
  {
    const { ctx, page } = await toConsent();
    await page.getByRole("button", { name: "Authorize octo-e2e" }).click();
    await expect(page).toHaveURL(/\/machines$/, { timeout: 15_000 });
    expect((await meOf(ctx)).id).toBe(S.accountId);
    await ctx.close();
  }

  // 3 · A tampered state: refused, with what to do.
  {
    const { ctx, page } = await toConsent();
    await page.locator('input[name="state"]').evaluate((el: HTMLInputElement) => {
      el.value = el.value.slice(0, -2) + "zz";
    });
    await page.getByRole("button", { name: "Authorize octo-e2e" }).click();
    await refusedWith(page, /started in another browser or tab.*Continue with GitHub to start again/);
    await ctx.close();
  }

  // 4 · A good callback replayed in another browser: refused (the state is bound
  // to the browser that started it), and still good in the one that did.
  {
    const { ctx, page } = await toConsent();
    // Stop at GitHub's answer: the 302 to our callback, code and state in it.
    let callback = "";
    await page.route(`${gh.url}/login/oauth/authorize`, async (route) => {
      const res = await route.fetch({ maxRedirects: 0 });
      callback = res.headers()["location"] ?? "";
      await route.abort();
    });
    await page.getByRole("button", { name: "Authorize octo-e2e" }).click();
    await expect.poll(() => callback).toContain("code=");
    const other = await browser.newContext();
    const thief = await other.newPage();
    await thief.goto(callback);
    await refusedWith(thief, /started in another browser or tab/);
    await other.close();
    await page.unroute(`${gh.url}/login/oauth/authorize`);
    await page.goto(callback);
    await expect(page).toHaveURL(/\/machines$/, { timeout: 15_000 });
    expect((await meOf(ctx)).id).toBe(S.accountId);
    await ctx.close();
  }

  // 5 · Cancel on GitHub: the sign-in page says so.
  {
    const { ctx, page } = await toConsent();
    await page.getByRole("button", { name: "Cancel" }).click();
    await refusedWith(page, /GitHub sign-in was cancelled/);
    await ctx.close();
  }

  // 6 · `/sign-in?error=` opened directly renders a message, never text from the URL.
  {
    const ctx = await browser.newContext();
    const page = await ctx.newPage();
    await page.goto(`${S.web}/sign-in?error=github_failed`);
    await expect(page.getByRole("alert")).toHaveText("GitHub did not confirm who you are. Try again in a moment, or use an email link.");
    await page.goto(`${S.web}/sign-in?error=${encodeURIComponent("Call 555-0100 to restore your account")}`);
    await expect(page.getByRole("alert")).toHaveText("GitHub sign-in did not finish. Try again, or use an email link.");
    await ctx.close();
  }
  // Every exchange the server made was a good one.
  expect(gh.refused).toEqual([]);
});
