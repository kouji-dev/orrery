#!/usr/bin/env node
// Orrery Cloud on one server, behind Cloudflare (platform decision 0041).
//
//   pnpm deploy:cloud check              every setting, the server, the image; changes nothing
//   pnpm deploy:cloud server             make the server on Hetzner (once); prints its address
//   pnpm deploy:cloud tunnel             the Cloudflare tunnel, its route and the DNS record (safe to repeat)
//   pnpm deploy:cloud deploy <tag>       back up, pull, start, smoke test; goes back by itself when it fails
//   pnpm deploy:cloud rollback <tag>     an earlier image
//   pnpm deploy:cloud status             what runs, and the public smoke test
//   --dry-run                            print what would run, change nothing
//
// Settings: one file, cloud/.env.example filled in with its "deploy" part, at ~/.orrery/deploy/cloud.env or
// ORRERY_CLOUD_ENV. It is copied to the server as cloud/.env, without the keys only this script needs.
//
// Limits: one server, so a deploy stops the service for the seconds a container restarts; nodes and phones
// reconnect. A migration is not undone by going back to an older image: the backup made before the deploy is the
// way back, by hand (docs/operations.md §6). The settings file holds every secret: keep a copy of it offline.
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const DIR = '/srv/orrery-cloud';
const FILES = ['docker-compose.yml', 'docker-compose.cloudflare.yml', 'Caddyfile.cloudflare', 'Caddyfile.routes', 'sizes.toml'];
const COMPOSE = 'docker compose -f docker-compose.yml -f docker-compose.cloudflare.yml';
const IMAGE = 'ghcr.io/kouji-dev/orrery-cloud';

/** Needed to serve people at all. */
export const REQUIRED = ['CLOUD_DOMAIN', 'CLOUD_MASTER_KEY', 'RELAY_TOKEN', 'CLOUD_SSH', 'CLOUDFLARE_ACCOUNT_ID', 'CLOUDFLARE_ZONE_ID', 'CLOUDFLARE_API_TOKEN', 'R2_BUCKET', 'R2_ACCESS_KEY_ID', 'R2_SECRET_ACCESS_KEY'];
/** Stay on this computer: the server never needs them. */
export const LOCAL_ONLY = ['CLOUD_SSH', 'CLOUDFLARE_API_TOKEN', 'CLOUDFLARE_ZONE_ID', 'HETZNER_DEPLOY_TOKEN', 'GHCR_USER', 'GHCR_TOKEN'];

