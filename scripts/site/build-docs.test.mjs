// node --test scripts/site/build-docs.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build, SECTIONS, staleClips } from './build-docs.mjs';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const src = path.join(repo, 'docs-site');
const tmp = (name) => fs.mkdtempSync(path.join(os.tmpdir(), `orrery-docs-${name}-`));
const sources = SECTIONS.flatMap((s) =>
  fs.existsSync(path.join(src, s.slug)) ? fs.readdirSync(path.join(src, s.slug)).filter((f) => f.endsWith('.md')).map((f) => `${s.slug}/${f}`) : []);

test('every page renders, every internal link resolves, search has every page', () => {
  const out = tmp('ok');
  const pages = build({ src, out });
  assert.equal(pages.length, sources.length);
  assert.ok(sources.length >= 28, `expected the full doc set, found ${sources.length}`);

  for (const rel of sources) {
    const file = path.join(out, rel.replace(/\.md$/, ''), 'index.html');
    assert.ok(fs.existsSync(file), `${rel} rendered`);
  }
  assert.ok(fs.existsSync(path.join(out, 'index.html')));

  const html = (url) => fs.readFileSync(path.join(out, url.replace(/^\/docs\//, ''), 'index.html'), 'utf8');
  for (const page of [{ url: '/docs/' }, ...pages]) {
    const body = html(page.url);
    // The source path stands in for an edit link: the private repository is not linked (build-docs.mjs REPO_URL).
    assert.match(body, /<span>docs-site\/[a-z-]+\/[a-z0-9-]+\.md<\/span>|<h1[^>]*>Orrery docs<\/h1>/);
    for (const [, href] of body.matchAll(/href="(\/docs\/[^"]*)"/g)) {
      if (href === '/docs/docs.css') continue;
      const [url, anchor] = href.split('#');
      const target = path.join(out, url.replace(/^\/docs\//, ''), 'index.html');
      assert.ok(fs.existsSync(target), `${page.url} links to ${href}`);
      if (anchor) assert.match(fs.readFileSync(target, 'utf8'), new RegExp(`id="${anchor}"`), `${page.url} -> ${href}`);
    }
    assert.doesNotMatch(body, /href="(?!https?:)[^"]*\.md(#[^"]*)?"/,`${page.url} keeps no raw .md link`);
  }

  const search = JSON.parse(fs.readFileSync(path.join(out, 'search.json'), 'utf8'));
  assert.deepEqual(search.map((e) => e.url).sort(), pages.map((p) => p.url).sort());
  for (const e of search) assert.ok(e.title && e.section && e.text && Array.isArray(e.headings), e.url);
});

test('the page follows the Landing-02 layout: site bar, docs nav, article, index, pager', () => {
  const dir = tmp('layout');
  fs.mkdirSync(path.join(dir, 'start'));
  fs.writeFileSync(path.join(dir, 'start', 'a.md'), '---\ntitle: A\nsection: Start\norder: 1\n---\n\n# A\n\n## One\n\n| k | v |\n|---|---|\n| x | y |\n');
  fs.writeFileSync(path.join(dir, 'start', 'b.md'), '---\ntitle: B\nsection: Start\norder: 2\n---\n\n# B\n');
  const out = tmp('layout-out');
  build({ src: dir, out });
  const a = fs.readFileSync(path.join(out, 'start', 'a', 'index.html'), 'utf8');
  assert.match(a, /<orr-site-nav page="docs">[\s\S]*href="\/harness\.html"/, 'the site bar links the harness page');
  assert.match(a, /<a href="\/docs\/start\/a\/" class="on" aria-current="page">A<\/a>/, 'the sidebar marks the page');
  assert.match(a, /<aside class="toc"[\s\S]*href="#one"/, 'the index lists the headings');
  assert.match(a, /<div class="tbl"><table class="o-table">/, 'tables get the docs table');
  assert.match(a, /<a class="nx" rel="next" href="\/docs\/start\/b\/">/, 'the pager points on');
  assert.match(a, /class="crumb"[\s\S]*class="dmeta"/, 'crumb and source path');
  assert.ok(fs.existsSync(path.join(repo, 'landing', 'docs', 'docs.js')));
});

test('code blocks are escaped', () => {
  const dir = tmp('code');
  fs.mkdirSync(path.join(dir, 'start'));
  fs.writeFileSync(path.join(dir, 'start', 'a.md'), '---\ntitle: A\nsection: Start\norder: 1\n---\n\n# A\n\n```html\n<script>x()</script>\n```\n');
  const out = tmp('code-out');
  build({ src: dir, out });
  const body = fs.readFileSync(path.join(out, 'start', 'a', 'index.html'), 'utf8');
  assert.match(body, /&lt;script&gt;x\(\)&lt;\/script&gt;/);
  assert.doesNotMatch(body, /<script>x\(\)/);
});

function brokenSite(md, dirName = 'start') {
  const dir = tmp('broken');
  fs.mkdirSync(path.join(dir, 'start'));
  fs.writeFileSync(path.join(dir, 'start', 'a.md'), '---\ntitle: A\nsection: Start\norder: 1\n---\n\n# A\n\n## Here\n');
  fs.mkdirSync(path.join(dir, dirName), { recursive: true });
  fs.writeFileSync(path.join(dir, dirName, 'b.md'), md);
  return dir;
}
const page = (body, section = 'Start') => `---\ntitle: B\nsection: ${section}\norder: 2\n---\n\n# B\n\n${body}\n`;

test('a `file=` code block is that file, and a file that is not there fails the build', () => {
  const out = tmp('file-out');
  build({ src: brokenSite(page('```js file=scripts/site/site-nav.mjs\n```')), out });
  const body = fs.readFileSync(path.join(out, 'start', 'b', 'index.html'), 'utf8');
  assert.match(body, /class="language-js"/);
  assert.match(body, /export const SITE_NAV_HEAD/);
  assert.throws(() => build({ src: brokenSite(page('```js file=scripts/site/gone.mjs\n```')), out: tmp('o') }), /`file=scripts\/site\/gone\.mjs` is not a file/);
  assert.throws(() => build({ src: brokenSite(page('```js file=../outside.mjs\n```')), out: tmp('o') }), /is not a file in this repository/);
});

test('a broken link fails the build and writes nothing', () => {
  const out = tmp('broken-out');
  assert.throws(() => build({ src: brokenSite(page('[gone](missing.md)')), out }), /broken link `missing\.md`/);
  assert.deepEqual(fs.readdirSync(out), []);
});

test('a broken anchor fails the build', () => {
  assert.throws(() => build({ src: brokenSite(page('[a](a.md#nowhere)')), out: tmp('o') }), /has no heading #nowhere/);
  assert.doesNotThrow(() => build({ src: brokenSite(page('[a](a.md#here)')), out: tmp('o') }));
});

test('a page missing from the sidebar fails the build', () => {
  assert.throws(() => build({ src: brokenSite(page('x'), 'misc'), out: tmp('o') }), /`misc\/` is not a sidebar section/);
  assert.throws(() => build({ src: brokenSite(page('x', 'Use')), out: tmp('o') }), /says `section: Use`/);
  assert.throws(() => build({ src: brokenSite('# no front matter'), out: tmp('o') }), /no front matter/);
});

test('a clip (an .mp4 image) becomes a muted looping video, copied with its poster', () => {
  const src = brokenSite(page('Before.\n\n![Install one](../media/clip.mp4)\n\nAfter.'));
  fs.mkdirSync(path.join(src, 'media'));
  fs.writeFileSync(path.join(src, 'media', 'clip.mp4'), 'mp4');
  fs.writeFileSync(path.join(src, 'media', 'clip.jpg'), 'jpg');
  const out = tmp('clip-out');
  build({ src, out });
  const html = fs.readFileSync(path.join(out, 'start', 'b', 'index.html'), 'utf8');
  assert.match(html, /<figure class="docs-clip"><div class="frame"><video src="\/docs\/media\/clip\.mp4" poster="\/docs\/media\/clip\.jpg" muted loop playsinline preload="none" aria-label="Install one" data-clip><\/video><\/div><figcaption>Install one<\/figcaption><\/figure>/);
  assert.doesNotMatch(html, /<p><figure/);
  assert.ok(fs.existsSync(path.join(out, 'media', 'clip.mp4')) && fs.existsSync(path.join(out, 'media', 'clip.jpg')));
});

test('a missing clip fails the build with the command that makes it', () => {
  assert.throws(() => build({ src: brokenSite(page('![x](../media/gone.mp4)')), out: tmp('o') }), /no clip docs-site\/media\/gone\.mp4; render it: pnpm videos:render gone/);
});

test('a clip whose script changed is reported stale', () => {
  const src = tmp('stale-src');
  const scripts = tmp('stale-scripts');
  fs.mkdirSync(path.join(src, 'media'));
  fs.mkdirSync(path.join(scripts, 'demos', 'clip'), { recursive: true });
  fs.writeFileSync(path.join(scripts, 'demos', 'clip', 'video.yaml'), 'kind: demo\n');
  const hash = crypto.createHash('sha256').update('kind: demo\n').digest('hex');
  fs.writeFileSync(path.join(src, 'media', 'clip.json'), JSON.stringify({ script: hash }));
  assert.deepEqual(staleClips(src, scripts), []);
  fs.writeFileSync(path.join(scripts, 'demos', 'clip', 'video.yaml'), 'kind: demo\ntitle: changed\n');
  assert.match(staleClips(src, scripts)[0], /clip: its script changed .* pnpm videos:render clip/);
  fs.writeFileSync(path.join(src, 'media', 'orphan.json'), '{}');
  assert.match(staleClips(src, scripts).join('\n'), /orphan: no videos\/scripts/);
});
