// Reads KEY=VALUE lines (dotenv subset) and returns only the wanted keys.
export const GITHUB_KEYS = ["GITHUB_CLIENT_ID", "GITHUB_CLIENT_SECRET", "GITHUB_OAUTH_BASE", "GITHUB_API_BASE"];

export function parseEnv(text, keys = GITHUB_KEYS) {
  const out = {};
  for (const raw of text.split(/\r?\n/)) {
    const m = /^\s*(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*?)\s*$/.exec(raw);
    if (!m || !keys.includes(m[1])) continue;
    let v = m[2];
    if (/^(["']).*\1$/.test(v)) v = v.slice(1, -1);
    else v = v.replace(/\s+#.*$/, "");
    if (v) out[m[1]] = v;
  }
  return out;
}

/** File values for `keys`, minus any already set in `env` (process env wins). */
export function fromEnvFile(text, env = process.env, keys = GITHUB_KEYS) {
  const out = {};
  for (const [k, v] of Object.entries(parseEnv(text, keys))) if (!env[k]) out[k] = v;
  return out;
}
