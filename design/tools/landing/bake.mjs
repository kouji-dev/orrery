// Render the landing pages headlessly and bake each into a .dc.html artboard.
// node bake.mjs <repoRoot> <outProjectDir>
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const [root, out] = process.argv.slice(2);
const require = createRequire(path.join(root, 'ade', 'package.json'));
const { chromium } = require('@playwright/test');
fs.mkdirSync(out, { recursive: true });

const PAGES = [
  { file: 'index.html', name: 'Landing-01-Home', title: 'Orrery landing — Home', w: 1440 },
  { file: 'index.html', name: 'Landing-02-Home-phone', title: 'Orrery landing — Home (phone)', w: 390 },
  { file: 'changelog.html', name: 'Landing-03-Changelog', title: 'Orrery landing — Changelog', w: 1440 },
  { file: '404.html', name: 'Landing-04-404', title: 'Orrery landing — 404', w: 1440 },
];

const browser = await chromium.launch();
const boards = [];
for (const p of PAGES) {
  const ctx = await browser.newContext({ viewport: { width: p.w, height: 900 }, deviceScaleFactor: 1 });
  // no network: the version/analytics scripts fall back to their baked state
  await ctx.route(/^https?:\/\/(?!fonts\.|raw\.githubusercontent\.com|api\.github\.com)/, (r) => r.abort());
  const page = await ctx.newPage();
  await page.goto('file:///' + path.join(root, 'landing', p.file).replace(/\\/g, '/'), { waitUntil: 'load' });
  await page.waitForTimeout(600);
  // scroll through so IntersectionObserver reveals fire, then back to top
  await page.evaluate(async () => {
    const h = document.documentElement.scrollHeight;
    for (let y = 0; y < h; y += 400) { window.scrollTo(0, y); await new Promise((r) => setTimeout(r, 40)); }
    window.scrollTo(0, 0);
    document.querySelectorAll('.reveal').forEach((el) => el.classList.add('in'));
  });
  await page.waitForTimeout(400);
  const { html, height, styles, fonts } = await page.evaluate(() => {
    // drop everything that is script-driven or off-page
    document.querySelectorAll('script, link[rel=icon], link[rel=canonical], meta').forEach((n) => n.remove());
    document.querySelectorAll('.nav-menu').forEach((n) => n.remove());
    const styles = [...document.querySelectorAll('style')].map((s) => s.textContent).join('\n');
    const fonts = [...document.querySelectorAll('link[rel=stylesheet]')].map((l) => l.href);
    document.querySelectorAll('style, link').forEach((n) => n.remove());
    // the nav is position:fixed on the real site; inside an artboard it is the first block
    const nav = document.querySelector('.nav'); if (nav) { nav.style.position = 'static'; nav.classList.add('scrolled'); }
    return { html: document.body.innerHTML, height: document.documentElement.scrollHeight, styles, fonts };
  });
  const H = Math.max(900, Math.ceil(height));
  const css = styles
    .replace(/\.nav\{position:fixed;[^}]*\}/, '.nav{position:static;border-bottom:1px solid var(--hair);}')
    .replace(/background-attachment:fixed;/g, '')
    .replace(/body::before\{content:'';position:fixed;/, "body::before{content:'';position:absolute;")
    .replace(/\.reveal\.in\{animation[^}]*\}/, '.reveal.in{animation:none;}');
  const doc = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${p.title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
${fonts.map((f) => `<link href="${f.replace(/&/g, '&amp;')}" rel="stylesheet">`).join('\n')}
<style>
body{margin:0}
${css}
</style>
</helmet>
<div style="width: ${p.w}px; min-height: ${H}px; box-sizing: border-box; position: relative; overflow: hidden; background: #07080d; color: #e8ebf2; font-family: 'Space Grotesk', 'JetBrains Mono', ui-monospace, monospace; background-image: linear-gradient(rgba(255,255,255,.02) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,.02) 1px, transparent 1px); background-size: 38px 38px">
${html}
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":${p.w},"height":${H}}}'>
class Component extends DCLogic {
renderVals() {
return {};
}
}
</script>
</body>
</html>
`;
  fs.writeFileSync(path.join(out, p.name + '.dc.html'), doc);
  boards.push({ file: p.name + '.dc.html', w: p.w, h: H, title: p.title.replace('Orrery landing — ', 'Landing · ') });
  console.log(p.name, p.w + 'x' + H, (doc.length / 1024 | 0) + 'KB');
  await ctx.close();
}
await browser.close();
fs.writeFileSync(path.join(out, 'boards.json'), JSON.stringify(boards));
