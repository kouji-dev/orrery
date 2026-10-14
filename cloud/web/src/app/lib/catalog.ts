/**
 * What the web app knows without asking a machine: one line about each
 * first-party extension, the provider catalogue, the permission keys and the
 * notification keys — the rows of design/CloudApp-00 (`provDefs`, `permDefs`,
 * `notif`).
 *
 * Which extensions a machine has, at which version and whether they are on,
 * comes from the node (`extensions` on `/machines`); this file only names
 * what a known one does.
 */

/** A sentence for an extension the node reported, by id. Unknown ids say "Installed on this machine." */
export const EXTENSION_NOTES: Readonly<Record<string, string>> = {
  git: "Status, diff and commit tools for the agent.",
  "web-search": "Lets agents search the web. Needs network.",
  agents: "Sub-agents, briefs and the agent tree.",
  "client-ink": "Ink terminal client. Only used when this machine runs a TUI.",
  "client-ratatui": "The terminal client bare `orrery` draws.",
};

export type ProviderAuth = "API key" | "OAuth" | "URL";

export interface ProviderDef {
  id: string;
  name: string;
  models: string;
  auth: ProviderAuth;
  /** The key under `providers.<id>` the credential is written to. */
  field: "apiKey" | "auth" | "baseUrl";
  placeholder: string;
  /** Whether the kind maps `providers.<id>.reasoning` to a parameter (harness decision 0049). */
  reasoning: boolean;
}

/** The levels `providers.<id>.reasoning` takes (harness decision 0049). */
export const REASONING_LEVELS = ["off", "low", "medium", "high"] as const;

export const PROVIDERS: readonly ProviderDef[] = [
  { id: "anthropic", name: "Anthropic", models: "claude-sonnet-4.6 · claude-opus-4.6", auth: "API key", field: "apiKey", placeholder: "sk-…", reasoning: true },
  { id: "gemini", name: "Gemini", models: "gemini-2.5-pro · 2.5-flash", auth: "OAuth", field: "auth", placeholder: "oauth", reasoning: true },
  { id: "openai", name: "OpenAI", models: "gpt-5.1 · gpt-5.1-codex", auth: "API key", field: "apiKey", placeholder: "sk-…", reasoning: true },
  { id: "ollama", name: "Ollama", models: "qwen3 · local", auth: "URL", field: "baseUrl", placeholder: "http://127.0.0.1:11434", reasoning: true },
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

/** `notify.quiet`, and the window it covers (`"HH:MM"`, the person's local time via `notify.utcOffset`). */
export const QUIET = { key: "notify.quiet", start: "notify.quietStart", end: "notify.quietEnd", offset: "notify.utcOffset", defaultStart: "22:00", defaultEnd: "08:00" } as const;

export const NOTIFY: readonly NotifyDef[] = [
  { id: "needs", label: "A session needs you", key: "notify.needs", fallback: true },
  { id: "done", label: "A session finished", key: "notify.done", fallback: true },
  { id: "failed", label: "A session failed", key: "notify.failed", fallback: true },
  { id: "digest", label: "Daily digest", key: "notify.digest", fallback: false },
];

/** The agent (harness profile) every machine has when its config declares none: the harness calls it `default`. */
export const DEFAULT_AGENT = "default";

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
