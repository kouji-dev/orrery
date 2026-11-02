// node --test scripts/release/list-ci/check-list.test.mjs   (no network: fixture responses)
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkEntry, checkList, parseSource, parseZipName, textProblems } from './check-list.mjs';

test('zip names parse as zipname.rs does', () => {
  const T = 'x86_64-pc-windows-msvc';
  assert.deepEqual(parseZipName(`git-0.2.1-${T}-rust.zip`), { id: 'git', version: '0.2.1', target: T, lang: 'rust' });
  assert.deepEqual(parseZipName('jira-0.4.0-node.zip'), { id: 'jira', version: '0.4.0', target: null, lang: 'node' });
  assert.equal(parseZipName('docs-pack-1.0.0-beta.2-none.zip').version, '1.0.0-beta.2');
  assert.equal(parseZipName('docs-pack-1.0.0-beta.2-none.zip').id, 'docs-pack');
  assert.equal(parseZipName('x-1.0.0+build.5-node.zip').version, '1.0.0+build.5');
  assert.equal(parseZipName('relay-0.2.1-aarch64-apple-darwin-rust.zip').target, 'aarch64-apple-darwin');
  for (const bad of [
    'git-0.2.1-rust.tar.gz', 'git-rust.zip', 'git-0.2-rust.zip', '0.2.1-rust.zip', '1.0.0-0.2.1-node.zip', 'git-0.2.1-.zip',
    'git-0.2.1-Rust.zip', 'Git-0.2.1-rust.zip', 'my--ext-0.2.1-node.zip', 'git-0.2.1-x86_64-rust.zip', 'git-1.0.0-beta-1-node.zip',
  ]) assert.equal(parseZipName(bad), null, bad);
});

test('sources: github forms scan, the rest do not', () => {
  assert.deepEqual(parseSource('github:kouji-dev/orrery-releases#git@0.2.1'), { owner: 'kouji-dev', repo: 'orrery-releases', id: 'git', version: '0.2.1' });
  assert.deepEqual(parseSource('github:you/buildgraph'), { owner: 'you', repo: 'buildgraph', id: undefined, version: undefined });
  assert.equal(parseSource('https://github.com/you/buildgraph.git').repo, 'buildgraph');
  assert.equal(parseSource('npm:orrery-ext-x'), null);
});

// A fixture GitHub: releases, a tree and raw manifests.
const fake = ({ assets = [], files = {} } = {}) => ({
  releases: async () => [{ tag_name: 'v1', assets: assets.map((name) => ({ name })) }],
  tree: async () => Object.keys(files),
  raw: async (_o, _r, p) => files[p],
});
const entry = (over = {}) => ({ id: 'buildgraph', version: '1.2.0', source: 'github:you/buildgraph', name: 'Build graph', description: 'Which build targets a change touches.', ...over });
const MANIFEST = (extra = '') => `[extension]\nid = "buildgraph"\nversion = "1.0.0"\n${extra}`;

test('a valid zip passes', async () => {
  const r = await checkEntry(entry(), fake({ assets: ['buildgraph-1.2.0-node.zip', 'SHA256SUMS'] }));
  assert.deepEqual(r.problems, []);
});

test('a manifest in the code passes', async () => {
  const r = await checkEntry(entry(), fake({ files: { 'ext/orrery.toml': MANIFEST() } }));
  assert.deepEqual(r.problems, []);
});

test('no valid zip and no manifest fails, naming the entry and the fix', async () => {
  const r = await checkEntry(entry(), fake({ assets: ['buildgraph-1.2.node.zip', 'other-1.0.0-node.zip', 'notes.zip'], files: { 'README.md': 'x', 'other/orrery.toml': '[extension]\nid = "other"\n' } }));
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0], /^buildgraph: you\/buildgraph has no zip named buildgraph-.*no orrery\.toml for `buildgraph`/);
});

test('#id picks one extension out of a multi-extension repository', async () => {
  const gh = fake({ assets: ['b-1.0.0-node.zip'] });
  assert.deepEqual((await checkEntry(entry({ source: 'github:you/mono#b' }), gh)).problems, []);
  assert.equal((await checkEntry(entry({ source: 'github:you/mono#c' }), gh)).problems.length, 1);
});

test('hidden fails', async () => {
  const r = await checkEntry(entry(), fake({ assets: ['buildgraph-1.2.0-node.zip'], files: { 'orrery.toml': MANIFEST('hidden = true\n') } }));
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0], /hidden = true/);
});

test('an npm source is skipped with a note; a failing fetch is a problem on its entry', async () => {
  const list = { extensions: [entry({ id: 'a', source: 'npm:a' }), entry({ id: 'b', source: 'github:you/gone' })] };
  const gh = { releases: async () => { throw new Error('GitHub answered 404'); }, tree: async () => [], raw: async () => '' };
  const r = await checkList(list, gh);
  assert.equal(r.notes.length, 1);
  assert.deepEqual(r.problems, ['b: GitHub answered 404']);
});

test('list text follows the conventions (same rules as listing_problems)', () => {
  assert.deepEqual(textProblems('Git', 'Git status, diffs, commits and branches as agent tools.'), []);
  const bad = (d) => textProblems('Agents', d).join('; ');
  assert.match(bad('Decision 0021: agents as Markdown files, run through core.'), /decision/);
  assert.match(bad('Git tools reusing the knowledge in ade/src-tauri/src/git/.'), /file paths/);
  assert.match(bad('Runs `orrery-ratatui` with no components at all.'), /no code/);
  assert.match(bad('Ollama, as an Orrery provider: no credential needed.'), /filler/);
  assert.match(bad('Two sentences here. And another one.'), /one sentence/);
  assert.match(textProblems('Git.', 'Git status, diffs and commits as tools.').join(';'), /title/);
});
