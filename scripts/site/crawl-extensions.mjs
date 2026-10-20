#!/usr/bin/env node
// The extension gallery's nightly crawl (harness decision 0065 §1).
//
//   node scripts/site/crawl-extensions.mjs [--out landing/extensions/extensions.json]
//        [--index https://orrery.kouji.dev/registry/index.toml] [--fixtures <dir>]
//
// Listed: every npm package and crate with the keyword `orrery-extension` and
// an `orrery.toml` at the package root that passes the manifest schema. A
// package that fails is skipped and the reason logged; the crawl goes on.
// Verified: the package's version is pinned by the signed index.
//
// `--fixtures <dir>` reads everything from disk instead of the network:
//   npm-search.json, crates-search.json, index.toml,
//   packages/npm/<name>/orrery.toml, packages/crates/<name>/orrery.toml
// No dependencies: Node's own fetch, zlib and a TOML subset reader.

import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

export const KEYWORD = 'orrery-extension';
export const PUBLIC_INDEX = 'https://orrery.kouji.dev/registry/index.toml';
export const REPORT_REPO = 'kouji-dev/orrery-registry';
const UA = 'orrery-extension-crawl (https://orrery.kouji.dev)';

// ---------------------------------------------------------------- TOML subset
// Tables, arrays of tables, dotted keys, strings, numbers, booleans, arrays
// and inline tables: what an orrery.toml and the index use. Anything else
// throws, and the package is skipped with that reason.

export function parseToml(text) {
  const root = {};
  let cur = root;
  const lines = text.split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    let line = stripComment(lines[i]).trim();
    if (!line) continue;
    let m;
    if ((m = line.match(/^\[\[\s*([^\]]+?)\s*\]\]$/))) {
      const keys = splitKey(m[1]);
      const parent = descend(root, keys.slice(0, -1));
      const last = keys.at(-1);
      parent[last] ??= [];
      if (!Array.isArray(parent[last])) throw new Error(`line ${i + 1}: [[${m[1]}]] is not an array`);
      cur = {};
      parent[last].push(cur);
      continue;
    }
    if ((m = line.match(/^\[\s*([^\]]+?)\s*\]$/))) {
      cur = descend(root, splitKey(m[1]));
      continue;
    }
    const eq = indexOutsideStrings(line, '=');
    if (eq < 0) throw new Error(`line ${i + 1}: expected key = value`);
    const keys = splitKey(line.slice(0, eq));
    let rest = line.slice(eq + 1).trim();
    while (depth(rest) > 0 && i + 1 < lines.length) rest += ' ' + stripComment(lines[++i]).trim();
    const target = descend(cur, keys.slice(0, -1));
    const [value, end] = parseValue(rest, 0, i + 1);
    if (rest.slice(end).trim()) throw new Error(`line ${i + 1}: unexpected \`${rest.slice(end).trim()}\``);
    target[keys.at(-1)] = value;
  }
  return root;
}

function descend(obj, keys) {
  for (const k of keys) {
    if (obj[k] === undefined) obj[k] = {};
    obj = Array.isArray(obj[k]) ? obj[k].at(-1) : obj[k];
    if (typeof obj !== 'object' || obj === null) throw new Error(`\`${k}\` is not a table`);
  }
  return obj;
}

function splitKey(raw) {
  return raw.split('.').map((k) => k.trim().replace(/^"(.*)"$/, '$1'));
}

function scan(s, visit) {
  let quote = null;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (quote) {
      if (c === '\\' && quote === '"') i++;
      else if (c === quote) quote = null;
    } else if (c === '"' || c === "'") quote = c;
    else if (visit(c, i) === false) return;
  }
}

function stripComment(line) {
  let cut = line.length;
  scan(line, (c, i) => (c === '#' ? ((cut = i), false) : true));
  return line.slice(0, cut);
}

function indexOutsideStrings(s, ch) {
  let at = -1;
  scan(s, (c, i) => (c === ch ? ((at = i), false) : true));
  return at;
}

