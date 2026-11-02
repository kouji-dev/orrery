// The list's CI (decisions 0097 and 0104 §5, §7, plan 46 step 6): scan every entry's
// source and fail when it holds no validly named zip and no `orrery.toml` in its code,
// or when the extension is hidden.
//
//   GITHUB_TOKEN=... node check-list.mjs [extensions.json]
//
// Copied to `kouji-dev/orrery-releases` (.github/list-ci/) with check-list.yml; it has
// no imports but Node's, so it runs there as is.
//
// Limits:
// - Only GitHub sources are scanned (`github:owner/repo[#id][@version]`, a GitHub URL).
//   An `npm:` or `crate:` source is skipped with a note: its registry is the check.
// - The newest 100 releases and the default branch's tree (truncated trees are refused).
// - "Hidden" is read from `orrery.toml` in the code; a zip-only repository's manifest
//   is inside the zip, which this never downloads.
// - Unauthenticated, GitHub allows 60 requests an hour: an entry costs two requests per
//   repository, plus one per `orrery.toml`. Set GITHUB_TOKEN.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

// The same rules as `orrery-registry` zipname.rs: <id>-<version>[-<target>]-<lang>.zip.
const ARCHES = ['x86_64', 'aarch64', 'i586', 'i686', 'arm', 'thumb', 'riscv', 'wasm', 'powerpc', 's390x', 'loongarch', 'mips', 'sparc'];
const NUM = '(?:0|[1-9]\\d*)';
const CORE = new RegExp(`^${NUM}\\.${NUM}\\.${NUM}(?:\\+[0-9A-Za-z.]+)?$`);
const SEMVER = new RegExp(`^${NUM}\\.${NUM}\\.${NUM}(?:-[0-9A-Za-z.]+)?(?:\\+[0-9A-Za-z.]+)?$`);
const word = (s) => /^[a-z0-9_]+$/.test(s);
const arch = (s) => ARCHES.some((a) => s.startsWith(a));

/** @returns {{id: string, version: string, target: string|null, lang: string}|null} */
export function parseZipName(name) {
  if (!name.endsWith('.zip')) return null;
  const stem = name.slice(0, -4);
  const cut = stem.lastIndexOf('-');
  if (cut < 0) return null;
  const rest = stem.slice(0, cut);
  const lang = stem.slice(cut + 1);
  if (!word(lang)) return null;
  const segments = rest.split('-');
  const at = segments.findIndex((s) => CORE.test(s));
  if (at < 1 || !segments.slice(0, at).every(word)) return null;
  let version = segments[at];
  let after = segments.slice(at + 1);
  if (after.length && !arch(after[0])) {
    version = `${version}-${after[0]}`;
    after = after.slice(1);
  }
  if (!SEMVER.test(version)) return null;
  if (after.length && !(after.length >= 2 && arch(after[0]) && after.every(word))) return null;
  return { id: segments.slice(0, at).join('-'), version, target: after.length ? after.join('-') : null, lang };
}

/** `github:owner/repo[#id][@version]` or a GitHub URL; null for any other source. */
export function parseSource(source) {
  const m = /^github:([\w.-]+)\/([\w.-]+?)(?:#([\w-]+))?(?:@(\S+))?$/.exec(source)
    ?? /^https:\/\/github\.com\/([\w.-]+)\/([\w.-]+?)(?:\.git)?(?:\/)?(?:#(\S+))?$/.exec(source);
  return m ? { owner: m[1], repo: m[2], id: m[3], version: m[4] } : null;
}

const idOf = (toml) => /^\s*(?:id|name)\s*=\s*"([^"]+)"/m.exec(toml)?.[1];
const hiddenIn = (toml) => /^\s*hidden\s*=\s*true\b/m.test(toml);

/**
 * Problems with one entry (empty: it is fine) and notes.
 * @param gh `{ releases(owner, repo), tree(owner, repo), raw(owner, repo, path) }`
 */
