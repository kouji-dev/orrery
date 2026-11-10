// stills: a motion page shows the ADE, Cloud and the phone as their design/ boards (the mockups the apps match), not
// as UI drawn again in the page. Each still opens a board headless at 2x, clicks a button if asked (the prototypes
// answer: `Allow once` gives the allowed state), replaces text, hides parts, measures the boxes the page asked for,
// and shoots <id>.png. The page gets each board's size and boxes as window.STILLS, to move parts of a shot.
import fs from 'node:fs';
import path from 'node:path';
import { REPO } from '../paths.mjs';
import { serve } from './app.mjs';

export const DESIGN = path.join(REPO, 'design');
export const STILL_SCALE = 2;

/** A board's own size, from its canvas preview (`"$preview":{"width":390,"height":844}`); 1440x908 without one. */
export function boardSize(html) {
  const m = /"\$preview":\{"width":(\d+),"height":(\d+)\}/.exec(html);
  return m ? { w: Number(m[1]), h: Number(m[2]) } : { w: 1440, h: 908 };
}

// Runs in the page: every text node, shadow roots included, with each key replaced by its value in one pass.
function rename(map) {
  const keys = Object.keys(map).sort((a, b) => b.length - a.length);
  const re = new RegExp(keys.map((k) => k.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|'), 'g');
  const walk = (root) => {
    const it = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let n = it.nextNode(); n; n = it.nextNode()) {
      const t = n.textContent.replace(re, (m) => map[m]);
      if (t !== n.textContent) n.textContent = t;
    }
    for (const e of root.querySelectorAll('*')) if (e.shadowRoot) walk(e.shadowRoot);
  };
  walk(document.body);
}

/**
 * Shoot each still into `dir` as <id>.png.
 * @returns {Promise<Record<string, { w: number, h: number, find: Record<string, number[][]> }>>} board pixels
 */
export async function shootStills(stills, dir, log = () => {}) {
  const { chromium } = await import('@playwright/test');
  fs.mkdirSync(dir, { recursive: true });
  const site = await serve(DESIGN);
  const browser = await chromium.launch();
  const out = {};
  try {
    for (const s of stills) {
      const { w, h } = boardSize(fs.readFileSync(path.join(DESIGN, `${s.board}.dc.html`), 'utf8'));
      const page = await browser.newPage({ viewport: { width: w, height: h }, deviceScaleFactor: STILL_SCALE });
      await page.goto(`${site.base}/${s.board}.dc.html`, { waitUntil: 'networkidle' });
      await page.waitForTimeout(1500); // the canvas runtime draws the board after the load
      if (s.click) {
        await page.getByRole('button', { name: s.click }).first().click();
        await page.waitForTimeout(1200);
      }
      if (s.text) await page.evaluate(rename, s.text);
      for (const sel of s.hide ?? []) for (const el of await page.locator(sel).all()) await el.evaluate((e) => { e.style.visibility = 'hidden'; });
      const find = {};
      for (const [name, sel] of Object.entries(s.find ?? {})) {
        find[name] = [];
        for (const el of await page.locator(sel).all()) {
          const b = await el.boundingBox();
          if (b) find[name].push([b.x, b.y, b.width, b.height].map(Math.round));
        }
        if (!find[name].length) throw new Error(`stills: ${s.id}: nothing on ${s.board} matches find.${name} (${sel}); open the board with pnpm design and check the selector`);
      }
      await page.screenshot({ path: path.join(dir, `${s.id}.png`) });
      await page.close();
      out[s.id] = { w, h, find };
      log(`  still ${s.id}: ${s.board}${s.click ? `, after ${s.click}` : ''}`);
    }
  } finally {
    await browser.close();
    site.close();
  }
  return out;
}
