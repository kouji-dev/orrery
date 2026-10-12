/**
 * What the web app knows without asking a machine: the first-party
 * extensions, the provider catalogue, the permission keys and the
 * notification keys — the rows of design/CloudApp-00 (`extDefs`, `provDefs`,
 * `permDefs`, `notif`).
 *
 * The server has no inventory of what a node has installed yet (API gap: the
 * node should report it in `/node/register`); until it does, an extension's
 * row comes from this catalogue plus any `extensions.<id>.*` key a layer has.
 */

export interface ExtensionDef {
  id: string;
  ver: string;
  desc: string;
  /** Enabled when no layer says otherwise. */
  enabledByDefault: boolean;
}

export const EXTENSIONS: readonly ExtensionDef[] = [
  { id: "git", ver: "1.4.0", desc: "Status, diff and commit tools for the agent.", enabledByDefault: true },
  { id: "web-search", ver: "0.3.1", desc: "Lets agents search the web. Needs network.", enabledByDefault: false },
  { id: "agents", ver: "built in", desc: "Sub-agents, briefs and the agent tree.", enabledByDefault: true },
  { id: "client-ink", ver: "0.9.0", desc: "Ink terminal client. Only used when this machine runs a TUI.", enabledByDefault: false },
];

export type ProviderAuth = "API key" | "OAuth" | "URL";

export interface ProviderDef {
  id: string;
  name: string;
  models: string;
  auth: ProviderAuth;
  /** The key under `providers.<id>` the credential is written to. */
  field: "apiKey" | "auth" | "baseUrl";
  placeholder: string;
}

export const PROVIDERS: readonly ProviderDef[] = [
  { id: "anthropic", name: "Anthropic", models: "claude-sonnet-4.6 · claude-opus-4.6", auth: "API key", field: "apiKey", placeholder: "sk-…" },
  { id: "gemini", name: "Gemini", models: "gemini-2.5-pro · 2.5-flash", auth: "OAuth", field: "auth", placeholder: "oauth" },
  { id: "openai", name: "OpenAI", models: "gpt-5.1 · gpt-5.1-codex", auth: "API key", field: "apiKey", placeholder: "sk-…" },
  { id: "ollama", name: "Ollama", models: "qwen3 · local", auth: "URL", field: "baseUrl", placeholder: "http://127.0.0.1:11434" },
];

export type PermissionValue = "ask" | "allow" | "deny";

export interface PermissionDef {
  id: string;
  label: string;
  key: string;
  /** What the harness does when no layer sets it. */
  fallback: PermissionValue;
}

export const PERMISSIONS: readonly PermissionDef[] = [
  { id: "shell", label: "Run shell commands", key: "permissions.shell", fallback: "ask" },
  { id: "network", label: "Network access from a session", key: "permissions.network", fallback: "ask" },
  { id: "commit", label: "Commit on the agent’s branch", key: "permissions.commit", fallback: "ask" },
  { id: "push", label: "Push and open pull requests", key: "permissions.push", fallback: "ask" },
];

export interface NotifyDef {
  id: string;
  label: string;
  key: string;
  fallback: boolean;
}

export const NOTIFY: readonly NotifyDef[] = [
  { id: "needs", label: "A session needs you", key: "notify.needs", fallback: true },
  { id: "done", label: "A session finished", key: "notify.done", fallback: true },
  { id: "failed", label: "A session failed", key: "notify.failed", fallback: true },
  { id: "digest", label: "Daily digest", key: "notify.digest", fallback: false },
];

/** The agent every machine has when its config declares none. */
export const DEFAULT_AGENT = "main";

/** The five provisioning steps of the Add a machine screen. */
export function provisioningSteps(region: string): string[] {
  return [
    `Create the VPS at Hetzner ${region}`,
    "Install orrery and Docker",
    "Pull orrery-universal",
    "Join the relay and sync your providers",
    "Ready",
  ];
}
