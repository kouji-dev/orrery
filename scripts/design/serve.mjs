// `pnpm design`: serve design/ so its .dc.html artboards render and link to
// each other exactly as on the Design canvas (support.js is the canvas
// runtime). Open http://localhost:4400/ for the index of every artboard.
//
//     pnpm design            # port 4400
//     pnpm design -- 4500    # another port
import { createServer } from 'node:http';
import { readFile, readdir } from 'node:fs/promises';
import { extname, join, normalize, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../../design/', import.meta.url));
const PORT = Number(process.argv[2] ?? process.env.PORT ?? 4400);
const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png',
  '.jpg': 'image/jpeg', '.webp': 'image/webp', '.woff2': 'font/woff2', '.md': 'text/markdown; charset=utf-8',
};

// The index: every artboard of canvas.json, grouped by its canvas page, linked.
async function index() {
  const canvas = JSON.parse(await readFile(join(ROOT, 'canvas.json'), 'utf8'));
  const names = Object.fromEntries((canvas.pages ?? []).map((p) => [p.id, p.name]));
  const byPage = {};
  for (const [file, b] of Object.entries(canvas.boards)) (byPage[b.page ?? ''] ??= []).push([file, b.title ?? file]);
  // An app's boards live in its folder (genui/index.dc.html): match canvas.json's keys, which use forward slashes.
  const files = new Set((await readdir(ROOT, { recursive: true })).filter((f) => f.endsWith('.dc.html')).map((f) => f.split(sep).join('/')));
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
  const sections = Object.entries(byPage).map(([page, boards]) =>
    `<h2>${esc(names[page] ?? page)}</h2><ul>${boards.filter(([f]) => files.has(f)).map(([f, t]) => `<li><a href="${esc(f)}">${esc(t)}</a></li>`).join('')}</ul>`).join('');
  return `<!doctype html><meta charset="utf-8"><title>Orrery designs</title><style>body{font:14px system-ui;margin:32px;background:#0e0f12;color:#e8ebf2}a{color:#c39afc}h2{font-size:15px;margin-top:28px;color:#aab2c5}</style><h1>${esc(canvas.title ?? 'Designs')}</h1>${sections}`;
}

createServer(async (req, res) => {
  try {
    const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
    if (path === '/') {
      res.writeHead(200, { 'content-type': TYPES['.html'] });
      return res.end(await index());
    }
    const file = normalize(join(ROOT, path));
    if (!file.startsWith(ROOT.endsWith(sep) ? ROOT : ROOT + sep)) throw Object.assign(new Error('outside design/'), { code: 'ENOENT' });
    const body = await readFile(file);
    res.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream', 'cache-control': 'no-store' });
    res.end(body);
  } catch (e) {
    res.writeHead(e.code === 'ENOENT' || e.code === 'EISDIR' ? 404 : 500, { 'content-type': 'text/plain' });
    res.end(e.code === 'ENOENT' ? 'not found' : String(e));
  }
}).listen(PORT, () => console.log(`designs: http://localhost:${PORT}/`));