function depth(s) {
  let d = 0;
  scan(s, (c) => {
    if (c === '[' || c === '{') d++;
    else if (c === ']' || c === '}') d--;
  });
  return d;
}

function parseValue(s, i, line) {
  const ws = () => { while (/\s/.test(s[i] ?? '')) i++; };
  ws();
  const c = s[i];
  if (c === '"') {
    if (s.startsWith('"""', i)) throw new Error(`line ${line}: multi-line strings are not read`);
    let out = '';
    for (i++; i < s.length && s[i] !== '"'; i++) {
      if (s[i] === '\\') {
        const e = s[++i];
        if (e === 'u') { out += String.fromCharCode(parseInt(s.slice(i + 1, i + 5), 16)); i += 4; }
        else out += { n: '\n', t: '\t', r: '\r', '"': '"', '\\': '\\' }[e] ?? e;
      } else out += s[i];
    }
    if (s[i] !== '"') throw new Error(`line ${line}: unterminated string`);
    return [out, i + 1];
  }
  if (c === "'") {
    const end = s.indexOf("'", i + 1);
    if (end < 0) throw new Error(`line ${line}: unterminated string`);
    return [s.slice(i + 1, end), end + 1];
  }
  if (c === '[' || c === '{') {
    const close = c === '[' ? ']' : '}';
    const out = c === '[' ? [] : {};
    i++;
    for (;;) {
      ws();
      if (s[i] === close) return [out, i + 1];
      if (c === '[') {
        const [v, next] = parseValue(s, i, line);
        out.push(v);
        i = next;
      } else {
        const eq = s.indexOf('=', i);
        if (eq < 0) throw new Error(`line ${line}: bad inline table`);
        const keys = splitKey(s.slice(i, eq));
        const [v, next] = parseValue(s, eq + 1, line);
        descend(out, keys.slice(0, -1))[keys.at(-1)] = v;
        i = next;
      }
      ws();
      if (s[i] === ',') i++;
      else if (s[i] !== close) throw new Error(`line ${line}: expected \`,\` or \`${close}\``);
    }
  }
  const m = s.slice(i).match(/^(true|false|[+-]?\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?)/);
  if (!m) throw new Error(`line ${line}: unreadable value \`${s.slice(i)}\``);
  const v = m[1] === 'true' ? true : m[1] === 'false' ? false : Number(m[1].replaceAll('_', ''));
  return [v, i + m[1].length];
}

// ---------------------------------------------------------------- manifest

const TOP = new Set(['api', 'runtime', 'extension', 'provides', 'requires', 'process', 'grants', 'listing']);
const RUNTIMES = new Set(['native', 'wasm', 'node', 'python', 'process']);
const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const EXT_ID = /^(?:mcp\.)?[a-z0-9-]+$/;

