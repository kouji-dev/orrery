// Checks the /next/ draft landing: every link resolves, no console errors, no horizontal scroll
// at 360 px, both themes and the toggle work, every image loads and stays under 300 KB.
//
//   cd landing && node next/check.mjs            # internal links, anchors, page health
//   cd landing && node next/check.mjs --online   # also requests every external link
//
// Serves landing/ on a free loopback port, so /next/ resolves "../install.sh" the way the live
// site does. Playwright comes from the ADE's dev dependencies (as design/tools/landing/bake.mjs).
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const site = here; // this script lives in landing/, next to next/ (kept out of the published folder)
const repo = path.resolve(site, '..');
const online = process.argv.includes('--online');
const { chromium } = createRequire(path.join(repo, 'ade', 'package.json'))('@playwright/test');

// The hosted cloud's domain is not settled (decisions log entry 143): its links are checked
// only for shape until it is.
const PENDING = ['https://cloud.orrery.kouji.dev/'];
const MAX_IMG = 300 * 1024;

const TYPES = { '.html': 'text/html', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.js': 'text/javascript', '.sh': 'text/plain', '.ps1': 'text/plain', '.txt': 'text/plain', '.xml': 'application/xml' };
const server = http.createServer((req, res) => {
  let p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p.endsWith('/')) p += 'index.html';
  const file = path.join(site, p);
  if (!file.startsWith(site) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); return res.end('not found'); }
  res.writeHead(200, { 'content-type': TYPES[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const origin = `http://127.0.0.1:${server.address().port}`;

const failures = [];
const fail = (where, msg) => failures.push(`${where}: ${msg}`);

for (const f of fs.readdirSync(path.join(here, 'next', 'img'))) {
  const size = fs.statSync(path.join(here, 'next', 'img', f)).size;
  if (size > MAX_IMG) fail('img', `${f} is ${(size / 1024).toFixed(0)} KB (max 300)`);
}

const browser = await chromium.launch();
let links = [];
for (const width of [360, 1440]) {
  for (const scheme of ['light', 'dark']) {
    const where = `${width}px ${scheme}`;
    const ctx = await browser.newContext({ viewport: { width, height: 900 }, colorScheme: scheme });
    // No external requests from the page itself: it must need nothing off-site to render.
    await ctx.route((u) => !u.href.startsWith(origin) && !u.href.startsWith('data:'), (r) => { fail(where, `external request ${r.request().url()}`); r.abort(); });
    const page = await ctx.newPage();
    page.on('console', (m) => { if (m.type() === 'error' || m.type() === 'warning') fail(where, `console ${m.type()}: ${m.text()}`); });
    page.on('pageerror', (e) => fail(where, `page error: ${e.message}`));
    page.on('response', (r) => { if (r.status() >= 400) fail(where, `${r.status()} ${r.url()}`); });
    await page.goto(`${origin}/next/`, { waitUntil: 'load' });

    // Bring every visible (this theme's) lazy image into view, then check each decoded.
    await page.evaluate(async () => {
      for (const img of [...document.images].filter((i) => i.offsetParent)) { img.scrollIntoView(); await img.decode().catch(() => {}); }
      window.scrollTo(0, 0);
    });
    await page.waitForLoadState('networkidle');
    const broken = await page.evaluate(() => [...document.images].filter((i) => i.offsetParent && !(i.complete && i.naturalWidth > 0)).map((i) => i.getAttribute('src')));
    for (const b of broken) fail(where, `image did not load: ${b}`);

    const theme = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const expected = scheme === 'dark' ? 'rgb(18, 19, 21)' : 'rgb(222, 222, 222)';
    if (theme !== expected) fail(where, `body background ${theme}, expected ${expected}`);

    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    if (overflow > 0) fail(where, `page scrolls sideways by ${overflow}px`);

    // The toggle flips the theme and the screenshot shown with it.
    const before = await page.evaluate(() => [...document.querySelectorAll('#ade .frame img')].find((i) => i.offsetParent)?.getAttribute('src'));
    await page.click('#themeBtn');
    const after = await page.evaluate(() => ({ t: document.documentElement.dataset.theme, src: [...document.querySelectorAll('#ade .frame img')].find((i) => i.offsetParent)?.getAttribute('src'), bg: getComputedStyle(document.body).backgroundColor }));
    if (after.t !== (scheme === 'dark' ? 'paper' : 'graphite')) fail(where, `toggle set data-theme=${after.t}`);
    if (after.src === before) fail(where, `toggle left the screenshot at ${before}`);
    if (after.bg === theme) fail(where, 'toggle did not change the background');

    // Anchors point at ids that exist; collect every other link once.
    const found = await page.evaluate(() => [...document.querySelectorAll('a[href]')].map((a) => ({ href: a.getAttribute('href'), abs: a.href, ok: !a.getAttribute('href').startsWith('#') || a.getAttribute('href') === '#' || !!document.getElementById(a.getAttribute('href').slice(1)) })));
    for (const l of found) if (!l.ok) fail(where, `anchor ${l.href} has no target`);
    if (!links.length) links = [...new Map(found.filter((l) => !l.href.startsWith('#')).map((l) => [l.abs, l])).values()];
    await ctx.close();
  }
}
await browser.close();

let skipped = 0;
for (const l of links) {
  if (l.abs.startsWith(origin)) {
    const r = await fetch(l.abs);
    if (!r.ok) fail('link', `${l.href} → ${r.status}`);
  } else if (PENDING.some((p) => l.abs.startsWith(p))) {
    skipped++;
  } else if (online) {
    const r = await fetch(l.abs, { method: 'GET', redirect: 'follow' }).catch((e) => ({ ok: false, status: e.message }));
    if (!r.ok) fail('link', `${l.abs} → ${r.status}`);
  } else skipped++;
}
server.close();

console.log(`${links.length} links (${links.length - skipped} requested, ${skipped} external not requested${online ? '; pending domain only' : '; pass --online'}), 4 runs (360/1440 × light/dark)`);
if (failures.length) { console.error(`FAIL\n  ${failures.join('\n  ')}`); process.exit(1); }
console.log('OK');
