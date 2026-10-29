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
  { id: "gemini", name: "Gemini", models: "gemini-2.5-pro · 2.5-flash · 2.5-flash-lite", auth: "API key", field: "apiKey", placeholder: "AIza…", reasoning: true },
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

/** The operating systems "Connect a computer" has an install command for. */
export type JoinOs = "windows" | "macos" | "linux";

/** Where the harness installers live (the landing site; `landing/install.ps1`, `landing/install.sh`). */
export const INSTALL_BASE = "https://orrery.kouji.dev";

export const JOIN_OS: readonly { id: JoinOs; label: string; hint: string }[] = [
  { id: "windows", label: "Windows", hint: "In PowerShell; puts orrery.exe in ~\\.orrery\\bin and on your PATH." },
  { id: "macos", label: "macOS", hint: "In Terminal; Apple silicon." },
  { id: "linux", label: "Linux", hint: "Any shell; /usr/local/bin when writable, else ~/.local/bin." },
];

/** The browser's OS, for the tab "Connect a computer" opens on. */
export function detectJoinOs(userAgent: string): JoinOs {
  if (/Windows/i.test(userAgent)) return "windows";
  if (/Mac OS X|Macintosh/i.test(userAgent) && !/iPhone|iPad/i.test(userAgent)) return "macos";
  return "linux";
}

/**
 * Where `orrery` comes from: the published release, or a build of the Orrery
 * checkout. A Cloud on this computer (`localhost`, a dev stack) has no release of
 * its own, so it offers the build too, and opens on it.
 */
export type InstallFrom = "release" | "source";

/** A Cloud served from this computer: `localhost`, `127.0.0.1`, `::1`. */
export function isLocalCloud(hostname: string): boolean {
  return hostname === "localhost" || hostname === "127.0.0.1" || hostname === "[::1]" || hostname === "::1" || hostname.endsWith(".localhost");
}

/** The build of the checkout, with its providers in `extensions/` beside it; its path is kept in `$o` for the next steps. */
const SOURCE_BUILD = "cargo xtask dev-extensions --shipped";

/** Installs `orrery` on that machine (the landing site's script; checksums verified), or builds it from the checkout. */
export function installCommand(os: JoinOs, from: InstallFrom = "release"): string {
  if (from === "source") {
    return os === "windows"
      ? `${SOURCE_BUILD}; $o = (Resolve-Path "$(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' })/debug/orrery.exe").Path`
      : `${SOURCE_BUILD} && o="$(cd "\${CARGO_TARGET_DIR:-target}/debug" && pwd)/orrery"`;
  }
  return os === "windows" ? `irm ${INSTALL_BASE}/install.ps1 | iex` : `curl -fsSL ${INSTALL_BASE}/install.sh | sh`;
}

/** How the next steps name `orrery`: on the PATH, or the build kept in `$o`. */
function orrery(os: JoinOs, from: InstallFrom): string {
  if (from === "release") return "orrery";
  return os === "windows" ? "& $o" : '"$o"';
}

/** Enrols it: a device code to approve here. `cloud` is this app's origin (it serves the API). */
export function joinCommand(relay: string, cloud: string | null, os: JoinOs = "linux", from: InstallFrom = "release"): string {
  const bin = orrery(os, from);
  return cloud ? `${bin} node join ${relay} --cloud ${cloud}` : `${bin} node join ${relay}`;
}

/** Starts its node now and at every login. */
export const NODE_UP_COMMAND = "orrery node up --install";

/** Starts its node: a release also at every login; a build of the checkout only now (it moves with every rebuild). */
export function upCommand(os: JoinOs, from: InstallFrom = "release"): string {
  return from === "release" ? NODE_UP_COMMAND : `${orrery(os, from)} node up`;
}
