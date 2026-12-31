// Regenerates harness/clients/app/ui/sdk/file-icons.ts (the drawings, what each matches, and the matcher) from the Material Icon Theme package (MIT):
//   node scripts/dev/file-icons.mjs <folder of the unpacked material-icon-theme package>
// The set is the list below. A drawing the app's canvas cannot draw (a rotation, a clip) is refused by name.
import fs from 'node:fs';
const root = process.argv[2];
if (!root || !fs.existsSync(root + '/dist/material-icons.json')) { console.error('usage: node scripts/dev/file-icons.mjs <unpacked material-icon-theme package>'); process.exit(1); }
const m = JSON.parse(fs.readFileSync(root + '/dist/material-icons.json', 'utf8'));
const version = JSON.parse(fs.readFileSync(root + '/package.json', 'utf8')).version;
const ids = `file typescript typescript-def react_ts react javascript rust java javaclass jar python python-misc go go-mod c cpp h hpp csharp kotlin swift ruby gemfile php html css sass less stylus json yaml toml xml markdown mdx console powershell database lua dart vue svelte astro angular svg image pdf zip lock document log terraform graphql proto zig elixir haskell scala r julia perl prolog clojure erlang fsharp ocaml webassembly jupyter table test-ts test-js test-jsx nix gradle maven cmake makefile just exe dll hex font video audio tune settings tex vim assembly solidity groovy prisma http diff git docker nodejs npm pnpm yarn bun deno tsconfig vite webpack eslint prettier tailwindcss jest vitest playwright next nx turborepo editorconfig readme license changelog certificate key agent claude renovate vercel netlify shader objective-c elm nim crystal d fortran cuda coffee handlebars twig liquid nunjucks word powerpoint 3d email url todo robots nginx kubernetes helm gitlab github-actions-workflow bazel visualstudio xaml razor storybook cypress rollup esbuild babel postcss sequelize drizzle supabase firebase tauri android i18n`.split(/\s+/);

const num = (v) => +(+v).toFixed(3);
const attrs = (t) => Object.fromEntries([...t.matchAll(/([a-zA-Z:-]+)="([^"]*)"/g)].map((a) => [a[1], a[2]]));
const ellipse = (cx, cy, rx, ry) => `M${num(cx - rx)} ${num(cy)}a${num(rx)} ${num(ry)} 0 1 0 ${num(2 * rx)} 0a${num(rx)} ${num(ry)} 0 1 0 ${num(-2 * rx)} 0z`;
function rect(a) {
  const x = +a.x || 0, y = +a.y || 0, w = +a.width, h = +a.height, r = Math.min(+a.rx || +a.ry || 0, w / 2, h / 2);
  return r ? `M${num(x + r)} ${num(y)}h${num(w - 2 * r)}a${r} ${r} 0 0 1 ${r} ${r}v${num(h - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${r}h${num(2 * r - w)}a${r} ${r} 0 0 1 ${-r} ${-r}v${num(2 * r - h)}a${r} ${r} 0 0 1 ${r} ${-r}z` : `M${x} ${y}h${w}v${h}h${-w}z`;
}
/** One drawing as `box|part|part`: a part is `fill[~][@dx,dy] d` (~: even-odd). */
function convert(id, svg) {
  const box = /viewBox="([^"]+)"/.exec(svg)[1];
  const grads = {};
  for (const g of svg.matchAll(/<linearGradient([^>]*)>(.*?)<\/linearGradient>/gs)) {
    const stops = [...g[2].matchAll(/stop-color="([^"]+)"/g)].map((s) => s[1]);
    grads[attrs(g[1]).id] = stops[Math.floor((stops.length - 1) / 2)]; // a flat colour: the middle stop
  }
  const body = svg.replace(/<defs>.*?<\/defs>/gs, '').replace(/<linearGradient.*?<\/linearGradient>/gs, '');
  // The drawing's own fill holds for every part with none: `none` there is an invisible box, not a black one.
  const stack = [{ fill: attrs(/<svg([^>]*)>/.exec(svg)[1]).fill ?? '#000', dx: 0, dy: 0 }], parts = [];
  for (const t of body.matchAll(/<(\/?)([a-zA-Z]+)([^>]*?)(\/?)>/g)) {
    const [, close, tag, raw, self] = t;
    if (tag === 'svg') continue;
    if (close) { if (tag === 'g') stack.pop(); continue; }
    const a = attrs(raw), top = stack[stack.length - 1];
    let { dx, dy } = top;
    if (a.transform) {
      const tr = /^translate\(([-\d.]+)[ ,]+([-\d.]+)\)$/.exec(a.transform);
      if (!tr) throw new Error(`${id}: transform ${a.transform} is not drawn (only translate is)`);
      dx += +tr[1]; dy += +tr[2];
    }
    if (a['clip-path'] || (a.stroke && a.stroke !== 'none')) throw new Error(`${id}: a clip or a stroke is not drawn`);
    let fill = a.fill ?? top.fill;
    if (tag === 'g') { if (!self) stack.push({ fill, dx, dy }); continue; }
    const u = /^url\(#(.+)\)$/.exec(fill); if (u) fill = grads[u[1]];
    if (!fill) throw new Error(`${id}: fill ${a.fill} is unknown`);
    if (fill === 'none') continue;
    if (a['fill-opacity'] || a.opacity) fill += Math.round(255 * +(a['fill-opacity'] ?? a.opacity)).toString(16).padStart(2, '0');
    const d = tag === 'path' ? a.d : tag === 'circle' ? ellipse(+a.cx || 0, +a.cy || 0, +a.r, +a.r) : tag === 'ellipse' ? ellipse(+a.cx || 0, +a.cy || 0, +a.rx, +a.ry) : tag === 'rect' ? rect(a) : null;
    if (!d) throw new Error(`${id}: <${tag}> is not drawn`);
    if (/[|]/.test(d)) throw new Error(`${id}: a path holds the separator`);
    const even = (a['fill-rule'] ?? a['clip-rule']) === 'evenodd';
    parts.push(fill + (even ? '~' : '') + (dx || dy ? `@${num(dx)},${num(dy)}` : '') + ' ' + d.replace(/\s+/g, ' ').trim());
  }
  const sq = /^0 0 (\d+) \1$/.exec(box);
  return (sq ? sq[1] : box) + '|' + parts.join('|');
}

