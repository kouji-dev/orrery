import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { ORDER, PROVIDERS, macFiles, missing, parseArgs, refusal, startFirst } from './mac-build.mjs';

const ENV = {
  CODEMAGIC_API_TOKEN: 'cm', CODEMAGIC_HARNESS_APP_ID: 'app',
  BITRISE_API_TOKEN: 'br', BITRISE_APP_SLUG: 'slug',
  CIRCLECI_TOKEN: 'cc', CIRCLECI_PROJECT_SLUG: 'circleci/org/proj', CIRCLECI_DEFINITION_ID: 'def',
};
const ok = (json) => ({ ok: true, status: 200, text: JSON.stringify(json) });
const no = (status, json) => ({ ok: false, status, text: JSON.stringify(json) });
/** A `send` answering by host, recording what was asked. */
function net(answers) {
  const asked = [];
  return { asked, send: async (r) => (asked.push(r), answers[new URL(r.url).host](r)) };
}

test('the order is Codemagic, Bitrise, CircleCI', () => assert.deepEqual(ORDER, ['codemagic', 'bitrise', 'circleci']));

test('arguments: the verbs, and a wrong one fails with the usage', () => {
  assert.deepEqual(parseArgs(['start']), { verb: 'start', tag: null, only: null, provider: null, id: null });
  assert.equal(parseArgs(['start', '--tag', 'v0.30.17', '--only', 'bitrise']).only, 'bitrise');
  assert.deepEqual([parseArgs(['status', 'circleci', 'abc']).provider, parseArgs(['status', 'circleci', 'abc']).id], ['circleci', 'abc']);
  assert.throws(() => parseArgs([]), /say one of/);
  assert.throws(() => parseArgs(['start', '--only', 'github']), /use codemagic, bitrise, circleci/);
  assert.throws(() => parseArgs(['start', '--tag', 'harness-v1.0.0']), /vX\.Y\.Z/);
  assert.throws(() => parseArgs(['status', 'bitrise']), /say one of/);
});

test('Codemagic takes it: nothing else is asked', async () => {
  const n = net({ 'api.codemagic.io': () => ok({ buildId: 'b1' }) });
  const got = await startFirst(ORDER, ENV, 'v1.2.3', 'yml', n.send, () => {});
  assert.deepEqual(got, { provider: 'codemagic', id: 'b1', page: 'https://codemagic.io/app/app/build/b1' });
  assert.equal(n.asked.length, 1);
  assert.deepEqual(n.asked[0].body, { appId: 'app', workflowId: 'desktop-mac', tag: 'v1.2.3' });
});

test('Codemagic out of minutes: Bitrise gets its config, then the build', async () => {
  const said = [];
  const n = net({
    'api.codemagic.io': () => no(402, { error: 'BILLING_NOT_ENABLED', message: 'Please enable billing to continue building' }),
    'api.bitrise.io': (r) => (r.url.endsWith('/bitrise.yml') ? ok({}) : ok({ build_slug: 's9', build_url: 'https://app.bitrise.io/build/s9' })),
  });
  const got = await startFirst(ORDER, ENV, 'v1.2.3', 'the yml', n.send, (l) => said.push(l));
  assert.deepEqual(got, { provider: 'bitrise', id: 's9', page: 'https://app.bitrise.io/build/s9' });
  assert.match(said[0], /codemagic: 402 Please enable billing/);
  assert.deepEqual(n.asked[1].body, { app_config_datastore_yaml: 'the yml' });
  assert.deepEqual(n.asked[2].body, { hook_info: { type: 'bitrise' }, build_params: { tag: 'v1.2.3', workflow_id: 'desktop-mac' } });
});

test('both refuse: CircleCI builds the tag with main\'s config', async () => {
  const n = net({
    'api.codemagic.io': () => no(402, { message: 'billing' }),
    'api.bitrise.io': () => no(403, { message: 'build limit reached' }),
    'circleci.com': () => ok({ id: 'p1', number: 7 }),
  });
  const got = await startFirst(ORDER, ENV, 'v1.2.3', 'yml', n.send, () => {});
  assert.deepEqual(got, { provider: 'circleci', id: 'p1', page: 'https://app.circleci.com/pipelines/circleci/org/proj/7' });
  // Bitrise refused its config: the build was not asked for.
  assert.equal(n.asked.filter((r) => r.url.includes('bitrise')).length, 1);
  assert.deepEqual(n.asked.at(-1).body, { definition_id: 'def', config: { tag: 'v1.2.3' }, checkout: { tag: 'v1.2.3' }, parameters: { tag: 'v1.2.3' } });
});

