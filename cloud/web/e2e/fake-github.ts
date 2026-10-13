/**
 * A stand-in GitHub for the real-stack e2e: one small HTTP server speaking
 * the OAuth web flow and the two REST calls `orrery-cloud` makes, the way
 * GitHub does (https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps):
 *
 * - `GET /login/oauth/authorize?client_id&redirect_uri&scope&state` — a
 *   consent page; Authorize sends the browser to `redirect_uri?code&state`,
 *   Cancel to `redirect_uri?error=access_denied&state`;
 * - `POST /login/oauth/access_token` (form) — checks the client id, the
 *   secret, the code (single use, issued to this client) and the
 *   redirect_uri; answers GitHub's JSON, errors with a 200 as GitHub does;
 * - `GET /user`, `GET /user/emails` — need the issued token as a bearer.
 *
 * Point the server at it with `GITHUB_OAUTH_BASE` and `GITHUB_API_BASE`.
 */
import { randomBytes } from "node:crypto";
import { type IncomingMessage, type ServerResponse, createServer } from "node:http";
import type { AddressInfo } from "node:net";

export interface FakeEmail {
  email: string;
  primary: boolean;
  verified: boolean;
}

export interface FakeGitHubOptions {
  clientId: string;
  clientSecret: string;
  user: { id: number; login: string; name: string | null };
  emails: FakeEmail[];
}

export interface FakeGitHub {
  url: string;
  /** Every request, in order: `METHOD path` plus who asked (user-agent). */
  calls: { method: string; path: string; userAgent: string }[];
  /** Token exchanges refused, with GitHub's error code. */
  refused: string[];
  close(): Promise<void>;
}

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

function readBody(req: IncomingMessage): Promise<string> {
  return new Promise((resolve, reject) => {
    let b = "";
    req.setEncoding("utf8");
    req.on("data", (c: string) => (b += c));
    req.on("end", () => resolve(b));
    req.on("error", reject);
  });
}

function json(res: ServerResponse, status: number, body: unknown): void {
  res.writeHead(status, { "content-type": "application/json; charset=utf-8" });
  res.end(JSON.stringify(body));
}

function page(res: ServerResponse, status: number, title: string, body: string): void {
  res.writeHead(status, { "content-type": "text/html; charset=utf-8" });
  res.end(`<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${esc(title)}</title></head><body><main>${body}</main></body></html>`);
}

function back(redirectUri: string, params: Record<string, string>): string {
  const u = new URL(redirectUri);
  for (const [k, v] of Object.entries(params)) u.searchParams.set(k, v);
  return u.toString();
}