// The matcher and the reader, written out after the data (one module: the app hands a view one file).
const LOGIC = String.raw`let maps: [Map<string, string>, Map<string, string>] | null = null;
const unpack = (packed: string) => {
  const m = new Map<string, string>();
  for (const group of packed.split(";")) {
    const at = group.indexOf("=");
    for (const key of group.slice(at + 1).split(",")) m.set(key, group.slice(0, at));
  }
  return m;
};

/**
 * The icon for a file's name or path: the whole name first ('Cargo.toml', 'Dockerfile'), then each extension from
 * the longest ('a.test.ts': 'test.ts', then 'ts'), else 'file'. A rename's 'old → new' takes the new name.
 */
export function fileIconId(path: string): string {
  maps ??= [unpack(NAMES), unpack(EXTS)];
  // A row with no label yet (a Rust view's tree draws before its data): the plain file.
  if (typeof path !== "string") return "file";
  const to = path.lastIndexOf(" → ");
  const name = path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"), to < 0 ? -1 : to + 2) + 1).trim().toLowerCase();
  let id = maps[0].get(name);
  for (let dot = name.indexOf("."); !id && dot >= 0; dot = name.indexOf(".", dot + 1)) id = maps[1].get(name.slice(dot + 1));
  return id ?? "file";
}

export interface Drawing {
  /** The drawing's box: x, y, width, height. */
  box: [number, number, number, number];
  parts: { fill: string; d: string; evenodd: boolean; dx: number; dy: number }[];
}

const parsed = new Map<string, Drawing>();
/** An icon's drawing, read from its packed line the first time it is drawn. An unknown id is the plain file. */
export function fileIconDrawing(id: string): Drawing {
  let d = parsed.get(id);
  if (d) return d;
  const [box, ...parts] = (DRAWINGS[id] ?? DRAWINGS.file).split("|");
  const b = box.split(" ").map(Number);
  d = {
    box: b.length === 1 ? [0, 0, b[0], b[0]] : (b as Drawing["box"]),
    parts: parts.map((p) => {
      const sp = p.indexOf(" ");
      const [, fill, even, dx, dy] = /^([^~@]+)(~?)(?:@([-\d.]+),([-\d.]+))?$/.exec(p.slice(0, sp))!;
      return { fill, d: p.slice(sp + 1), evenodd: even === "~", dx: +(dx ?? 0), dy: +(dy ?? 0) };
    }),
  };
  parsed.set(id, d);
  return d;
}

/** Every icon id, and what each matches (the mockups' sheet and the test). */
export const fileIconIds = (): string[] => Object.keys(DRAWINGS);
export const fileIconMatches = (): [names: string, exts: string] => [NAMES, EXTS];
`;