test('one not set up is skipped, saying what to add; all refusing fails with each reason and the way out', async () => {
  const { BITRISE_API_TOKEN, ...env } = ENV;
  assert.deepEqual(missing('bitrise', env), ['BITRISE_API_TOKEN']);
  const n = net({ 'api.codemagic.io': () => no(402, { message: 'billing' }), 'circleci.com': () => ok({ message: 'no id here' }) });
  await assert.rejects(startFirst(ORDER, env, 'v1.2.3', 'yml', n.send, () => {}), (e) => {
    assert.match(e.message, /codemagic: 402 billing/);
    assert.match(e.message, /bitrise: not set up \(add BITRISE_API_TOKEN to ~\/\.tauri\/release\.env\)/);
    assert.match(e.message, /circleci: 200 answered no build id/);
    assert.match(e.message, /pnpm release:desktop:local build/);
    return true;
  });
});

test('--only asks that provider alone', async () => {
  const n = net({ 'circleci.com': () => ok({ id: 'p2' }) });
  assert.equal((await startFirst(['circleci'], ENV, 'v1.2.3', 'yml', n.send, () => {})).provider, 'circleci');
  assert.equal(n.asked.length, 1);
});

test('a refusal is one short line of the provider\'s words, never the token', () => {
  assert.equal(refusal(402, '{"error":"BILLING_NOT_ENABLED","message":"Please enable billing"}'), '402 Please enable billing');
  assert.equal(refusal(500, '<html>\n  down\n</html>'), '500 <html> down </html>');
  assert.equal(refusal(400, 'x'.repeat(500)).length, 204);
});

test('a build\'s state is read from each provider\'s answer', () => {
  assert.equal(PROVIDERS.codemagic.state({ build: { status: 'building' } }), 'building');
  assert.equal(PROVIDERS.bitrise.state({ data: { status_text: 'success' } }), 'success');
  assert.equal(PROVIDERS.circleci.state({ items: [{ name: 'desktop-mac', status: 'running' }] }), 'desktop-mac: running');
  assert.match(PROVIDERS.circleci.state({ items: [] }), /no workflow yet/);
});

test('fetch: its arguments, and Codemagic has nothing to fetch', () => {
  assert.deepEqual([parseArgs(['fetch', 'bitrise', 'b1']).verb, parseArgs(['fetch', 'bitrise', 'b1']).id], ['fetch', 'b1']);
  assert.throws(() => parseArgs(['fetch', 'bitrise']), /say one of/);
  assert.throws(() => parseArgs(['fetch', 'codemagic', 'b1']), /uploads its build into the draft itself/);
});

test('fetch: the two files of the version, or what the build kept instead', () => {
  const kept = [{ name: 'Orrery_1.2.3_aarch64.app.tar.gz' }, { name: 'Orrery_1.2.3_aarch64.dmg' }, { name: 'log.txt' }];
  assert.deepEqual(macFiles(kept, '1.2.3').map((a) => a.name), ['Orrery_1.2.3_aarch64.dmg', 'Orrery_1.2.3_aarch64.app.tar.gz']);
  assert.throws(() => macFiles(kept, '1.2.4'), /kept Orrery_1\.2\.3_aarch64\.app\.tar\.gz, Orrery_1\.2\.3_aarch64\.dmg, log\.txt, not Orrery_1\.2\.4_aarch64\.dmg/);
  assert.throws(() => macFiles([], '1.2.4'), /kept nothing/);
});

test('fetch: an archive without its version (a build from before the rename) is refused', () => {
  const kept = [{ name: 'Orrery.app.tar.gz' }, { name: 'Orrery_1.2.3_aarch64.dmg' }];
  assert.throws(() => macFiles(kept, '1.2.3'), /not Orrery_1\.2\.3_aarch64\.dmg and Orrery_1\.2\.3_aarch64\.app\.tar\.gz/);
});