/** `KEY=value` lines; a value keeps everything after the first `=`, an unquoted ` #` comment aside. */
export function parseEnv(text) {
  const out = {};
  for (const line of text.split(/\r?\n/)) {
    const m = /^([A-Z][A-Z0-9_]*)=(.*)$/.exec(line.trim());
    if (m) out[m[1]] = m[2].replace(/\s+#.*$/, '').trim();
  }
  return out;
}

/** What is wrong with the settings, each with its fix; empty: ready. Never quotes a secret. */
export function problems(env) {
  const bad = REQUIRED.filter((k) => !env[k]).map((k) => `${k} is not set`);
  if (/example\.com$/.test(env.CLOUD_DOMAIN ?? '')) bad.push('CLOUD_DOMAIN is still the example');
  if (env.CLOUD_MASTER_KEY && Buffer.from(env.CLOUD_MASTER_KEY, 'base64').length !== 32) bad.push('CLOUD_MASTER_KEY is not 32 bytes: openssl rand -base64 32');
  if (env.CLOUD_DEV) bad.push('CLOUD_DEV is set: it turns on a fixed key and mock billing; remove it');
  if (!env.SMTP_URL && !(env.GITHUB_CLIENT_ID && env.GITHUB_CLIENT_SECRET)) bad.push('no way to sign in: set SMTP_URL, or GITHUB_CLIENT_ID and GITHUB_CLIENT_SECRET');
  if (env.SMTP_URL && /example\.com/.test(env.SMTP_URL + env.SMTP_FROM)) bad.push('SMTP_URL or SMTP_FROM is still the example');
  if (env.HETZNER_TOKEN && !(env.STRIPE_SECRET_KEY && env.STRIPE_WEBHOOK_SECRET)) bad.push('HETZNER_TOKEN without STRIPE_SECRET_KEY and STRIPE_WEBHOOK_SECRET: machines would run unbilled, and the server refuses to start');
  if (env.HETZNER_TOKEN && /price_(xxx|yyy|zzz)/.test(env.STRIPE_PRICES ?? '')) bad.push('STRIPE_PRICES is still the example');
  if (env.HETZNER_TOKEN && env.HETZNER_TOKEN === env.HETZNER_DEPLOY_TOKEN) bad.push("HETZNER_DEPLOY_TOKEN is the customers' project token: use a second Hetzner project, so nothing Cloud does can delete its own server");
  if (env.CLOUD_SSH && !/^[\w.-]+@[\w.:-]+$/.test(env.CLOUD_SSH)) bad.push('CLOUD_SSH is not user@host');
  return bad;
}

/** What is off without stopping a deploy. */
export function warnings(env) {
  const w = [];
  if (!env.HETZNER_TOKEN) w.push('no HETZNER_TOKEN: people cannot buy a machine; their own computers work');
  if (!env.VAPID_PRIVATE_KEY) w.push('no VAPID_PRIVATE_KEY: phones get no notification');
  if (env.STRIPE_SECRET_KEY?.startsWith('sk_test_')) w.push('Stripe is in test mode: no card is charged');
  return w;
}

// Compose expands `$` and cuts at ` #` in a bare value; in single quotes it takes it as it is.
const literal = (v) => (/^['"]/.test(v) || !/[$#\s]/.test(v) ? v : `'${v}'`);

/** The server's `.env`: the settings without the local ones, every value on one line. */
export function serverEnv(env, tag) {
  return Object.entries({ ...env, ORRERY_CLOUD_TAG: tag }).filter(([k, v]) => v !== '' && !LOCAL_ONLY.includes(k)).map(([k, v]) => `${k}=${literal(v)}`).join('\n') + '\n';
}

export const validTag = (t) => /^[A-Za-z0-9_][\w.-]{0,127}$/.test(t ?? '') && t !== 'latest';

/** A Cloudflare call; throws their message, never the token. */
async function cf(env, method, path, body) {
  const r = await fetch(`https://api.cloudflare.com/client/v4${path}`, { method, headers: { Authorization: `Bearer ${env.CLOUDFLARE_API_TOKEN}`, 'Content-Type': 'application/json' }, body: body && JSON.stringify(body), signal: AbortSignal.timeout(20_000) });
  const j = await r.json().catch(() => ({}));
  if (!r.ok || j.success === false) throw new Error(`Cloudflare refused ${method} ${path.replace(/[0-9a-f]{32}/g, '…')}: ${j.errors?.map((e) => e.message).join('; ') || r.status}`);
  return j.result;
}

/** The tunnel, its one route and its DNS record, made or brought up to date. Answers with the tunnel's token. */
export async function tunnel(env, call = cf, name = 'orrery-cloud') {
  const acct = `/accounts/${env.CLOUDFLARE_ACCOUNT_ID}/cfd_tunnel`;
  const [had] = await call(env, 'GET', `${acct}?name=${name}&is_deleted=false`);
  const t = had ?? (await call(env, 'POST', acct, { name, config_src: 'cloudflare' }));
  await call(env, 'PUT', `${acct}/${t.id}/configurations`, { config: { ingress: [{ hostname: env.CLOUD_DOMAIN, service: 'http://caddy:80' }, { service: 'http_status:404' }] } });
  const zone = `/zones/${env.CLOUDFLARE_ZONE_ID}/dns_records`;
  const record = { type: 'CNAME', name: env.CLOUD_DOMAIN, content: `${t.id}.cfargotunnel.com`, proxied: true };
  const found = await call(env, 'GET', `${zone}?name=${env.CLOUD_DOMAIN}`);
  const other = found.find((r) => ['A', 'AAAA', 'CNAME'].includes(r.type) && r.content !== record.content);
  if (other) throw new Error(`${env.CLOUD_DOMAIN} already has a ${other.type} record to ${other.content}: delete it in Cloudflare if it is not in use, then run this again`);
  if (!found.some((r) => r.content === record.content)) await call(env, 'POST', zone, record);
  return call(env, 'GET', `${acct}/${t.id}/token`);
}

/** What a person's browser, phone and node reach. Answers with what failed. */
export async function smoke(domain, get = fetch) {
  const bad = [];
  const at = async (path, ok) => {
    try {
      const r = await get(`https://${domain}${path}`, { signal: AbortSignal.timeout(10_000), redirect: 'manual' });
      const why = ok(r, await r.text());
      if (why) bad.push(`${path}: ${why}`);
    } catch (e) {
      bad.push(`${path}: ${e.cause?.code ?? e.message}`);
    }
  };
  const want = (status, re) => (r, t) => (r.status !== status ? `answered ${r.status}, not ${status}` : re && !re.test(t) ? 'answered something else' : null);
  await Promise.all([
    at('/readyz', want(200, /"ok":\s*true/)),
    at('/', want(200, /<html/i)),
    at('/manifest.webmanifest', want(200, /"icons"/)),
    at('/relay/info', want(200, new RegExp(`"cloud_url":\\s*"https://${domain.replaceAll('.', '\\.')}`))),
    at('/relay/hint', want(404)),
    at('/api/v1/me', want(401)),
  ]);
  return bad;
}

/** Hetzner's server for the control plane itself: Docker, security updates, and SSH as its only open port. */
export const cloudInit = `#cloud-config
package_update: true
packages: [docker.io, docker-compose-v2, unattended-upgrades]
write_files:
  - path: /etc/ssh/sshd_config.d/10-orrery.conf
    content: "PasswordAuthentication no\\n"
runcmd:
  - systemctl enable --now docker
  - systemctl restart ssh
  - mkdir -p ${DIR}
`;

async function makeServer(env, dry) {
  const key = env.CLOUD_SSH_PUBLIC_KEY || join(homedir(), '.ssh', 'id_ed25519.pub');
  if (!env.HETZNER_DEPLOY_TOKEN) throw new Error("HETZNER_DEPLOY_TOKEN is not set: a read/write token of a Hetzner project of its own, not the customers' one");
  if (!existsSync(key)) throw new Error(`no public key at ${key}: ssh-keygen -t ed25519, or set CLOUD_SSH_PUBLIC_KEY to its path`);
  const h = async (method, path, body) => {
    const r = await fetch(`https://api.hetzner.cloud/v1${path}`, { method, headers: { Authorization: `Bearer ${env.HETZNER_DEPLOY_TOKEN}`, 'Content-Type': 'application/json' }, body: body && JSON.stringify(body), signal: AbortSignal.timeout(30_000) });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(`Hetzner refused ${method} ${path}: ${j.error?.message ?? r.status}`);
    return j;
  };
  const type = env.CLOUD_SERVER_TYPE || 'cx23';
  if (dry) return console.log(`would create orrery-cloud (${type}, ${env.CLOUD_SERVER_REGION || 'fsn1'}), port 22 open and no other`);
  const { servers } = await h('GET', '/servers?name=orrery-cloud');
  if (servers[0]) return console.log(`orrery-cloud exists: CLOUD_SSH=root@${servers[0].public_net.ipv4.ip}`);
  const name = 'orrery-cloud';
  const pub = readFileSync(key, 'utf8').trim();
  const { ssh_keys: keys } = await h('GET', '/ssh_keys');
  const same = keys.find((k) => k.public_key.split(' ')[1] === pub.split(' ')[1]) ?? (await h('POST', '/ssh_keys', { name, public_key: pub })).ssh_key;
  const { firewalls } = await h('GET', `/firewalls?name=${name}`);
  const wall = firewalls[0] ?? (await h('POST', '/firewalls', { name, rules: [{ direction: 'in', protocol: 'tcp', port: '22', source_ips: ['0.0.0.0/0', '::/0'] }] })).firewall;
  const { server } = await h('POST', '/servers', { name, server_type: type, location: env.CLOUD_SERVER_REGION || 'fsn1', image: 'ubuntu-24.04', ssh_keys: [same.id], firewalls: [{ firewall: wall.id }], user_data: cloudInit });
  console.log(`created. In about two minutes it is ready: CLOUD_SSH=root@${server.public_net.ipv4.ip}`);
}

const q = (s) => `'${String(s).replaceAll("'", `'\\''`)}'`;

/** Runs `script` on the server. `input`: its stdin, for what must not be in an argument. */
function remote(env, script, { input, quiet = false, dry = false } = {}) {
  if (dry) return void console.log(`  on ${env.CLOUD_SSH}: ${script}`), '';
  const r = spawnSync('ssh', ['-o', 'BatchMode=yes', '-o', 'ConnectTimeout=10', env.CLOUD_SSH, script], { input, encoding: 'utf8', stdio: [input === undefined ? 'ignore' : 'pipe', 'pipe', quiet ? 'pipe' : 'inherit'] });
  if (r.error || r.status !== 0) throw new Error(`the server refused (${r.error?.message ?? `exit ${r.status}`}): ${script.slice(0, 80)}`);
  return r.stdout.trim();
}

const settle = async (domain) => {
  // The tunnel reconnects after its container does: up to a minute before the first answer.
  let bad = [];
  for (let i = 0; i < 12; i++) {
    bad = await smoke(domain);
    if (!bad.length) return bad;
    await new Promise((ok) => setTimeout(ok, 5000));
  }
  return bad;
};

async function start(env, tag, dry) {
  if (env.GHCR_TOKEN) remote(env, `docker login ghcr.io -u ${q(env.GHCR_USER || 'kouji-dev')} --password-stdin >/dev/null`, { input: env.GHCR_TOKEN, dry });
  remote(env, `cd ${DIR} && umask 077 && cat > .env.next && mv .env.next .env`, { input: serverEnv(env, tag), dry });
  remote(env, `cd ${DIR} && ${COMPOSE} pull -q && ${COMPOSE} up -d --wait --wait-timeout 180 --remove-orphans`, { dry });
}

async function deploy(env, tag, { dry, rollback }) {
  if (!validTag(tag)) throw new Error('name the image to run: pnpm deploy:cloud deploy <tag> (a commit or a version, never `latest`: there would be nothing to go back to)');
  const previous = dry ? '' : remote(env, `sed -n 's/^ORRERY_CLOUD_TAG=//p' ${DIR}/.env 2>/dev/null || true`, { quiet: true });
  console.log(`${IMAGE}:${tag}${previous ? ` (runs now: ${previous})` : ''}`);
  if (dry) console.log(`  copy ${FILES.join(', ')} to ${env.CLOUD_SSH}:${DIR}`);
  else {
    remote(env, `mkdir -p ${DIR}/backups`);
    const r = spawnSync('scp', ['-q', '-o', 'BatchMode=yes', ...FILES.map((f) => join(root, 'cloud', f)), `${env.CLOUD_SSH}:${DIR}/`], { stdio: 'inherit' });
    if (r.status !== 0) throw new Error('the files did not reach the server');
  }
  // Online, so nothing stops for it. A failed backup stops the deploy: it is the only way back from a migration.
  if (previous || dry) remote(env, `cd ${DIR} && ${COMPOSE} exec -T backup sh -c 'f=/backups/orrery-cloud-$(date -u +%Y%m%d-%H%M%S).db; sqlite3 /data/orrery-cloud.db ".backup $f" && echo backup: $f'`, { dry });
  const withTunnel = { ...env, TUNNEL_TOKEN: dry ? '(from Cloudflare)' : await tunnel(env) };
  let failure = null;
  try {
    await start(withTunnel, tag, dry);
    if (dry) return console.log('  then the smoke test; on failure, the image that runs now is started again');
    const bad = await settle(env.CLOUD_DOMAIN);
    if (bad.length) failure = bad.join('\n  ');
  } catch (e) {
    failure = e.message;
  }
  if (!failure) return console.log(`https://${env.CLOUD_DOMAIN} runs ${tag}${rollback ? ' again' : ''}. ${previous && previous !== tag ? `To go back: pnpm deploy:cloud rollback ${previous}` : ''}`);
  console.error(`failed:\n  ${failure}`);
  if (!previous || previous === tag || rollback) throw new Error(`nothing to go back to. Look at it: ssh ${env.CLOUD_SSH} "cd ${DIR} && ${COMPOSE} logs --tail 50"`);
  await start(withTunnel, previous, false);
  const still = await settle(env.CLOUD_DOMAIN);
  throw new Error(still.length ? `went back to ${previous} and it fails too: ${still.join('; ')}. If ${tag} changed the database, restore the backup named above (docs/operations.md §6)` : `went back to ${previous}, which answers`);
}

async function check(env) {
  const bad = problems(env);
  for (const w of warnings(env)) console.log(`note: ${w}`);
  if (!bad.length) {
    try { await cf(env, 'GET', `/zones/${env.CLOUDFLARE_ZONE_ID}`); } catch (e) { bad.push(e.message); }
    try { remote(env, 'docker compose version >/dev/null', { quiet: true }); } catch { bad.push(`${env.CLOUD_SSH} does not answer with Docker Compose: pnpm deploy:cloud server, or install Docker there`); }
  }
  if (bad.length) throw new Error(`not ready:\n  ${bad.join('\n  ')}`);
  console.log('ready to deploy');
}

async function main(argv) {
  const dry = argv.includes('--dry-run');
  const [command, tag] = argv.filter((a) => a !== '--dry-run');
  if (!['check', 'server', 'tunnel', 'deploy', 'rollback', 'status'].includes(command)) throw new Error('usage: pnpm deploy:cloud check | server | tunnel | deploy <tag> | rollback <tag> | status  [--dry-run]');
  const file = process.env.ORRERY_CLOUD_ENV || join(homedir(), '.orrery', 'deploy', 'cloud.env');
  if (!existsSync(file)) throw new Error(`no settings at ${file}: copy cloud/.env.example there and fill it in, or set ORRERY_CLOUD_ENV`);
  const env = parseEnv(readFileSync(file, 'utf8'));
  if (command === 'check') return check(env);
  if (command === 'server') return makeServer(env, dry);
  const bad = problems(env);
  if (bad.length) throw new Error(`${file} is not ready:\n  ${bad.join('\n  ')}`);
  if (command === 'tunnel') return dry ? console.log(`would route ${env.CLOUD_DOMAIN} through a Cloudflare tunnel to http://caddy:80`) : (await tunnel(env), console.log(`${env.CLOUD_DOMAIN} goes to the tunnel`));
  if (command === 'status') {
    console.log(remote(env, `cd ${DIR} && ${COMPOSE} ps --format 'table {{.Service}}\t{{.Status}}\t{{.Image}}'`, { dry }));
    const failed = dry ? [] : await smoke(env.CLOUD_DOMAIN);
    if (failed.length) throw new Error(`https://${env.CLOUD_DOMAIN}:\n  ${failed.join('\n  ')}`);
    return console.log(`https://${env.CLOUD_DOMAIN} answers`);
  }
  return deploy(env, tag, { dry, rollback: command === 'rollback' });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((e) => { console.error(e.message); process.exit(1); });
}