export async function checkEntry(entry, gh) {
  const src = parseSource(entry.source ?? '');
  if (!src) return { problems: [], notes: [`${entry.id}: ${entry.source} is not a GitHub source; not scanned`] };
  const want = src.id ?? entry.id;
  const { owner, repo } = src;
  const slug = `${owner}/${repo}`;

  const releases = await gh.releases(owner, repo);
  const zips = releases
    .flatMap((r) => (r.assets ?? []).map((a) => parseZipName(a.name)))
    .filter((z) => z && z.id === want);

  const paths = (await gh.tree(owner, repo)).filter((p) => p === 'orrery.toml' || p.endsWith('/orrery.toml'));
  const manifests = [];
  for (const path of paths) {
    const text = await gh.raw(owner, repo, path);
    if (idOf(text) === want) manifests.push({ path, text });
  }

  const problems = [];
  const notes = [];
  if (!zips.length && !manifests.length) {
    problems.push(
      `${entry.id}: ${slug} has no zip named ${want}-<version>[-<target>]-<lang>.zip in its releases and no orrery.toml for \`${want}\` in its code. ` +
        'Release a zip (docs-site/extend/publish.md) or push the orrery.toml, then update the pull request.',
    );
  }
  for (const m of manifests) {
    if (hiddenIn(m.text)) problems.push(`${entry.id}: ${slug}/${m.path} says hidden = true; a hidden extension is never listed. Remove the entry.`);
  }
  if (zips.length && entry.version && !zips.some((z) => z.version === entry.version) && !manifests.length) {
    notes.push(`${entry.id}: version ${entry.version} has no zip in ${slug}; released: ${[...new Set(zips.map((z) => z.version))].join(', ')}`);
  }
  return { problems, notes };
}

function github(token) {
  const headers = { 'User-Agent': 'orrery-list-ci', 'X-GitHub-Api-Version': '2022-11-28', ...(token ? { Authorization: `Bearer ${token}` } : {}) };
  const memo = new Map();
  const get = async (url, accept = 'application/vnd.github+json') => {
    const key = `${accept} ${url}`;
    if (!memo.has(key)) {
      memo.set(
        key,
        (async () => {
          const res = await fetch(`https://api.github.com${url}`, { headers: { ...headers, Accept: accept } });
          if (res.status === 403 || res.status === 429) {
            throw new Error(`GitHub refused ${url} (${res.status}, rate limit?). Set GITHUB_TOKEN.`);
          }
          if (!res.ok) throw new Error(`GitHub answered ${res.status} for ${url}: does the repository exist and is it public?`);
          return accept.includes('raw') ? res.text() : res.json();
        })(),
      );
    }
    return memo.get(key);
  };
  return {
    releases: (o, r) => get(`/repos/${o}/${r}/releases?per_page=100`),
    tree: async (o, r) => {
      const t = await get(`/repos/${o}/${r}/git/trees/HEAD?recursive=1`);
      if (t.truncated) throw new Error(`${o}/${r}'s tree is too large to list in one request; put the extension's orrery.toml in a release instead`);
      return t.tree.filter((n) => n.type === 'blob').map((n) => n.path);
    },
    raw: (o, r, path) => get(`/repos/${o}/${r}/contents/${path}`, 'application/vnd.github.raw'),
  };
}

// The list's text conventions: the same rules as orrery_ext_api::manifest::listing_problems
// (CLAUDE.md, "Extension names and descriptions"). Keep the two in step.
export function textProblems(title = '', description = '') {
  const out = [];
  const t = title.trim();
  const d = description.trim();
  const len = (x) => [...x].length;
  if (len(t) < 2 || len(t) > 32) out.push(`title \`${t}\`: 2 to 32 characters`);
  if (t.endsWith('.')) out.push(`title \`${t}\`: no full stop at the end`);
  if (len(d) < 20 || len(d) > 140) out.push(`description: 20 to 140 characters, this one has ${len(d)}`);
  if (!/^[\p{Lu}0-9]/u.test(d)) out.push('description: start with a capital letter or a digit');
  if (!d.endsWith('.')) out.push('description: end with a full stop');
  if (d.replace(/\.+$/, '').includes('. ')) out.push('description: one sentence');
  if (/\b(decision|plan)\s+\d+/i.test(d)) out.push('description: no decision or plan numbers; say what it does');
  if (d.includes('`') || d.includes('](')) out.push('description: plain text, no code or Markdown');
  if (d.split(/\s+/).some((w) => (w.match(/\//g) ?? []).length >= 2)) out.push('description: no file paths');
  if (/as an orrery|as a first-party extension/i.test(d)) out.push('description: drop the "as an Orrery …" filler');
  return out;
}

export async function checkList(list, gh) {
  const problems = [];
  const notes = [];
  for (const entry of list.extensions ?? []) {
    for (const p of textProblems(entry.name, entry.description)) problems.push(`${entry.id}: ${p}`);
    try {
      const r = await checkEntry(entry, gh);
      problems.push(...r.problems);
      notes.push(...r.notes);
    } catch (e) {
      problems.push(`${entry.id}: ${e.message}`);
    }
  }
  return { problems, notes };
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const list = JSON.parse(readFileSync(process.argv[2] ?? 'extensions.json', 'utf8'));
  const { problems, notes } = await checkList(list, github(process.env.GITHUB_TOKEN));
  for (const n of notes) console.log(`note: ${n}`);
  for (const p of problems) console.error(`error: ${p}`);
  console.log(`check-list: ${(list.extensions ?? []).length} entries, ${problems.length} problem(s)`);
  process.exit(problems.length ? 1 : 0);
}