export async function startFakeGitHub(opts: FakeGitHubOptions): Promise<FakeGitHub> {
  const codes = new Map<string, { clientId: string; redirectUri: string; used: boolean }>();
  const tokens = new Set<string>();
  const calls: FakeGitHub["calls"] = [];
  const refused: string[] = [];

  const bearer = (req: IncomingMessage): string | null => {
    const m = /^(?:Bearer|token) (.+)$/i.exec(req.headers.authorization ?? "");
    return m && tokens.has(m[1]!) ? m[1]! : null;
  };

  const server = createServer(async (req, res) => {
    const url = new URL(req.url ?? "/", "http://fake-github");
    calls.push({ method: req.method ?? "GET", path: url.pathname, userAgent: req.headers["user-agent"] ?? "" });
    try {
      if (req.method === "GET" && url.pathname === "/login/oauth/authorize") {
        const q = url.searchParams;
        const clientId = q.get("client_id") ?? "";
        const redirectUri = q.get("redirect_uri") ?? "";
        const state = q.get("state") ?? "";
        if (clientId !== opts.clientId) return page(res, 404, "Not found", "<h1>Application not found</h1><p>No OAuth app has this client id.</p>");
        if (!/^https?:\/\//.test(redirectUri)) return page(res, 400, "Bad redirect", "<h1>The redirect_uri is not valid</h1>");
        if (!state) return page(res, 400, "No state", "<h1>The state parameter is missing</h1>");
        const hidden = (n: string, v: string) => `<input type="hidden" name="${n}" value="${esc(v)}">`;
        return page(
          res,
          200,
          "Authorize application",
          `<h1>Authorize Orrery Cloud</h1>
<p>Signed in to GitHub as <b data-testid="gh-login">${esc(opts.user.login)}</b>.</p>
<p>Orrery Cloud wants: <code data-testid="gh-scope">${esc(q.get("scope") ?? "")}</code></p>
<p>Redirects to <code>${esc(redirectUri)}</code></p>
<form method="post" action="/login/oauth/authorize">
${hidden("client_id", clientId)}${hidden("redirect_uri", redirectUri)}${hidden("state", state)}
<button type="submit" name="decision" value="approve">Authorize ${esc(opts.user.login)}</button>
<button type="submit" name="decision" value="deny">Cancel</button>
</form>`,
        );
      }
      if (req.method === "POST" && url.pathname === "/login/oauth/authorize") {
        const f = new URLSearchParams(await readBody(req));
        const redirectUri = f.get("redirect_uri") ?? "";
        const state = f.get("state") ?? "";
        if (f.get("client_id") !== opts.clientId || !redirectUri) return page(res, 400, "Bad request", "<h1>Bad request</h1>");
        if (f.get("decision") !== "approve") {
          res.writeHead(302, { location: back(redirectUri, { error: "access_denied", error_description: "The user has denied your application access.", state }) });
          return res.end();
        }
        const code = randomBytes(10).toString("hex");
        codes.set(code, { clientId: opts.clientId, redirectUri, used: false });
        res.writeHead(302, { location: back(redirectUri, { code, state }) });
        return res.end();
      }
      if (req.method === "POST" && url.pathname === "/login/oauth/access_token") {
        const raw = await readBody(req);
        const f = (req.headers["content-type"] ?? "").includes("json") ? new URLSearchParams(JSON.parse(raw) as Record<string, string>) : new URLSearchParams(raw);
        const refuse = (error: string, description: string) => {
          refused.push(error);
          return json(res, 200, { error, error_description: description, error_uri: "https://docs.github.com/apps/managing-oauth-apps/troubleshooting-oauth-app-access-token-request-errors" });
        };
        if (f.get("client_id") !== opts.clientId || f.get("client_secret") !== opts.clientSecret) {
          return refuse("incorrect_client_credentials", "The client_id and/or client_secret passed are incorrect.");
        }
        const code = codes.get(f.get("code") ?? "");
        if (!code || code.used || code.clientId !== opts.clientId) return refuse("bad_verification_code", "The code passed is incorrect or expired.");
        const redirectUri = f.get("redirect_uri");
        if (redirectUri && redirectUri !== code.redirectUri) return refuse("redirect_uri_mismatch", "The redirect_uri MUST match the registered callback URL for this application.");
        code.used = true;
        const token = `gho_${randomBytes(16).toString("hex")}`;
        tokens.add(token);
        return json(res, 200, { access_token: token, token_type: "bearer", scope: "read:user,user:email" });
      }
      if (req.method === "GET" && (url.pathname === "/user" || url.pathname === "/user/emails")) {
        if (!bearer(req)) return json(res, 401, { message: "Requires authentication", documentation_url: "https://docs.github.com/rest" });
        if (url.pathname === "/user") return json(res, 200, { ...opts.user, type: "User" });
        return json(res, 200, opts.emails.map((e) => ({ ...e, visibility: e.primary ? "private" : null })));
      }
      json(res, 404, { message: "Not Found" });
    } catch (e) {
      json(res, 500, { message: String(e) });
    }
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as AddressInfo;
  return {
    url: `http://127.0.0.1:${port}`,
    calls,
    refused,
    close: () => new Promise<void>((resolve) => server.close(() => resolve())),
  };
}
