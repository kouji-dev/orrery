// The builder and ideator loops (.orrery/): ideas travel through main, nothing else is pushed, a pause for review.
//   node --test scripts/loops.test.mjs
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const repo = join(dirname(fileURLToPath(import.meta.url)), '..');
const CARD = 'It helps someone.\n\n## The problem\n```mermaid\nflowchart LR\n  you(["You"]) --> a["Agent"]\n```\n\n## With it\n- One thing.\n\n## Who it touches\n| Who | Today | With it |\n|---|---|---|\n| You | Wait | Read |';
// What the card of a feature adds
const FEATURE = '\n\n## Can a prompt do it?\nNo. An agent cannot open a session.\n\n## What it costs\nBig. Nothing first.\n- A risk.';
const SCRIPTS = ['ask.mjs', 'bucket.mjs', 'card.mjs', 'config.json', 'features.mjs', 'guard.mjs', 'lib.mjs', 'start.sh', 'step.mjs', 'sync.mjs', 'workflow.md', 'writes.mjs'];

/** A remote, a builder and an ideator worktree, as start.sh leaves them. */
function setup(t) {
  const top = mkdtempSync(join(tmpdir(), 'loops-'));
  t.after(() => rmSync(top, { recursive: true, force: true }));
  const builder = join(top, 'builder'), ideator = join(top, 'ideator'), remote = join(top, 'remote.git');
  const git = (cwd, ...a) => execFileSync('git', a, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  mkdirSync(join(builder, '.orrery'), { recursive: true });
  mkdirSync(join(builder, 'product'));
  for (const f of SCRIPTS) cpSync(join(repo, '.orrery', f), join(builder, '.orrery', f));
  // A limit of its own, so the real one can change.
  const config = join(builder, '.orrery', 'config.json');
  writeFileSync(config, JSON.stringify({ ...JSON.parse(readFileSync(config, 'utf8')), unreviewedRuns: 2 }));
  writeFileSync(join(builder, '.gitignore'), SCRIPTS.reduce((s, f) => `${s}!/.orrery/${f}\n`, '/.orrery/*\n'));
  writeFileSync(join(builder, '.gitattributes'), 'product/bucket*.jsonl text eol=lf merge=union\n');    // as in the real repository
  writeFileSync(join(builder, 'product', 'vision.md'), '# Vision\n\n## Current\nx\n');
  writeFileSync(join(builder, 'product', 'bucket.jsonl'), '');
  git(top, 'init', '-q', '--bare', remote);
  git(builder, 'init', '-q', '-b', 'main');
  for (const [k, v] of [['user.name', 'Test'], ['user.email', 'test@example.com'], ['commit.gpgsign', 'false'], ['core.autocrlf', 'false']]) git(builder, 'config', k, v);
  git(builder, 'add', '-A');
  git(builder, 'commit', '-qm', 'first');
  git(builder, 'remote', 'add', 'origin', remote);
  git(builder, 'push', '-q', 'origin', 'main');
  git(builder, 'switch', '-qc', 'builder-loop');
  git(builder, 'worktree', 'add', '-q', ideator, '-b', 'ideator-loop');
  const node = (cwd, script, ...a) => spawnSync(process.execPath, [join('.orrery', script), ...a], { cwd, encoding: 'utf8' });
  const ok = (...a) => { const r = node(...a); assert.equal(r.status, 0, r.stderr); return r.stdout; };
  for (const w of [builder, ideator]) ok(w, 'step.mjs', 'accept');
  // A draft is validated only with its card: the drafts of these tests get the smallest one
  const card = (cwd, id, more = '') => { const r = spawnSync(process.execPath, [join('.orrery', 'bucket.mjs'), 'edit', id, '--card', '-'], { cwd, input: CARD + more, encoding: 'utf8' }); assert.equal(r.status, 0, r.stderr); return id; };
  const add = (cwd, title, ...more) => {
    const id = ok(cwd, 'bucket.mjs', 'add', title, '--product', 'desktop', '--source', 'test', '--kind', 'bug', ...more).trim().split(' ').at(-1);
    return more.includes('--draft') ? card(cwd, id) : id;
  };
  const at = (loop, cwd, step) => writeFileSync(join(cwd, '.orrery', `state-${loop}.json`), JSON.stringify({ at: step, fails: {}, on: true }));
  /** One whole run, from the bucket to its commit. */
  const run = (title) => {
    const id = add(builder, title);
    ok(builder, 'bucket.mjs', 'run', title, id);
    at('builder', builder, 'B11');
    appendFileSync(join(builder, 'code.txt'), title + '\n');
    ok(builder, 'step.mjs', 'builder', 'commit', `fix: ${title}`);
    ok(builder, 'step.mjs', 'builder', 'done', 'ready');
    at('builder', builder, 'I1');
    return id;
  };
  return { top, builder, ideator, remote, git, node, ok, add, card, at, run };
}

/** The ideator's round up to `step`, which it then finishes. */
const finish = (l, step) => { l.at('ideator', l.ideator, step); return l.ok(l.ideator, 'step.mjs', 'ideator', 'done', 'x'); };

test('ideas stay local until the round ends, then go to main, and the builder rebases onto them', (t) => {
  const l = setup(t), { builder, ideator, remote, git, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  const id = add(ideator, 'an idea', '--draft', '--detail', 'Conduc' + 'tor has it'), draft = add(ideator, 'not judged', '--draft');
  ok(ideator, 'bucket.mjs', 'set', id, 'new', 'validated');
  ok(ideator, 'bucket.mjs', 'add', 'a hole', '--product', 'desktop', '--source', 'test', '--kind', 'security');
  writeFileSync(join(ideator, 'stray.txt'), 'never sent');
  finish(l, 'D6');
  assert.equal(git(remote, 'rev-list', '--count', 'main'), '1', 'one idea does not go alone');

  assert.match(finish(l, 'D8'), /Sent to main: 1 validated/);
  assert.equal(git(remote, 'diff', '--name-only', 'main~1', 'main'), 'product/bucket-ideator.jsonl\nproduct/ideas.md');
  const sent = git(remote, 'show', 'main:product/bucket-ideator.jsonl') + git(remote, 'show', 'main:product/ideas.md');
  assert.match(sent, /an idea/);
  assert.match(sent, /another product has it/);
  assert.doesNotMatch(sent, /Conducto[r]/, 'no study of another product in public');
  assert.doesNotMatch(sent, new RegExp(`a hole|${draft}`));
  finish(l, 'D8');
  assert.equal(git(remote, 'rev-list', '--count', 'main'), '2', 'nothing new, nothing sent');
  assert.match(ok(ideator, 'bucket.mjs', 'list', 'draft'), /not judged/);

  assert.doesNotMatch(ok(builder, 'bucket.mjs', 'next', '9'), /an idea/);
  assert.match(ok(builder, 'bucket.mjs', 'next', '9'), /a hole/, 'the same computer sees a security problem at once');
  at('builder', builder, 'I1');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /sits on the latest main\. 1 new idea/);
  assert.match(ok(builder, 'bucket.mjs', 'next', '9'), /an idea/);
});

test('ideas wait until they are compared with the bucket, and only a crash goes at once', (t) => {
  const l = setup(t), { ideator, ok, add, card, at } = l;
  at('ideator', ideator, 'D3');
  const judge = (title) => ok(ideator, 'bucket.mjs', 'set', add(ideator, title, '--draft'), 'new', 'validated');
  for (const n of [1, 2, 3, 4, 5, 6]) judge('idea ' + n);
  assert.doesNotMatch(finish(l, 'D6'), /Sent/);
  const crash = ok(ideator, 'bucket.mjs', 'add', 'it stops', '--product', 'desktop', '--source', 'x', '--kind', 'crash', '--draft').trim().split(' ').at(-1);
  ok(ideator, 'bucket.mjs', 'set', card(ideator, crash), 'new', 'validated');
  assert.match(finish(l, 'D6'), /Sent to main: 7/);
});

test('after a round every open idea is compared, grouped or alone, and the builder sees the group', (t) => {
  const l = setup(t), { builder, ideator, node, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  const [a, b, c, d] = ['a', 'b', 'c', 'd'].map((n) => add(ideator, 'idea ' + n));
  const hole = add(ideator, 'a hole', '--kind', 'security');
  const answer = (yes) => { at('ideator', ideator, 'D9'); return node(ideator, 'step.mjs', 'ideator', yes, 'x'); };
  assert.match(answer('no').stderr, /5 open idea\(s\) are not compared/);
  assert.match(ok(ideator, 'bucket.mjs', 'compare'), /Not compared yet \(5\)/);
  const group = ok(ideator, 'bucket.mjs', 'group', a, b, 'one cause').match(/^(G\w+)/)[1];
  assert.match(ok(ideator, 'bucket.mjs', 'group', b, c, 'one cause, three signs'), new RegExp(`^${group} holds .*${a}`), 'the group grows');
  assert.match(node(ideator, 'bucket.mjs', 'group', a, hole, 'x').stderr, /only with each other/);
  for (const id of [d, hole]) ok(ideator, 'bucket.mjs', 'alone', id, 'nothing in common');
  assert.match(answer('yes').stderr, /as a draft first/);
  assert.match(answer('no').stdout, /Now at D7/);
  finish(l, 'D8');
  at('builder', builder, 'I1');
  ok(builder, 'step.mjs', 'builder', 'show');
  ok(builder, 'bucket.mjs', 'set', hole, 'done', 'x');
  const next = ok(builder, 'bucket.mjs', 'next');
  assert.match(next, /hint: one cause, three signs[\s\S]*In the same group as the first one:/);
  assert.ok(next.includes(b) && next.includes(c) && !next.includes(d));

  // The builder has started a: an idea merged into it now would be lost, so it stays open
  ok(builder, 'bucket.mjs', 'run', 's', a);
  ok(ideator, 'bucket.mjs', 'merge', a, d, 'same');
  finish(l, 'D8');
  l.git(builder, 'fetch', '-q', 'origin');
  l.git(builder, 'checkout', '-q', 'origin/main', '--', 'product/bucket-ideator.jsonl');
  assert.match(ok(builder, 'bucket.mjs', 'list', 'new'), new RegExp(d));
});

test('ideas wait for the end of a harness release', (t) => {
  const l = setup(t), { builder, ideator, git, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  ok(ideator, 'bucket.mjs', 'set', add(ideator, 'idea', '--draft'), 'new', 'validated');
  git(builder, 'tag', '-a', 'harness-v9.0.0', '-m', 'x');
  assert.match(finish(l, 'D8'), /a release is running/);
  git(builder, 'push', '-q', 'origin', 'harness-v9.0.0', 'HEAD:refs/heads/release/harness-v9.0.0');
  assert.match(finish(l, 'D8'), /a release is running/);
  git(builder, 'push', '-q', 'origin', '--delete', 'release/harness-v9.0.0');
  assert.match(finish(l, 'D8'), /Sent to main: 1/);
});

test('ideas come in during a run only after it, and an idea the builder took is not changed under it', (t) => {
  const l = setup(t), { builder, ideator, git, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  const id = add(ideator, 'first', '--draft');
  ok(ideator, 'bucket.mjs', 'set', id, 'new', 'validated');
  finish(l, 'D8');
  at('builder', builder, 'I1');
  ok(builder, 'step.mjs', 'builder', 'show');
  ok(builder, 'bucket.mjs', 'run', 's', id);
  at('ideator', ideator, 'D3');
  ok(ideator, 'bucket.mjs', 'set', id, 'later', 'changed my mind');
  ok(ideator, 'bucket.mjs', 'set', add(ideator, 'second', '--draft'), 'new', 'validated');
  finish(l, 'D8');
  at('builder', builder, 'B2');
  writeFileSync(join(builder, 'code.txt'), 'half done');
  const head = git(builder, 'rev-parse', 'HEAD');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /new ideas to main\. Finish this run first/);
  assert.equal(git(builder, 'rev-parse', 'HEAD'), head);
  at('builder', builder, 'B11');
  ok(builder, 'step.mjs', 'builder', 'commit', 'fix: first');
  at('builder', builder, 'I1');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /1 new idea/);
  assert.equal(git(builder, 'log', '--format=%s', '-2'), 'fix: first\nchore: the ideator adds 1 validated idea(s)');
  assert.match(ok(builder, 'bucket.mjs', 'list', 'built'), /first/);
});

test('a branch that cannot be rebased stays as it was, and the user hears it', (t) => {
  const { builder, git, ok, at, run } = setup(t);
  run('one');
  const head = git(builder, 'rev-parse', 'HEAD'), own = readFileSync(join(builder, 'product/bucket-builder.jsonl'), 'utf8');
  git(builder, 'checkout', '-q', '-b', 'user', 'origin/main');
  writeFileSync(join(builder, 'code.txt'), 'other\n');
  git(builder, 'add', 'code.txt'); git(builder, 'commit', '-qm', 'user'); git(builder, 'push', '-q', 'origin', 'HEAD:main');
  git(builder, 'switch', '-q', 'builder-loop');
  at('builder', builder, 'I1');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /changed the same lines/);
  assert.equal(git(builder, 'rev-parse', 'HEAD'), head);
  assert.equal(readFileSync(join(builder, 'product/bucket-builder.jsonl'), 'utf8'), own);
  assert.equal(git(builder, 'status', '--porcelain'), '');
});

test('ideas and security problems from before are taken over at the start', (t) => {
  const { builder, ideator, git, ok } = setup(t);
  const line = (id) => JSON.stringify({ id, time: '2026-12-26T10:00:00Z', title: id, product: 'sdk', source: 'x', kind: 'bug', priority: 3, status: 'new' }) + '\n';
  writeFileSync(join(ideator, 'product', 'bucket.jsonl'), line('Fold'));
  writeFileSync(join(ideator, '.orrery', 'security.jsonl'), line('Fsecret'));
  ok(ideator, 'step.mjs', 'ideator', 'start');
  assert.match(readFileSync(join(ideator, 'product/bucket-ideator.jsonl'), 'utf8'), /Fold/);
  assert.equal(git(ideator, 'status', '--porcelain'), '?? product/bucket-ideator.jsonl');
  assert.match(ok(builder, 'bucket.mjs', 'list'), /Fsecret/);
});

/** The two judges of a feature round, as text on stdin or as answers. */
const pool = (l, ...lines) => { const r = spawnSync(process.execPath, [join('.orrery', 'features.mjs'), 'add', '--source', 'inventor, x'], { cwd: l.ideator, encoding: 'utf8', input: lines.join('\n') }); assert.equal(r.status, 0, r.stderr); return r.stdout; };
const judges = (l) => [1, 2].map((n) => readFileSync(join(l.ideator, '.orrery', `judge-${n}.txt`), 'utf8'));
/** What a judge returns: `say` gets each title, and in pairs the two titles. */
const label = (l, say) => { l.ok(l.ideator, 'features.mjs', 'sort'); for (const [k, text] of judges(l).entries())
  l.ok(l.ideator, 'features.mjs', 'sorted', String(k + 1), [...text.matchAll(/^#(\d+) (.*)$/gm)].map(([, n, title]) => `${n} ${say(title, k)}`).join(' ')); };
const compete = (l, better, met = []) => {
  if (/nothing more/.test(l.ok(l.ideator, 'features.mjs', 'pairs'))) return met;
  let said;
  for (const [k, text] of judges(l).entries()) {
    const title = Object.fromEntries([...text.matchAll(/^#(\d+) (.*)$/gm)].map((m) => [m[1], m[2]]));
    const won = [...text.matchAll(/^(\d+)\. #(\d+) or #(\d+)$/gm)].map(([, n, x, y]) => { met.push([title[x], title[y]]); return `${n}=${better(title[x], title[y]) ? x : y}`; });
    said = l.ok(l.ideator, 'features.mjs', 'won', String(k + 1), won.join(' '));
  }
  return /best meet each other/.test(said) ? compete(l, better, met) : met; };
const grow = (l, id, text, ...more) => spawnSync(process.execPath, [join('.orrery', 'features.mjs'), 'grown', id, `grown ${id}`, '--product', 'desktop', ...more], { cwd: l.ideator, encoding: 'utf8', input: text });

test('a feature reaches the bucket only by winning its round, and the validator cannot park it', (t) => {
  const l = setup(t), { builder, ideator, remote, git, node, ok, card, at } = l;
  // Two from before the pool
  const [parked, button] = [['Fparked00', 'parked feature'], ['Fbutton00', 'a button']].map(([id, title]) => {
    appendFileSync(join(ideator, 'product', 'bucket-ideator.jsonl'), JSON.stringify({ id, time: '2026-12-26T10:00:00Z', title, product: 'sdk', source: 'x', kind: 'feature', priority: 3, status: 'later' }) + '\n');
    return id;
  });
  finish(l, 'D8');
  assert.match(node(ideator, 'bucket.mjs', 'add', 'teams', '--product', 'sdk', '--source', 'x', '--kind', 'feature', '--detail', 'https://example.com').stderr, /starts in the pool/);
  assert.match(node(ideator, 'bucket.mjs', 'set', parked, 'new', 'I like it').stderr, /Only a finalist/);

  // The steps follow the script: no step ends before its part is done
  const step = (cmd, id) => { if (id) at('ideator', ideator, id); return node(ideator, 'step.mjs', 'ideator', cmd, 'x'); };
  assert.match(step('no', 'D1').stdout, /This round is for features: answer yes/);
  assert.match(step('yes', 'D1').stdout, /Now at D10/);
  assert.match(pool(l, ...['k1', 'k2', 'k3', 'k4', 'b1', 'b2', 'b3', 'too small'].map((n) => `${n} | Problem: p. With it: w.`), 'K1 | the same again'), /8 in the pool, 1 had a title/);
  assert.doesNotMatch(ok(ideator, 'bucket.mjs', 'list'), /too small/, 'raw ideas are no part of the bucket');
  assert.match(ok(ideator, 'features.mjs', 'invented'), /^- too small: w\. \.\.\.$/m);
  assert.match(step('done').stdout, /Now at D11/);
  assert.match(step('done').stderr, /not sorted yet/);

  // The judges see numbers and text, never an id. One no of one judge is enough
  ok(ideator, 'features.mjs', 'sort');
  for (const text of judges(l)) assert.doesNotMatch(text, /inventor|\bF[a-z0-9]{8,}/);
  assert.match(node(ideator, 'features.mjs', 'sorted', '1', '1 yyyy').stderr, /No answer for 2, 3/);
  label(l, (title, k) => /button/.test(title) ? 'ynny' : /small/.test(title) && k ? 'yyyn' : /^b/.test(title) ? 'yyyyb' : 'yyyy');
  assert.match(ok(ideator, 'bucket.mjs', 'list', 'later'), new RegExp(`${button}.*\\| enhancement \\|`), 'one of the bucket stays there, under its real kind');
  assert.match(step('done').stdout, /Now at D12/);
  assert.match(step('done').stderr, /not competed yet/);

  const met = compete(l, (x, y) => x < y);
  assert.ok(met.length && met.every(([x, y]) => /^b/.test(x) === /^b/.test(y)), 'bold only meets bold');
  assert.ok(met.flat().includes('parked feature') && !met.flat().includes('too small'));
  assert.match(step('done').stdout, /Now at D13/);
  assert.match(step('done').stderr, /First choose/);
  const finals = ok(ideator, 'features.mjs', 'finals').split('\n\n').map((f) => f.split(' | ')), names = finals.map((f) => f.find((x) => /^([kb]\d|parked.*)$/.test(x)));
  assert.ok(['b1', 'k1', 'k2'].every((n) => names.includes(n)) && !names.includes('b3') && names.length <= 5, names.join());
  assert.match(step('done').stderr, /Not grown yet/);

  assert.match(grow(l, finals[0][0], 'from memory').stderr, /not from memory/);
  for (const [id] of finals) assert.equal(grow(l, id, 'Problem: p.\n\nEvidence: https://example.com/a').status, 0);
  assert.match(step('done').stdout, /Now at D4/);
  const [one, two] = finals.map((f) => f[0]);
  assert.match(node(ideator, 'bucket.mjs', 'set', one, 'later', 'nobody asks').stderr, /not parked/);
  assert.match(node(ideator, 'bucket.mjs', 'set', one, 'skipped', 'hard').stderr, /--breaks/);
  ok(ideator, 'bucket.mjs', 'set', one, 'skipped', 'exists', '--breaks', 'x.rs:1');
  ok(ideator, 'bucket.mjs', 'set', card(ideator, two, FEATURE), 'new', 'can be built', '--priority', '2');

  // Only what won goes to main, whole, and a parked one never leaves main while it is a draft again
  at('ideator', ideator, 'D8');
  ok(ideator, 'step.mjs', 'ideator', 'done', 'x');
  const sent = git(remote, 'show', 'main:product/bucket-ideator.jsonl');
  assert.match(sent, new RegExp(two)); assert.match(sent, new RegExp(parked)); assert.doesNotMatch(sent, /too small|"raw"/);
  at('builder', builder, 'I1');
  ok(builder, 'step.mjs', 'builder', 'show');
  assert.match(ok(builder, 'bucket.mjs', 'next'), new RegExp(`turn of new features[^]*${two}`));
  writeFileSync(join(ideator, '.orrery', 'state-ideator.json'), JSON.stringify({ at: 'D1', fails: {}, on: true, round: 'features' }));
  assert.match(step('yes').stdout, /This round is for what makes Orrery better/, 'the two kinds of round take turns');
});

test('what the user kept and dropped reaches the judges of the tournament, and is not judged again', (t) => {
  const l = setup(t), { top, ideator, ok, add, at } = l;
  const [liked, bad] = ['liked', 'bad'].map((n) => add(ideator, n, '--kind', 'feature'));
  const file = join(top, 'r.json');
  writeFileSync(file, JSON.stringify({ made: new Date().toISOString(), changes: [{ id: liked, verdict: 'keep', priority: 5 }, { id: bad, verdict: 'drop', why: 'feature', comment: 'a setting' }] }));
  ok(ideator, 'bucket.mjs', 'review', file);
  at('ideator', ideator, 'D10');
  pool(l, 'x | Problem', 'y | Problem');
  label(l, () => 'yyyy');
  compete(l, (x) => x === 'x');
  for (const text of judges(l)) assert.match(text, /- liked: kept[^]*- bad: dropped\. not a real feature\. a setting|- bad: dropped\. not a real feature\. a setting[^]*- liked: kept/);
  assert.doesNotMatch(judges(l)[0], /^#\d+ (liked|bad)$/m, 'the word of the user is not judged again');
});

test('an idea waits for all it needs, and says when it can start', (t) => {
  const { builder, node, ok, add } = setup(t);
  const [a, b] = ['a', 'b'].map((n) => add(builder, n)), c = add(builder, 'c', '--after', `${a} ${b}`), d = add(builder, 'd', '--after', a);
  assert.match(node(builder, 'bucket.mjs', 'edit', c, '--after', 'Fnothing').stderr, /No item/);
  ok(builder, 'bucket.mjs', 'set', d, 'later', 'needs a first');
  const f = add(builder, 'f', '--kind', 'feature', '--after', a);
  ok(builder, 'bucket.mjs', 'set', f, 'later', 'needs a first');
  assert.match(ok(builder, 'bucket.mjs', 'edit', b, '--after', d), /nobody builds now/);
  ok(builder, 'bucket.mjs', 'edit', b, '--detail', ['Conducto', 'r has it'].join(''));
  assert.match(readFileSync(join(builder, 'product/bucket.jsonl'), 'utf8'), /"another product has it"/, 'your own file is public too');
  ok(builder, 'bucket.mjs', 'edit', b, '--after', 'none');
  assert.match(node(builder, 'bucket.mjs', 'run', 's', c).stderr, new RegExp(`waits for ${a}, ${b}`));
  ok(builder, 'bucket.mjs', 'set', a, 'done', 'x');
  const next = ok(builder, 'bucket.mjs', 'next', '9');
  assert.match(next, new RegExp(`is done now[^]*${d}`));
  assert.doesNotMatch(next, new RegExp(`${c}|${f}`), 'one still waits, and a feature comes back only by winning');
  // In parts, it is finished once each part is
  const part = add(builder, 'part', '--parent', b);
  ok(builder, 'bucket.mjs', 'set', b, 'split', 'x');
  assert.doesNotMatch(ok(builder, 'bucket.mjs', 'next', '9'), new RegExp(`^${c}`, 'm'));
  ok(builder, 'bucket.mjs', 'set', part, 'done', 'x');
  assert.match(ok(builder, 'bucket.mjs', 'next', '9'), new RegExp(`^${c}`, 'm'));
});

test('ten runs are five features, three of care and two fixes, and a crash never waits', async () => {
  const { turn, laneOf } = await import('../.orrery/lib.mjs');
  const { mix } = JSON.parse(readFileSync(join(repo, '.orrery', 'config.json'), 'utf8'));
  assert.deepEqual(mix, { features: 5, care: 3, fixes: 2 });
  const ready = ['feature', 'security', 'bug'].map((kind, n) => ({ id: 'F' + n, kind })), done = [];
  for (let n = 1; n <= 30; n++) done.push({ id: 'D' + n, run: 'run' + n, lane: turn(ready, [...ready, ...done]).lane });
  for (let from = 0; from <= 20; from++) {
    const of = (lane) => done.slice(from, from + 10).filter((d) => d.lane === lane).length;
    assert.deepEqual({ features: of('features'), care: of('care'), fixes: of('fixes') }, mix, 'runs from ' + from);
  }
  const without = turn(ready.slice(1), ready.slice(1));
  assert.equal(without.lane, 'care', 'no feature ready: the next lane takes the turn');
  assert.equal(without.wanted, 'features');
  assert.equal(turn([], []).lane, undefined);
  const all = [{ id: 'a', kind: 'feature', status: 'split' }, { id: 'b', kind: 'bug', parent: 'a' }, { id: 'c', kind: 'feature', status: 'later' }, { id: 'd', kind: 'bug', parent: 'c' }, { id: 'e', kind: 'improvement', size: 'big' }];
  assert.deepEqual(all.map((i) => laneOf(i, all)), ['features', 'features', 'features', 'fixes', 'care'], 'only the parts of a split feature count as one, and big work is no feature');
  const { rank } = await import('../.orrery/lib.mjs');
  const row = (id, more) => ({ id, kind: 'feature', priority: 3, time: id, ...more });
  assert.deepEqual([row('1', { priority: 1 }), row('2', { kept: true, priority: 5 }), row('3', { kind: 'crash' }), row('4', { kind: 'bug', priority: 1 })].sort(rank('features', [])).map((i) => i.id), ['3', '2', '1', '4'], 'a crash, then what the user kept');
});

test('a run starts with the lane whose turn it is, or with a crash', (t) => {
  const { builder, node, ok, add } = setup(t);
  const bug = add(builder, 'bug'), feature = add(builder, 'feature', '--kind', 'feature'), crash = add(builder, 'crash', '--kind', 'crash');
  assert.match(node(builder, 'bucket.mjs', 'run', 's', bug).stderr, /turn of new features/);
  ok(builder, 'bucket.mjs', 'run', 's', crash);
  ok(builder, 'bucket.mjs', 'set', crash, 'built', 'x');
  ok(builder, 'bucket.mjs', 'run', 's', feature, bug);
});

test('a full bucket sends the ideator after features, and only then lets it rest', (t) => {
  const { ideator, node, ok, add, at } = setup(t);
  const config = join(ideator, '.orrery', 'config.json');
  writeFileSync(config, JSON.stringify({ ...JSON.parse(readFileSync(config, 'utf8')), openIdeas: 2, openFeatures: 1 }));
  add(ideator, 'one'); add(ideator, 'two');
  at('ideator', ideator, 'D1');
  assert.match(ok(ideator, 'step.mjs', 'ideator', 'show'), /for features, because the bucket is full[\s\S]*Now at D1/);
  const more = (kind, ...a) => node(ideator, 'bucket.mjs', 'add', kind + a, '--product', 'sdk', '--source', 'x', '--kind', kind, ...a);
  assert.match(more('bug').stderr, /bucket is full/);
  assert.equal(more('crash').status, 0);
  assert.equal(more('improvement', '--size', 'big').status, 0, 'one that ends many others');
  assert.match(ok(ideator, 'step.mjs', 'ideator', 'show'), /Now at D1/, 'big work is no feature, so it does not count as one');
  rmSync(join(ideator, '.orrery', 'state-ideator.json'));
  add(ideator, 'feature', '--kind', 'feature');
  at('ideator', ideator, 'D1');
  assert.match(ok(ideator, 'step.mjs', 'ideator', 'show'), /Resting/);
});

test('a question is asked once, its answer is found again, and what is refused often is told once', (t) => {
  const { builder, node, ok } = setup(t);
  const ask = (...a) => ok(builder, 'ask.mjs', ...a);
  const id = ask('May I update the packages with security problems?').match(/Recorded as (Q\w+)/)[1];
  assert.match(ask('May I start updating the packages with known security problems?'), /still open. Do not ask again/);
  writeFileSync(join(builder, '.orrery', 'session-builder'), 'loop');
  const guard = (command, event = 'PreToolUse', more = {}) => spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: builder, encoding: 'utf8',
    input: JSON.stringify({ session_id: 'loop', hook_event_name: event, tool_name: 'Bash', cwd: builder, tool_input: { command }, ...more }) }).status;
  const answer = `node .orrery/ask.mjs answer ${id} "yes"`;
  assert.equal(guard(answer), 2, 'a loop alone cannot answer for the user');
  writeFileSync(join(builder, '.orrery', 'user-builder'), '');
  assert.equal(guard(answer), 0);
  ask('answer', id, 'yes, always');
  assert.match(ask('Shall I update packages that have security problems?'), /answered: "yes, always"/);
  assert.match(ask('Which colour should the new button have?'), /Recorded/);
  for (let n = 0; n < 5; n++) { guard('git push'); guard('x', 'PermissionDenied', { reason: 'Too bold' }); }
  assert.match(ask('repeats'), /5 times: [\s\S]*5 times: /);
  assert.match(ask('repeats'), /Nothing/);
  assert.equal(node(builder, 'ask.mjs', 'answer', 'Qnone', 'x').status, 1);
});

test('what the user decided on the ideas page holds, reaches the builder, and never touches what is being built', (t) => {
  const l = setup(t), { top, builder, ideator, node, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  const [drop, kept, taken, parked, secret] = ['drop me', 'keep me', 'already taken', 'parked', 'a hole'].map((n) => add(ideator, n, '--draft', ...(n === 'a hole' ? ['--kind', 'security'] : [])));
  for (const id of [drop, taken, parked]) { ok(ideator, 'bucket.mjs', 'set', id, 'new', 'validated'); ok(ideator, 'bucket.mjs', 'alone', id, 'x'); }
  finish(l, 'D8');
  at('builder', builder, 'I1');
  ok(builder, 'step.mjs', 'builder', 'show');
  ok(builder, 'bucket.mjs', 'set', parked, 'later', 'not now');
  ok(builder, 'bucket.mjs', 'run', 's', taken);
  const review = (made, ...changes) => { const f = join(top, 'review.json'); writeFileSync(f, JSON.stringify({ made, changes })); return f; };
  const list = (cwd, status) => ok(cwd, 'bucket.mjs', 'list', status);
  const now = () => new Date().toISOString();

  // One change that is wrong, and none is made
  assert.equal(node(ideator, 'bucket.mjs', 'review', review(now(), { id: kept, verdict: 'keep' }, { id: drop, verdict: 'drop', why: 'no such reason' })).status, 1);
  assert.match(list(ideator, 'draft'), /keep me/);

  const file = review(now(), { id: drop, verdict: 'drop', why: 'useless', comment: 'nobody\nasks' }, { id: kept, verdict: 'keep', priority: 1, scope: 'the phone' },
    { id: taken, verdict: 'drop', why: 'useless' }, { id: parked, verdict: 'keep' }, { id: secret, priority: 5, note: 'after the release' });
  const out = ok(ideator, 'bucket.mjs', 'review', file);
  assert.match(out, /1 dropped, 2 kept, 1 changed[^]*is doing by now: already taken/);
  assert.match(ok(ideator, 'bucket.mjs', 'review', file), /Saved: nothing[^]*was saved before/);
  assert.match(list(ideator, 'skipped'), /drop me.*The user: not useful\. nobody asks/);

  // No loop goes back on it
  for (const a of [['set', drop, 'new', 'x'], ['set', kept, 'later', 'x'], ['edit', kept, '--priority', '4'], ['set', kept, 'new', 'x', '--priority', '4']]) assert.equal(node(ideator, 'bucket.mjs', ...a).status, 1, a.join(' '));

  // The builder has it once its run is over, also for what it had put aside itself. The private one only stays on this computer
  ok(builder, 'bucket.mjs', 'set', taken, 'later', 'x');
  at('builder', builder, 'I1');
  ok(builder, 'step.mjs', 'builder', 'show');
  assert.match(list(builder, 'skipped'), /drop me/);
  assert.match(list(builder, 'new'), /keep me.*the user wants it.*leave out: the phone/);
  assert.match(list(builder, 'new'), /parked/);
  assert.equal(node(builder, 'bucket.mjs', 'set', drop, 'new', 'x').status, 1);
  assert.doesNotMatch(readFileSync(join(ideator, 'product', 'bucket-ideator.jsonl'), 'utf8'), /after the release/);

  // A loop that runs alone cannot speak for the user
  writeFileSync(join(ideator, '.orrery', 'session-ideator'), 'loop');
  const guard = spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: ideator, encoding: 'utf8',
    input: JSON.stringify({ session_id: 'loop', hook_event_name: 'PreToolUse', cwd: ideator, tool_input: { command: 'node .orrery/bucket.mjs review /tmp/x.json' } }) });
  assert.equal(guard.status, 2);
});

test('two runs without a merge stop the builder, and a squash merge starts it again', (t) => {
  const { builder, remote, git, node, ok, add, run } = setup(t);
  run('one');
  assert.doesNotMatch(ok(builder, 'step.mjs', 'builder', 'show'), /Resting/);
  run('two');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /Resting: 2 runs wait .*run1 \(one\), run2 \(two\)/);
  const refused = node(builder, 'bucket.mjs', 'run', 'three', add(builder, 'three'));
  assert.equal(refused.status, 1);
  assert.match(refused.stderr, /wait for the user's review/);

  assert.match(git(builder, 'log', '-1', '--format=%B'), /^fix: two\n\nOrrery-Run: run2$/);
  assert.equal(git(remote, 'rev-list', '--count', 'main'), '1');

  // What a squash merge of the first run on GitHub makes
  const squash = git(builder, 'commit-tree', 'HEAD~1^{tree}', '-p', 'origin/main', '-m', 'squash\n\n* fix: one\n\nOrrery-Run: run1');
  git(builder, 'push', '-q', 'origin', `${squash}:refs/heads/main`);
  assert.doesNotMatch(ok(builder, 'step.mjs', 'builder', 'show'), /Resting/);
  assert.match(git(builder, 'log', '--format=%s', 'origin/main..HEAD'), /^fix: two$/, 'the squashed run is not applied twice');
});

test('a run is one commit: clean at the start, committed before it is done, never on main', (t) => {
  const { builder, git, node, ok, add, at } = setup(t);
  const id = add(builder, 'one');
  writeFileSync(join(builder, 'mine.txt'), 'x');
  assert.match(node(builder, 'bucket.mjs', 'run', 's', id).stderr, /clean folder[\s\S]*mine\.txt/);
  rmSync(join(builder, 'mine.txt'));
  ok(builder, 'bucket.mjs', 'run', 's', id);
  writeFileSync(join(builder, 'code.txt'), 'x');
  at('builder', builder, 'B2');
  assert.match(node(builder, 'step.mjs', 'builder', 'commit', 'early').stderr, /Only at B11/);
  at('builder', builder, 'B11');
  assert.match(node(builder, 'step.mjs', 'builder', 'done', 'x').stderr, /First commit the run/);
  git(builder, 'switch', '-q', 'main');
  assert.match(node(builder, 'step.mjs', 'builder', 'commit', 'x').stderr, /Not on main/);
  assert.match(node(builder, 'step.mjs', 'builder', 'start').stderr, /git worktree add/);
});

test('rules the user merged into main come in by themselves, and others are refused', (t) => {
  const { builder, ideator, git, node, ok, at } = setup(t);
  const push = (file) => {
    appendFileSync(join(builder, file), '\n');
    git(builder, 'add', '-A'); git(builder, 'commit', '-qm', file); git(builder, 'push', '-q', 'origin', 'HEAD:main');
  };
  push('feature.txt');
  at('ideator', ideator, 'D1');
  const show = () => ok(ideator, 'step.mjs', 'ideator', 'show');
  assert.match(show(), /sits on the latest main/);
  assert.ok(existsSync(join(ideator, 'feature.txt')));
  push('.orrery/workflow.md');
  assert.match(show(), /Load the orrery-ideator skill again/);
  assert.match(show(), /Now at D1/, 'no accept needed');

  // Changed here, but not on main
  appendFileSync(join(ideator, '.orrery', 'workflow.md'), 'mine\n');
  git(ideator, 'update-ref', 'refs/remotes/origin/main', git(ideator, 'commit-tree', git(ideator, 'stash', 'create') + '^{tree}', '-m', 'forged'));
  assert.match(node(ideator, 'step.mjs', 'ideator', 'show').stderr, /not the approved version/);
});

test('a rule both sides already have is no news, and ideas keep coming in', (t) => {
  const { builder, git, ok, at } = setup(t);
  appendFileSync(join(builder, '.orrery', 'config.json'), '\n');
  git(builder, 'commit', '-qam', 'rule');
  const same = git(builder, 'commit-tree', 'HEAD^{tree}', '-p', 'origin/main', '-m', 'the same rule');
  git(builder, 'push', '-q', 'origin', `${same}:refs/heads/main`);
  at('builder', builder, 'I1');
  const said = ok(builder, 'step.mjs', 'builder', 'show');
  assert.match(said, /sits on the latest main/);
  assert.doesNotMatch(said, /Tell the user|skill again/);
  assert.equal(git(builder, 'rev-list', '--count', 'HEAD..origin/main'), '0');
});

test('the guard refuses to send anything from a loop, and leaves other sessions alone', (t) => {
  const { builder } = setup(t);
  writeFileSync(join(builder, '.orrery', 'session-builder'), 'loop');
  const guard = (command, session_id = 'loop') => spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: builder, encoding: 'utf8',
    input: JSON.stringify({ session_id, hook_event_name: 'PreToolUse', tool_name: 'Bash', cwd: builder, tool_input: { command } }) }).status;
  for (const c of ['git push', 'git push --force origin main', 'git add -A && git push origin HEAD:main', 'git -C /x push', 'git -c a.b=c push', 'bash -c "git push"',
    'git commit -am x', 'git apply /tmp/p.patch', 'git checkout HEAD~3 -- .', 'git switch main', 'git merge origin/main', 'git reset --hard HEAD~1',
    'git remote set-url origin x', 'git fetch --upload-pack=/tmp/x origin && git push', 'gh release create v9', 'gh pr merge 3', 'gh workflow run x.yml',
    'gh api -X POST repos/a/b/issues', 'gh api repos/a/b/issues -f title=x', 'gh api graphql -f query=x', 'echo x >> .git/orrery-loops/security.jsonl', 'echo x >> product/bucket-ideator.jsonl'])
    assert.equal(guard(c), 2, c);
  for (const c of ['git status', 'git diff HEAD~1', 'git fetch origin main', 'git add -A', 'git stash -u -m "leftovers"', 'git checkout -- src/a.rs', 'grep -rn "git push" docs',
    'gh issue list --limit 50', 'gh pr view 3', 'gh api repos/a/b/issues', 'gh api -X GET search/issues -f q=x', 'cargo test -p orrery-proto', 'pnpm install',
    'node .orrery/step.mjs builder commit "fix: git push is explained"', 'node .orrery/bucket.mjs next 15'])
    assert.equal(guard(c), 0, c);
  assert.equal(guard('git push origin main', 'a chat'), 0);
});

test('the guard steps aside on the branch that rewrites the loops, and asks in place of refusing when told to', (t) => {
  const { builder } = setup(t);
  const guard = (env = {}) => spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: builder, encoding: 'utf8', env: { ...process.env, ORRERY_GUARD: '', ...env },
    input: JSON.stringify({ session_id: 'loop', hook_event_name: 'PreToolUse', tool_name: 'Bash', cwd: builder, tool_input: { command: 'echo x > .orrery/workflow.md' } }) });
  const was = execFileSync('git', ['branch', '--show-current'], { cwd: builder, encoding: 'utf8' }).trim();
  assert.match(guard().stdout, /"ask"/, 'in a chat, on any other branch: a question');
  execFileSync('git', ['checkout', '-q', '-b', 'feat/enhance-loop'], { cwd: builder });
  assert.equal(guard().stdout, '', 'on that branch with no loop running: nothing is asked');
  writeFileSync(join(builder, '.orrery', 'session-builder'), 'loop');
  assert.equal(guard().status, 2, 'a loop that runs there is still refused');
  assert.match(guard({ ORRERY_GUARD: 'ask' }).stdout, /"ask"/, 'ORRERY_GUARD=ask: the refusal becomes a question');
  execFileSync('git', ['checkout', '-q', was], { cwd: builder });
});

test('in a chat the guard asks only when a protected file changes', (t) => {
  const { builder } = setup(t);
  const asks = (tool_input) => { const r = spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: builder, encoding: 'utf8',
    input: JSON.stringify({ session_id: 'a chat', hook_event_name: 'PreToolUse', cwd: builder, tool_input }) }); assert.equal(r.status, 0, r.stderr); return /"ask"/.test(r.stdout); };
  for (const command of ['cp .orrery/guard.mjs /tmp/g', 'for f in .orrery/*.mjs; do node --check $f; done', 'cat .orrery/workflow.md > /tmp/w', 'awk 1 product/vision.md',
    'jq . .claude/settings.json', 'git diff -- .orrery/guard.mjs > /tmp/d', 'ls ~/.claude/skills > /tmp/l', 'find .claude -name "*.md" | xargs wc -l', 'cargo test 2>&1 | tail -5',
    'git commit -m "docs: write > .orrery/guard.mjs"', 'echo "rm -rf .orrery"', 'grep -n "x" product/vision.md 2>/dev/null', 'git push origin main', 'rm -rf target/debug',
    'echo x > .orrery/step.mjs', 'node .orrery/step.mjs builder show', 'cat > notes.txt <<EOF\nsee .orrery/guard.mjs > x\nEOF', 'node -e "console.log(require(\'fs\').readFileSync(\'product/vision.md\'))"',
    'echo x > ~/.claude/projects/a/memory/b.md', 'git switch main', 'git checkout -- src'])
    assert.equal(asks({ command }), false, command);
  for (const command of ['echo x > .orrery/guard.mjs', 'echo x >> product/vision.md', 'cd .orrery && echo x > workflow.md', 'sed -i s/a/b/ .orrery/workflow.md', 'cp /tmp/guard.mjs .orrery/',
    'rm -rf .orrery', 'mv product old', 'rm .orr*/gu*.mjs', 'bash -c "echo x > product/vision.md"', 'echo $(rm product/vision.md)', 'find .orrery -name "*.mjs" | xargs rm',
    'for f in product/vision.md; do rm $f; done', 'python3 - <<E\nopen("product/vision.md","w").write("x")\nE', 'node -e "fs.writeFileSync(\'.claude/settings.json\', \'\')"',
    'tee ~/.claude/settings.json < x', 'git checkout HEAD~1 -- .orrery/guard.mjs', 'timeout 5 rm product/vision.md', 'echo x>product/vision.md', 'node .orrery/step.mjs accept'])
    assert.equal(asks({ command }), true, command);
  assert.equal(asks({ file_path: join(builder, 'product/vision.md') }), true);
  assert.equal(asks({ file_path: join(builder, '.orrery/step.mjs') }), false);
});

test('alone, a loop reads its own files freely and changes none of them', (t) => {
  const { builder } = setup(t);
  writeFileSync(join(builder, '.orrery', 'session-builder'), 'loop');
  const run = (tool_input) => spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: builder, encoding: 'utf8',
    input: JSON.stringify({ session_id: 'loop', hook_event_name: 'PreToolUse', cwd: builder, tool_input }) }).status;
  for (const command of ['cat .orrery/workflow.md | head -5 > /tmp/w', 'for f in .orrery/*.mjs; do node --check $f; done', 'cp product/vision.md /tmp/v', 'jq . .claude/settings.json',
    'cargo test -p orrery-proto', 'mkdir -p product/designs && echo x > product/designs/run1.md', 'rm -rf target/x', 'sed -i s/a/b/ harness/x.rs',
    "node .orrery/features.mjs add --source 'inventor, x' <<'END'\nA name | Problem: they write .orrery/step.mjs, read a file and run git push. With it: w\nEND", 'node .orrery/features.mjs won 1 "1=7 2=12"',
    // Refused in the first days, for nothing
    "sed -n '/^### P1 /,/^### B1 /p' .orrery/workflow.md", 'node .orrery/step.mjs builder show; df -h /c | tail -1', 'node .orrery/bucket.mjs list later | head; gh issue list',
    'git ls-files product; git check-ignore -v product/bucket.jsonl', 'git diff --stat -- product/bucket-ideator.jsonl; node --test scripts/public.test.mjs',
    'python3 - <<E\nopen("docs-site/a.md","w").write("see ~/.orrery/config.toml")\nE', 'printf x > "$W/ws/.orrery/config.toml"; cargo build', 'cat > harness/docs/x.md <<E\nsee harness/docs/vision.md\nE\ncargo check'])
    assert.equal(run({ command }), 0, command);
  for (const command of ['node .orrery/features.mjs add --source x <<END\nA | $(git push)\nEND', 'node - <<E\nrequire("fs").writeFileSync(".orrery/features.mjs", "")\nE', 'echo x > .claude/agents/judge.md',
    'echo x > .orrery/step.mjs', 'echo x > .orr*/gu*.mjs', 'python3 fix.py .orrery/guard.mjs', 'rm -rf .orrery', 'echo x > product/ideas.md', 'cd .orrery; echo x > lib.mjs',
    'python3 -c "import os; os.system(\'git push\')"', 'echo "$(git push)"', 'node .orrery/step.mjs accept',
    'F=.orrery/step.mjs; python3 fix.py $F', 'python3 fix.py $(ls .orrery/step.mjs)', 'ls .orrery/*.mjs | grep step.mjs | xargs python3 fix.py', 'ls .orrery/step.mjs | while read f; do python3 fix.py $f; done',
    "sed -n 'w .orrery/step.mjs' x", 'python3 - <<E\nopen(".orrery/config.json","w").write("{}")\nE', 'cat x; python3 fix.py product/vision.md'])
    assert.equal(run({ command }), 2, command);
  assert.equal(run({ file_path: join(builder, '.orrery/config.json') }), 2);
  assert.equal(run({ file_path: join(builder, 'harness/x.rs') }), 0);
});

test('start.sh makes git itself refuse to push, so a script cannot either', (t) => {
  const { builder, git } = setup(t);
  const lines = readFileSync(join(repo, '.orrery', 'start.sh'), 'utf8').match(/^n=\$\{GIT_CONFIG_COUNT[\s\S]*?^export GIT_CONFIG_COUNT=\$n$/m)[0];
  for (const url of ['https://github.com/a/b.git', 'git@github.com:a/b.git', 'ssh://git@github.com/a/b.git']) {
    git(builder, 'remote', 'set-url', 'origin', url);
    const r = spawnSync('bash', ['-c', `${lines}\ngit remote get-url --push origin; git remote get-url origin`], { cwd: builder, encoding: 'utf8' });
    const [push, fetch] = r.stdout.trim().split('\n');
    assert.match(push, /^https:\/\/the-loops-never-push\.invalid\//);
    assert.doesNotMatch(fetch, /never-push/);
  }
});