const icons = {};
for (const id of ids) icons[id] = convert(id, fs.readFileSync(`${root}/icons/${id}.svg`, 'utf8'));
const group = (map) => { const g = {}; for (const [k, v] of Object.entries(map)) if (icons[v] && !/[,;=]/.test(k)) (g[v] ??= []).push(k.toLowerCase()); return g; };
const names = group(m.fileNames), exts = group(m.fileExtensions);
// The set maps the main languages by VS Code's language id, not by extension: said here.
const more = { typescript: 'ts cts mts', javascript: 'js cjs mjs', rust: 'rs', java: 'java', python: 'py pyi pyw', go: 'go', c: 'c', cpp: 'cpp cc cxx', h: 'h', hpp: 'hpp hh hxx', csharp: 'cs', kotlin: 'kt kts', swift: 'swift', ruby: 'rb', php: 'php', html: 'html htm', css: 'css', sass: 'scss sass', less: 'less', json: 'json jsonc json5', yaml: 'yaml yml', toml: 'toml', xml: 'xml', markdown: 'md markdown', console: 'sh bash zsh fish bat cmd', powershell: 'ps1 psm1', database: 'sql', lua: 'lua', dart: 'dart', document: 'txt', tune: 'env', lock: 'lock', perl: 'pl pm', 'objective-c': 'm mm', react: 'jsx', react_ts: 'tsx', docker: 'dockerfile', diff: 'diff patch', log: 'log', settings: 'ini conf cfg' };
for (const [id, list] of Object.entries(more)) for (const e of list.split(' ')) if (!m.fileExtensions[e] || m.fileExtensions[e] === id) (exts[id] ??= []).includes(e) || exts[id].push(e);
const moreNames = { rust: 'cargo.toml cargo.lock', tune: '.env .env.local .env.example', claude: 'claude.md', settings: 'orrery.toml config.toml config-ade.toml', gradle: 'build.gradle settings.gradle' };
for (const [id, list] of Object.entries(moreNames)) for (const n of list.split(' ')) if (!m.fileNames[n]) (names[id] ??= []).includes(n) || names[id].push(n);
const pack = (g) => Object.entries(g).map(([id, l]) => id + '=' + [...new Set(l)].join(',')).join(';');
const out = `// A file's icon by its name (the desktop's Files and Changes rows). Generated by scripts/dev/file-icons.mjs from Material Icon Theme ${version} (MIT,
// https://github.com/material-extensions/vscode-material-icon-theme): do not edit by hand.
// The matcher at the end is that script's too. Nothing here runs a pattern: two Maps, built at the first lookup.
//
// Limits: by name only, never by content (a script with no extension is the plain file); no globs
// (Dockerfile.dev is not dockerfile); a gradient in the set is one flat colour; a drawing with a rotation, a clip
// or a stroke is refused by the script (pug and jenkins are left out for it).
//
// ${ids.length} drawings, each \`box|part|part\` (a part: \`fill[~][@dx,dy] path\`), and what each one matches.

const DRAWINGS: Record<string, string> = ${JSON.stringify(icons, null, 0).replace(/","/g, '",\n"').replace(/^\{/, '{\n').replace(/\}$/, '\n}')};

/** \`icon=name,name;icon=…\`: whole file names, lowercase. */
const NAMES = ${JSON.stringify(pack(names))};

/** \`icon=ext,ext;icon=…\`: extensions with no leading dot, lowercase; \`test.ts\` is one. */
const EXTS = ${JSON.stringify(pack(exts))};

` + LOGIC;
fs.writeFileSync('harness/clients/app/ui/sdk/file-icons.ts', out);
const n = (g) => Object.values(g).reduce((t, l) => t + l.length, 0);
console.log(`${ids.length} drawings, ${n(names)} names, ${n(exts)} extensions, ${(out.length / 1024).toFixed(0)} KB`);