test('fetch: Bitrise asks each file for its address; CircleCI walks pipeline, workflow, job', async () => {
  const br = await PROVIDERS.bitrise.artifacts(ENV, 'b1', async (url) =>
    url.endsWith('/artifacts') ? { data: [{ title: 'a.dmg', slug: 's1' }] } : { data: { expiring_download_url: `${url}?key` } });
  assert.deepEqual(br, [{ name: 'a.dmg', url: 'https://api.bitrise.io/v0.1/apps/slug/builds/b1/artifacts/s1?key', headers: {} }]);
  const cc = await PROVIDERS.circleci.artifacts(ENV, 'p1', async (url) => {
    if (url.endsWith('/pipeline/p1/workflow')) return { items: [{ id: 'w1' }] };
    if (url.endsWith('/workflow/w1/job')) return { items: [{ job_number: 7 }, {}] };
    assert.ok(url.endsWith('/project/circleci/org/proj/7/artifacts'), url);
    return { items: [{ path: 'artifacts/Orrery_1.2.3_aarch64.app.tar.gz', url: 'https://x/y' }] };
  });
  assert.deepEqual(cc, [{ name: 'Orrery_1.2.3_aarch64.app.tar.gz', url: 'https://x/y', headers: { 'Circle-Token': 'cc' } }]);
});

const repoFile = (p) => readFileSync(new URL(`../../${p}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
/** Each hosted Mac's config: codemagic.yaml from its `desktop-mac` workflow on (harness-mac builds the harness). */
const MAC_CONFIGS = {
  bitrise: () => repoFile('bitrise.yml'),
  circleci: () => repoFile('.circleci/config.yml'),
  codemagic: () => repoFile('codemagic.yaml').split('\n  desktop-mac:\n')[1],
};

test('mac-ci: every hosted Mac runs scripts/release/mac-ci.sh once, and none repeats its body', () => {
  for (const [name, read] of Object.entries(MAC_CONFIGS)) {
    const yml = read();
    assert.ok(yml, `${name}: no desktop-mac config`);
    assert.equal(yml.split('bash scripts/release/mac-ci.sh ').length - 1, 1, `${name} calls mac-ci.sh once`);
    for (const body of ['rustup', 'desktop-package.mjs', 'xcodebuild', 'corepack', 'SOURCE_DATE_EPOCH', 'RUSTFLAGS', 'cp dist-desktop']) {
      assert.ok(!yml.includes(body), `${name} repeats mac-ci.sh's "${body}"`);
    }
  }
  assert.match(MAC_CONFIGS.codemagic(), /mac-ci\.sh "\$\{CM_TAG:-\}" dist-mac --sign/);
  assert.ok(!MAC_CONFIGS.bitrise().includes('--sign') && !MAC_CONFIGS.circleci().includes('--sign'), 'only Codemagic holds the key');
});

test('mac-ci: CircleCI runs only on the script\'s tag parameter, on a tag, and keeps only the .dmg and the archive', () => {
  const cc = MAC_CONFIGS.circleci();
  assert.match(cc, /\n {4}when: << pipeline\.parameters\.tag >>\n/);
  assert.match(cc, /filters:\n {12}tags:\n {14}only: \/\.\*\/\n/);
  assert.match(cc, /mac-ci\.sh "\$tag" artifacts\n/);
  assert.match(cc, /store_artifacts:\n {10}path: artifacts\n/);
  const sh = repoFile('scripts/release/mac-ci.sh');
  const copies = sh.split('\n').filter((l) => /\bcp\b/.test(l));
  assert.deepEqual(copies, [
    'cp dist-desktop/*.dmg dist-desktop/*.app.tar.gz "$out/"',
    'if [ -n "$sign" ]; then cp dist-desktop/*.app.tar.gz.sig "$out/"; fi',
  ]);
});

test('mac-ci: the script is valid bash, strict, and refuses a missing argument', (t) => {
  const sh = repoFile('scripts/release/mac-ci.sh');
  assert.ok(sh.includes('\nset -euo pipefail\n'));
  // Through stdin, LF: whatever line ends this checkout has, and whichever bash (Git's, WSL's, a Mac's) is first.
  const syntax = spawnSync('bash', ['-n'], { input: sh, encoding: 'utf8' });
  if (syntax.error) return t.skip('no bash here');
  assert.equal(syntax.status, 0, syntax.stderr);
  const bare = spawnSync('bash', ['-s'], { input: sh, encoding: 'utf8' });
  assert.equal(bare.status, 2);
  assert.match(bare.stdout, /usage: bash scripts\/release\/mac-ci\.sh <tag> <out-dir>/);
});