/** The manifest's shape, as `orrery-ext-api` checks it. Returns the facts the gallery shows. */
export function checkManifest(text) {
  const doc = parseToml(text);
  for (const key of Object.keys(doc)) if (!TOP.has(key)) throw new Error(`unknown table or key \`${key}\``);
  const ext = doc.extension;
  if (!ext || typeof ext !== 'object') throw new Error('no [extension] table');
  const api = ext.api ?? doc.api;
  if (api !== 'orrery-ext/1') throw new Error(`api is ${JSON.stringify(api)}, expected "orrery-ext/1"`);
  const id = ext.name ?? ext.id;
  if (typeof id !== 'string' || !EXT_ID.test(id)) throw new Error(`extension name ${JSON.stringify(id)} is not an extension id`);
  if (typeof ext.version !== 'string' || !SEMVER.test(ext.version)) throw new Error(`version ${JSON.stringify(ext.version)} is not semver`);
  const runtime = ext.runtime ?? doc.runtime ?? 'native';
  if (!RUNTIMES.has(runtime)) throw new Error(`runtime "${runtime}" is not one of ${[...RUNTIMES].join(', ')}`);
  if (runtime === 'process' && !doc.process) throw new Error('runtime "process" needs a [process] table');

  const grants = [];
  for (const [aspect, value] of Object.entries(doc.requires ?? {})) {
    if (value === true) grants.push(aspect);
    else if (Array.isArray(value) && value.every((v) => typeof v === 'string')) {
      if (value.length) grants.push(`${aspect}(${value.join(', ')})`);
    } else if (value !== false) throw new Error(`requires.${aspect} must be a boolean or a list of strings`);
  }
  for (const g of doc.grants?.client ?? []) grants.push(`client:${g}`);

  const kind = Object.entries(doc.provides ?? {})
    .filter(([, v]) => (Array.isArray(v) ? v.length > 0 : v !== undefined && v !== ''))
    .map(([k]) => k)
    .sort();

  const listing = doc.listing ?? {};
  for (const key of Object.keys(listing)) if (key !== 'image' && key !== 'homepage') throw new Error(`unknown [listing] key \`${key}\``);
  if (listing.homepage !== undefined && !String(listing.homepage).startsWith('https://')) throw new Error('[listing] homepage must be https://');
  if (listing.image !== undefined) {
    const img = String(listing.image);
    const inside = img && !/^[/\\]/.test(img) && !img.includes(':') && !img.split(/[/\\]/).includes('..');
    if (!img.startsWith('https://') && !inside) throw new Error('[listing] image must be https:// or a path inside the package');
  }
  return { id, version: ext.version, runtime, kind, grants, listing };
}

// ---------------------------------------------------------------- sources

