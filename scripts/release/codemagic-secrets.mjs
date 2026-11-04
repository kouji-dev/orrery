import { existsSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { parseEnvFile } from './local-harness.mjs';

// `pnpm release:mac:secrets`: writes the group codemagic.yaml reads, from ~/.tauri/release.env. It
// prints names, never values. Run it again to rotate: the group is replaced whole.
//
// release.env needs CODEMAGIC_API_TOKEN (Codemagic: Account settings), CODEMAGIC_HARNESS_APP_ID (in
// the app's URL) and ORRERY_RELEASES_TOKEN (a GitHub fine-grained token for orrery-releases alone,
// with Contents: read and write).

const API = 'https://codemagic.io/api/v3';
const GROUP = 'harness_release';
const FILE = join(homedir(), '.tauri', 'release.env');
const env = existsSync(FILE) ? parseEnvFile(readFileSync(FILE, 'utf8')) : {};

const missing = ['CODEMAGIC_API_TOKEN', 'CODEMAGIC_HARNESS_APP_ID', 'ORRERY_RELEASES_TOKEN'].filter((k) => !env[k]);
if (missing.length) {
  console.error(`missing from ${FILE}: ${missing.join(', ')}. The top of this script says where each comes from.`);
  process.exit(1);
}

async function call(method, path, body) {
  const r = await fetch(`${API}${path}`, {
    method,
    headers: { 'x-auth-token': env.CODEMAGIC_API_TOKEN, 'Content-Type': 'application/json', Accept: 'application/json' },
    body: body ? JSON.stringify(body) : undefined,
  });
  // The status and the path only: an error body could echo what was sent.
  if (!r.ok) throw new Error(`${method} ${path} answered ${r.status}: check CODEMAGIC_API_TOKEN and CODEMAGIC_HARNESS_APP_ID`);
  return r.status === 204 ? null : r.json();
}

const groups = `/apps/${env.CODEMAGIC_HARNESS_APP_ID}/variable-groups`;
const list = await call('GET', `${groups}?page_size=100`);
const old = list.data.find((g) => g.name === GROUP);
if (old) await call('DELETE', `/variable-groups/${old.id}`);
const group = await call('POST', groups, { name: GROUP });
await call('POST', `/variable-groups/${group.id}/variables`, {
  secure: true,
  variables: [{ name: 'GH_TOKEN', value: env.ORRERY_RELEASES_TOKEN }],
});
console.log(`${GROUP} written as secrets: GH_TOKEN`);
