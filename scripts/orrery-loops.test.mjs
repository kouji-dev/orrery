// How the ideator learns where the user wants to go (.orrery/features.mjs), and how an idea is told (.orrery/card.mjs), in a copy of the scripts.
//   node --test scripts/orrery-loops.test.mjs
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { blocks, flowchart, problems, screen, split } from '../.orrery/card.mjs';
import { icons, looks } from '../.orrery/lib.mjs';

const ROOT = path.resolve(import.meta.dirname, '..');

function copy(t) {
  const dir = mkdtempSync(path.join(tmpdir(), 'orrery-loops-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  mkdirSync(path.join(dir, '.orrery'));
  mkdirSync(path.join(dir, 'product'));
  for (const f of ['lib.mjs', 'features.mjs', 'bucket.mjs', 'sync.mjs', 'card.mjs']) cpSync(path.join(ROOT, '.orrery', f), path.join(dir, '.orrery', f));
  spawnSync('git', ['init', '-q', dir]);
  const run = (script) => (input, ...args) => {
    const r = spawnSync(process.execPath, [path.join(dir, '.orrery', script), ...args], { input, encoding: 'utf8' });
    return { ok: r.status === 0, out: r.stdout + r.stderr };
  };
  return { dir, features: run('features.mjs'), bucket: run('bucket.mjs') };
}

test('what the user judges reaches the direction and the tests of a feature', (t) => {
  const { dir, features: run } = copy(t);
  const bucket = path.join(dir, 'product/bucket.jsonl');
  const line = (o) => JSON.stringify({ kind: 'feature', priority: 3, time: '2026-01-01T00:00:00.000Z', at: '2026-01-01T00:00:00.000Z', detail: 'Problem: x. With it: y.', ...o }) + '\n';

  // Judged by the user, and nothing written down yet: a round does not start
  const later = new Date(Date.now() + 60000).toISOString();
  writeFileSync(bucket, line({ id: 'F1', title: 'Many agents', status: 'new', kept: true, review: '2026-01-02T00:00:00.000Z', note: 'think SDK first' }));
  assert.match(run('', 'check', 'D1').out, /judged 1 idea/);
  assert.match(run('', 'taste').out, /Many agents: kept.*think SDK first/);
  assert.equal(run('', 'taste', 'save').ok, false, 'an empty text would forget everything');
  assert.ok(run('Many agents as one team', 'taste', 'save').ok);
  assert.ok(run('', 'check', 'D1').ok);
  // A word that came after it stops the next round again
  writeFileSync(bucket, readFileSync(bucket, 'utf8') + line({ id: 'F2', title: 'Slow change', status: 'skipped', held: true, review: later, reason: 'The user: a prompt can do it' }));
  assert.equal(run('', 'check', 'D1').ok, false);

  // The tests changed: what passed the old ones is sorted once more, what the user judged is not
  writeFileSync(bucket, readFileSync(bucket, 'utf8') + line({ id: 'F3', title: 'Old winner', status: 'new', passed: true }));
  assert.ok(run('', 'sort').ok);
  const judge = readFileSync(path.join(dir, '.orrery/judge-1.txt'), 'utf8');
  assert.match(judge, /#1 Old winner/);
  assert.doesNotMatch(judge, /Many agents/);
  for (const n of ['1', '2']) assert.ok(run('', 'sorted', n, '1 yyyy').ok);
  assert.match(run('', 'sort').out, /Everything is sorted/);

});

const CARD = `You start every agent by hand. A session can now start others.

## The problem
\`\`\`mermaid
flowchart LR
  you(["You"]) --> a["Agent 1"] -->|"its answer"| you
\`\`\`

## With it
- One session starts the others.

## Who it touches
| Who | Today | With it |
|---|---|---|
| You | Carry messages | Read one answer |`;
const MORE = `

## Can a prompt do it?
No. An agent cannot open a session.

## What it costs
Big. Nothing first.
- A risk.`;

test('a card keeps its limits, and says what is wrong', () => {
  assert.deepEqual(problems(CARD, false), []);
  assert.deepEqual(problems(CARD + MORE, true), []);
  assert.equal(split(CARD).top, 'You start every agent by hand. A session can now start others.');
  assert.match(problems(CARD, true)[0], /Can a prompt do it/, 'a feature needs all five parts');
  assert.match(problems('word '.repeat(36) + CARD, false)[0], /35 at most/);
  assert.match(problems(CARD.replace('- One', '- See src/app.ts near 12. One'), false)[0], /No ids, files/);
  assert.match(problems(CARD + MORE.replace('No. An', 'Yes. An'), true)[0], /it is no feature/);
  assert.match(problems(CARD.replace('| Read one answer |', '|'), false)[0], /another number of cells/);
  assert.match(problems(CARD.replace('a["Agent 1"]', 'end["Agent 1"]'), false)[0], /a word of Mermaid/);
});

test('a card shows each screen it changes, before and after', () => {
  const shown = (name, html) => '### ' + name + '\n```html\n' + html + '\n```';
  const put = (text) => CARD.replace('## Who it touches', '## What changes on screen\n' + text + '\n\n## Who it touches');
  const row = '<div class="o-item">src/app.ts <span data-new>new</span><span data-old>old</span></div>', known = new Set(['o-item', '--accent']);
  assert.deepEqual(problems(put(shown('Sidebar', row)), false, known), [], 'a bug has the part too, and a screen may show the name of a file');
  assert.deepEqual(problems(put(shown('Sidebar', row)) + MORE, true, known), []);
  assert.deepEqual(problems(put(Array(9).fill(shown('Long', row.replace('new<', 'word '.repeat(400) + '<'))).join('\n\n')), false), [], 'the screens do not count for the length');
  assert.match(problems(put('A sentence.'), false)[0], /only screens/);
  assert.match(problems(put(shown('Sidebar', row.replace('new<', 'word '.repeat(2800) + '<'))), false)[0], /14000 at most/);
  assert.match(problems(CARD + '\n\n## What changes on screen\n' + shown('Sidebar', row), false)[0], /between With it and Who/);
  assert.match(problems(put(shown('Sidebar', row.replace('o-item', 'mine'))), false, known)[0], /class mine is not in/);
  assert.equal(blocks(shown('Sidebar', row))[0].screen, 'Sidebar');
  assert.deepEqual(screen(row), { today: '<div class="o-item">src/app.ts <span data-old>old</span></div>', then: '<div class="o-item">src/app.ts <span data-new>new</span></div>' });
  assert.equal(screen('<div data-new>a</div>').today, null);
  assert.equal(screen('<div data-old>a</div>').then, null);
});

test('a menu shows the icons of the app', () => {
  const menu = (inside) => '<div class="o-menu"><div class="o-menu__item" data-new>' + inside + '<span>Pin</span></div></div>', icon = (name) => '<span class="o-icon" data-icon="' + name + '"></span>';
  const known = new Set(['o-menu', 'o-menu__item', 'o-icon', 'icon:pin']);
  assert.match(screen(menu(icon('pin')), known).then, /data-icon="pin"/);
  assert.throws(() => screen(menu(''), known), /starts with its icon/);
  assert.throws(() => screen(menu(icon('nope')), known), /no icon nope/);
  assert.throws(() => screen(menu(icon('../x'))), /no icon/);
  assert.throws(() => screen('<button data-new>a<button>b</button></button>'), /a button in a button/);
  assert.ok(icons().trash.startsWith('<path') && icons().pin, 'the icons are read from the design system');
});

test('a screen is drawn in the window of the app', () => {
  const { window, components } = looks();
  assert.ok(components.includes('.o-btn') && window.includes('.w-top'));
  assert.match(window, /\.ss-tab\{[^}]*height|\.ss-tab\{[^}]*min-width:96px/, 'the tabs are the ones of the design system');
  assert.ok(!/ds-icon/.test(window), 'its icons are drawn as ours');
  for (const part of ['w-tabs', 'ss-list']) assert.ok(window.includes('.' + part), part + ' may stand in a screen in place of the usual');
  const app = readFileSync(path.join(ROOT, 'harness/clients/desktop/ui/shell.ts'), 'utf8'), size = (name) => app.match(new RegExp('export const ' + name + ' = (\\d+)'))[1];
  const tokens = looks().tokens, token = (name) => tokens.match(new RegExp('--' + name + ': (\\d+)px'))[1];
  assert.deepEqual([token('desk-top-h'), token('desk-status-h'), token('desk-pane-head-h')], [size('TOP'), size('STATUS'), size('STRIP')], 'the bars are as high as in the app');
});

test('a screen holds nothing that runs, loads or is not ours', () => {
  const said = (inside, known) => { try { screen('<div data-new>' + inside + '</div>', known); return 'drawn'; } catch (e) { return e.message; } };
  assert.equal(said('<p class="a" style="color: var(--accent); padding: 4px; border-top: 1px solid var(--accent)">a &lt; b > c<hr><input type="text"></p>', new Set(['a', '--accent'])), 'drawn');
  for (const bad of ['<script>alert(1)</script>', '<img src=x onerror=alert(1)>', '<IMG SRC="x">', '<svg></svg>', '<style>a{}</style>', '<iframe></iframe>', '<link rel="x">', '<!-- a -->', '<a href="x">a</a>', '<div', '< div>', '<br>']) assert.notEqual(said(bad), 'drawn', bad);
  for (const attr of ['onclick="a()"', 'src="x"', 'href="x"', 'id="a"', "class='a'", 'class=a', 'STYLE="a"', 'autofocus', 'title="<b>"']) assert.notEqual(said(`<p ${attr}>a</p>`), 'drawn', attr);
  for (const style of ['background: url(x)', 'background: u\\72l(x)', 'background: u&#114;l(x)', 'background: image-set(x)', '@import x', 'color: #fff', 'color: red', 'background: rgb(0 0 0)', 'position: fixed', 'color: var(--mine)', 'background/**/: red']) assert.notEqual(said(`<p style="${style}">a</p>`, new Set()), 'drawn', style);
  assert.match(said('<p>a'), /closes another/);
  assert.match(said('</div><div>'), /one element/);
  assert.throws(() => screen('<div>a</div>'), /nothing changes/);
  assert.throws(() => screen('<div data-new>a'), /not closed/);
  assert.throws(() => screen('a <div data-new>a</div>'), /one element/);
});

test('a graph knows its order and the arrow that goes back', () => {
  const { nodes, edges } = flowchart('flowchart LR\n  a["A"] --> b["B"]:::bad --> c(["C"])\n  c -->|"again"| a');
  assert.deepEqual(nodes.map((n) => [n.id, n.at, n.mark, n.person]), [['a', 0, undefined, false], ['b', 1, 'bad', false], ['c', 2, undefined, true]]);
  assert.deepEqual(edges.map((e) => [e.back, e.label]), [[false, undefined], [false, undefined], [true, 'again']]);
  assert.throws(() => flowchart('flowchart LR\n  a["A"] --> b'), /no words/);
});

test('an idea is judged only once people can read it, and a keep can say why', (t) => {
  const { dir, bucket } = copy(t);
  writeFileSync(path.join(dir, '.orrery/state-ideator.json'), '{"on":true,"at":"D3"}');
  const id = bucket('', 'add', 'Many agents', '--product', 'desktop', '--source', 'x', '--kind', 'enhancement', '--detail', 'Problem: x.', '--draft').out.match(/F\w+/)[0];
  assert.match(bucket('', 'set', id, 'new', 'good').out, /its card first/);
  assert.match(bucket('Only a top', 'edit', id, '--card', '-').out, /not saved/);
  assert.ok(bucket(CARD, 'edit', id, '--card', '-').ok);
  assert.ok(bucket(CARD.replace('- One', '- Two'), 'edit', id, '--card', '-').ok);
  const cards = readFileSync(path.join(dir, 'product/bucket-ideator.jsonl'), 'utf8').split('\n').filter((l) => l.includes('"card":'));
  assert.ok(cards.length === 1 && cards[0].includes('- Two'), 'a card that main does not have yet is replaced');
  assert.ok(bucket('', 'set', id, 'new', 'good').ok);
  assert.doesNotMatch(bucket('', 'list', 'nocard').out, /Many agents/);
  writeFileSync(path.join(dir, '.orrery/state-ideator.json'), '{}');    // a chat with the user
  const review = path.join(dir, 'review.json');
  const keep = (why) => writeFileSync(review, JSON.stringify({ made: new Date().toISOString(), changes: [{ id, title: 'x', verdict: 'keep', why }] }));
  keep('nonsense');
  assert.match(bucket('', 'review', review).out, /does not know/);
  keep('daily');
  assert.ok(bucket('', 'review', review).ok);
  assert.match(bucket('', 'list').out, /The user wants it: I would use it every day/);
});

test('the ideas page opens with its filters in the address, and only under this computer\'s name', async (t) => {
  const port = 45000 + (process.pid % 1000);
  const page = spawn(process.execPath, [path.join(ROOT, '.claude/skills/orrery-ideas/view.mjs'), port], { cwd: ROOT, stdio: ['ignore', 'pipe', 'inherit'] });
  t.after(() => page.kill());
  await once(page.stdout, 'data');
  const get = (at) => fetch(`http://127.0.0.1:${port}${at}`).then((r) => r.status);
  assert.equal(await get('/?kind=feature&search=a%20b'), 200);
  assert.equal(await get('/nothing?/'), 404);
  const other = await new Promise((done, fail) => http.get({ host: '127.0.0.1', port, path: '/?x', headers: { host: 'example.com' } }, (r) => done(r.resume().statusCode)).on('error', fail));
  assert.equal(other, 403);
});

test('what the user writes gets an answer, and what they drop is gone from every idea', (t) => {
  const { dir, bucket, features } = copy(t);
  const line = (o) => JSON.stringify({ kind: 'bug', product: 'desktop', source: 'x', priority: 3, status: 'new', time: '2026-01-01T00:00:00.000Z', at: '2026-01-01T00:00:00.000Z', ...o }) + '\n';
  writeFileSync(path.join(dir, 'product/bucket.jsonl'), line({ id: 'F1', title: 'Accounts', detail: 'Problem: x. Shares a part with F2.' }) + line({ id: 'F2', title: 'Replay', detail: 'Problem: y.' }) + line({ id: 'F3', title: 'Phone', detail: 'Problem: z.' }));
  const review = path.join(dir, 'review.json');
  writeFileSync(review, JSON.stringify({ made: new Date().toISOString(), changes: [{ id: 'F1', verdict: 'keep', note: 'check each agent' }, { id: 'F2', verdict: 'drop', why: 'useless' }, { id: 'F3', verdict: 'keep' }] }));
  const { out } = bucket('', 'review', review);
  assert.match(out, /Rework each.*\n {2}F1 Accounts/);
  assert.match(out, /F1 Accounts, names F2/);
  assert.doesNotMatch(out, /F3 Phone/, 'a choice without words needs no answer');

  writeFileSync(path.join(dir, '.orrery/state-ideator.json'), '{"on":true,"at":"D1"}');
  assert.ok(features('A direction', 'taste', 'save').ok);
  assert.match(features('', 'check', 'D1').out, /waits for an answer/);
  assert.match(bucket('', 'edit', 'F1', '--detail', 'Problem: x. Still with F2.').out, /user dropped this/);
  assert.match(bucket('', 'edit', 'F3', '--after', 'F2').out, /user dropped this/);
  assert.equal(bucket('', 'edit', 'F2', '--detail', 'Problem: y, told better.').ok, false, 'a dropped idea is not written again');
  assert.match(bucket('', 'edit', 'F2', '--product', 'harness, desktop').out, /would someone who uses only that one notice it/);
  assert.match(bucket('', 'list', 'skipped').out, /F2 .*harness, desktop/, 'a right product opens nothing again');
  assert.equal(bucket('', 'answer', 'F2', 'x').ok, false);
  assert.equal(bucket('', 'answer', 'F1').ok, false, 'an answer says what changed');
  assert.ok(bucket('', 'edit', 'F1', '--detail', 'Problem: x. Each agent is checked.').ok);
  assert.ok(bucket('', 'answer', 'F1', 'A table of each agent.').ok);
  assert.match(bucket('', 'list', 'asked').out, /Empty/);
  assert.ok(features('', 'check', 'D1').ok);
});

test('a right product reaches an idea that is built already, and nothing else does', (t) => {
  const { dir, bucket } = copy(t);
  const line = (o) => JSON.stringify({ id: 'F1', at: '2026-01-01T00:00:00.000Z', ...o }) + '\n';
  writeFileSync(path.join(dir, 'product/bucket.jsonl'), line({ kind: 'bug', product: 'desktop, harness', source: 'x', priority: 3, status: 'new', title: 'Esc', time: '2026-01-01T00:00:00.000Z' }));
  writeFileSync(path.join(dir, 'product/bucket-builder.jsonl'), line({ status: 'built', at: '2026-01-02T00:00:00.000Z' }));
  writeFileSync(path.join(dir, 'product/bucket-ideator.jsonl'), line({ product: 'desktop', title: 'Too late', at: '2026-01-03T00:00:00.000Z' }));
  assert.match(bucket('', 'list', 'built').out, /\| desktop \|.*Esc/);
});