function untar(buf, wanted) {
  for (let at = 0; at + 512 <= buf.length; ) {
    const h = buf.subarray(at, at + 512);
    if (h.every((b) => b === 0)) break;
    const str = (a, b) => h.subarray(a, b).toString('utf8').replace(/\0.*$/s, '');
    const size = parseInt(str(124, 136).trim() || '0', 8);
    let name = str(0, 100);
    const prefix = str(345, 500);
    if (str(257, 262) === 'ustar' && prefix) name = `${prefix}/${name}`;
    const rel = name.split('/').slice(1).join('/');
    if ((h[156] === 48 || h[156] === 0) && rel === wanted) return buf.subarray(at + 512, at + 512 + size).toString('utf8');
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return null;
}

function network() {
  const get = async (url, as = 'json') => {
    const res = await fetch(url, { headers: { 'user-agent': UA } });
    if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
    return as === 'json' ? res.json() : as === 'text' ? res.text() : Buffer.from(await res.arrayBuffer());
  };
  return {
    async npm() {
      const out = [];
      for (let from = 0; ; from += 250) {
        const page = await get(`https://registry.npmjs.org/-/v1/search?text=keywords:${KEYWORD}&size=250&from=${from}`);
        out.push(...page.objects);
        if (page.objects.length < 250) return out;
      }
    },
    async crates() {
      const out = [];
      for (let page = 1; ; page++) {
        const body = await get(`https://crates.io/api/v1/crates?keyword=${KEYWORD}&per_page=100&page=${page}`);
        out.push(...body.crates);
        if (body.crates.length < 100) return out;
      }
    },
    index: (url) => get(url, 'text'),
    async manifest(registry, name, version) {
      const url = registry === 'npm'
        ? (await get(`https://registry.npmjs.org/${name.replace('/', '%2F')}/${version}`)).dist.tarball
        : `https://static.crates.io/crates/${name}/${name}-${version}.crate`;
      return untar(zlib.gunzipSync(await get(url, 'buffer')), 'orrery.toml');
    },
  };
}

function fixtures(dir) {
  const read = (f) => fs.readFileSync(path.join(dir, f), 'utf8');
  return {
    npm: async () => JSON.parse(read('npm-search.json')).objects,
    crates: async () => JSON.parse(read('crates-search.json')).crates,
    index: async () => read('index.toml'),
    async manifest(registry, name) {
      const file = path.join(dir, 'packages', registry === 'npm' ? 'npm' : 'crates', name, 'orrery.toml');
      return fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : null;
    },
  };
}

// ---------------------------------------------------------------- crawl

/** Crawl, and return `{ generated, index, extensions }`. Skips are logged through `log`. */
export async function crawl({ source, index = PUBLIC_INDEX, log = console.warn, now = new Date() }) {
  const candidates = [];
  for (const o of await source.npm()) {
    const p = o.package;
    candidates.push({
      registry: 'npm', name: p.name, version: p.version, description: p.description ?? '',
      author: p.publisher?.username ?? p.author?.name ?? '', downloads: o.downloads?.monthly ?? null,
      updated: p.date ?? null,
    });
  }
  for (const c of await source.crates()) {
    candidates.push({
      registry: 'crates-io', name: c.name, version: c.max_stable_version ?? c.newest_version ?? c.max_version,
      description: c.description ?? '', author: '', downloads: c.downloads ?? null, updated: c.updated_at ?? null,
    });
  }

  let pinned = [];
  try {
    pinned = parseToml(await source.index(index)).extension ?? [];
  } catch (e) {
    log(`index ${index}: ${e.message}; nothing is marked verified`);
  }
  const verifiedAs = (registry, name, version) =>
    pinned.find((e) => e.source?.kind === registry && e.source?.name === name && e.version === version);

  const extensions = [];
  for (const c of candidates) {
    const label = `${c.registry === 'npm' ? 'npm' : 'crate'}:${c.name}@${c.version}`;
    let facts;
    try {
      const text = await source.manifest(c.registry, c.name, c.version);
      if (text == null) throw new Error('no orrery.toml at the package root');
      facts = checkManifest(text);
      if (facts.version !== c.version) throw new Error(`orrery.toml says ${facts.version}, the package is ${c.version}`);
    } catch (e) {
      log(`skipped ${label}: ${e.message}`);
      continue;
    }
    const entry = verifiedAs(c.registry, c.name, c.version);
    const spec = c.registry === 'npm' ? `npm:${c.name}` : `crate:${c.name}`;
    const report = new URL(`https://github.com/${REPORT_REPO}/issues/new`);
    report.searchParams.set('template', 'report.yml');
    report.searchParams.set('title', `Report: ${spec}@${c.version}`);
    extensions.push({
      name: facts.id,
      package: c.name,
      version: c.version,
      kind: facts.kind,
      runtime: facts.runtime,
      description: c.description,
      author: entry?.author ?? c.author,
      downloads: c.downloads,
      updated: c.updated,
      grants: facts.grants,
      source: c.registry,
      install: entry ? `orrery install ${entry.id}@${c.version}` : `orrery install ${spec}`,
      verified: Boolean(entry),
      pinned: Boolean(entry),
      ...(facts.listing.image ? { image: facts.listing.image } : {}),
      ...(facts.listing.homepage ? { homepage: facts.listing.homepage } : {}),
      report: report.toString(),
    });
  }
  extensions.sort((a, b) => Number(b.verified) - Number(a.verified) || (b.downloads ?? 0) - (a.downloads ?? 0) || a.name.localeCompare(b.name));
  return { generated: now.toISOString(), index, extensions };
}

async function main(argv) {
  const arg = (flag, fallback) => {
    const i = argv.indexOf(flag);
    return i >= 0 ? argv[i + 1] : fallback;
  };
  const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
  const out = path.resolve(arg('--out', path.join(repo, 'landing/extensions/extensions.json')));
  const dir = arg('--fixtures');
  const result = await crawl({ source: dir ? fixtures(dir) : network(), index: arg('--index', PUBLIC_INDEX) });
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, JSON.stringify(result, null, 2) + '\n');
  console.log(`${result.extensions.length} extension(s), ${result.extensions.filter((e) => e.verified).length} verified -> ${out}`);
}

export { fixtures as fixtureSource, network as networkSource };

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main(process.argv.slice(2)).catch((e) => {
    console.error(e.message);
    process.exit(1);
  });
}
