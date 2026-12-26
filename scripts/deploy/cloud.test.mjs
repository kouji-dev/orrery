import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { LOCAL_ONLY, parseEnv, problems, serverEnv, smoke, tunnel, validTag } from './cloud.mjs';

const key = Buffer.alloc(32, 7).toString('base64');
const good = { CLOUD_DOMAIN: 'app.test.dev', CLOUD_MASTER_KEY: key, RELAY_TOKEN: 'r', CLOUD_SSH: 'root@10.0.0.1', CLOUDFLARE_ACCOUNT_ID: 'a', CLOUDFLARE_ZONE_ID: 'z', CLOUDFLARE_API_TOKEN: 'secret-token', R2_BUCKET: 'b', R2_ACCESS_KEY_ID: 'k', R2_SECRET_ACCESS_KEY: 's', SMTP_URL: 'smtps://u:p@mail.test.dev', SMTP_FROM: 'O <l@test.dev>' };

test('the example file is refused, and a filled one passes', () => {
  assert.ok(problems(parseEnv(readFileSync(new URL('../../cloud/.env.example', import.meta.url), 'utf8'))).length > 5);
  assert.deepEqual(problems(good), []);
});

test('settings that would run unbilled, unsafe or with no sign-in are refused', () => {
  const says = (extra, re) => assert.match(problems({ ...good, ...extra }).join('\n'), re);
  says({ HETZNER_TOKEN: 'h' }, /unbilled/);
  says({ CLOUD_DEV: '1' }, /CLOUD_DEV/);
  says({ SMTP_URL: '' }, /no way to sign in/);
  says({ CLOUD_MASTER_KEY: 'c2hvcnQ=' }, /32 bytes/);
  says({ CLOUD_SSH: 'root@h -oProxyCommand=x' }, /user@host/);
});

test('a value keeps its `=`, and the server never gets the local keys', () => {
  assert.equal(parseEnv(`CLOUD_MASTER_KEY=${key}\r\n# X=1\nA=b # why\n`).CLOUD_MASTER_KEY, key);
  const sent = parseEnv(serverEnv({ ...good, HETZNER_DEPLOY_TOKEN: 'd', GHCR_TOKEN: 'g' }, 'abc'));
  for (const k of LOCAL_ONLY) assert.equal(sent[k], undefined, k);
  assert.equal(sent.ORRERY_CLOUD_TAG, 'abc');
  assert.match(serverEnv({ ...good, SMTP_URL: 'smtps://u:a$b@m' }, 'abc'), /^SMTP_URL='smtps:\/\/u:a\$b@m'$/m);
  assert.equal(sent.CLOUD_MASTER_KEY, key);
});

test('a tag that cannot be gone back to, or is not one, is refused', () => {
  assert.ok(validTag('b868838d'));
  for (const t of [undefined, '', 'latest', '-x', 'a b', 'a;rm']) assert.ok(!validTag(t), String(t));
});

/** Cloudflare, in memory. */
function fake(state) {
  return async (_env, method, path, body) => {
    state.calls.push(`${method} ${path.split('?')[0]}`);
    if (path.includes('/token')) return 'tok';
    if (path.includes('/configurations')) return (state.config = body);
    if (path.includes('/dns_records')) return method === 'GET' ? state.dns : void state.dns.push(body);
    if (method === 'GET') return state.tunnels;
    state.tunnels.push({ id: 't1' });
    return state.tunnels[0];
  };
}

test('the tunnel is made once, and a second run changes nothing', async () => {
  const state = { calls: [], tunnels: [], dns: [] };
  assert.equal(await tunnel(good, fake(state)), 'tok');
  assert.equal(await tunnel(good, fake(state)), 'tok');
  assert.equal(state.tunnels.length, 1);
  assert.deepEqual(state.dns.map((r) => r.content), ['t1.cfargotunnel.com']);
  assert.equal(state.config.config.ingress.at(-1).service, 'http_status:404');
});

test("a record that points somewhere else is never replaced", async () => {
  const state = { calls: [], tunnels: [{ id: 't1' }], dns: [{ type: 'A', content: '1.2.3.4' }] };
  await assert.rejects(tunnel(good, fake(state)), /already has a A record to 1\.2\.3\.4/);
  assert.equal(state.dns.length, 1);
});

test('the smoke test names what fails', async () => {
  const pages = { '/readyz': [200, '{"ok":true}'], '/': [200, '<html>'], '/manifest.webmanifest': [200, '{"icons":[]}'], '/relay/info': [200, '{"cloud_url":"https://app.test.dev"}'], '/relay/hint': [404, ''], '/api/v1/me': [401, ''] };
  const get = async (u) => { const [status, body] = pages[new URL(u).pathname]; return new Response(body, { status }); };
  assert.deepEqual(await smoke('app.test.dev', get), []);
  pages['/relay/hint'] = [200, ''];
  pages['/readyz'] = [503, ''];
  assert.deepEqual((await smoke('app.test.dev', get)).sort(), ['/readyz: answered 503, not 200', '/relay/hint: answered 200, not 404']);
});
