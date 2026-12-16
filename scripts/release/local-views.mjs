// The view extensions (JSX views, `runtime = "none"`), each released on its own: a release `<id>-v<version>` on
// kouji-dev/orrery-releases holding `<id>-<version>-none.zip` and its SHA256SUMS, and an entry in that repository's
// extensions.json (`github:kouji-dev/orrery-releases#<id>@<version>`), which the desktop app's extensions panel lists.
//
//   pnpm release:views build [--only id,…]           stage and zip into dist-views/: nothing public
//   pnpm release:views status                        each view: its version here, released, listed
//   pnpm release:views publish [--only id,…] [--yes]  the releases, then one commit to extensions.json
//
// Limits: JSX views only (a Rust view is refused); a published zip is never replaced: a changed view needs a new
// `[extension] version`; it never bumps, commits, tags or pushes this repository; the zip is stored, not deflated
// (the same bytes on every machine, so a second machine skips what the first published); `gh` must be logged in.
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { crc32 } from 'node:zlib';

const REPO = 'kouji-dev/orrery-releases';
const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const OUT = join(root, 'dist-views');
const USAGE = 'say one of: build [--only id,…], status, publish [--only id,…] [--yes]';

/** Folders of harness/extensions/views/ that are not released on their own, and why. */
export const EXCLUDED = {
  performance: 'ships inside the harness release as a built-in',
};
/** View extensions outside harness/extensions/views/ (the product's Changes view; not examples/changes-rs, a sample). */
export const EXTRA = ['harness/extensions/examples/changes'];

/** Command line → options. Throws on anything it does not know, with the usage. */
export function parseArgs(argv) {
  const o = { verb: null, only: null, yes: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (['build', 'status', 'publish'].includes(a) && !o.verb) o.verb = a;
    else if (a === '--only' && argv[i + 1]) o.only = argv[++i].split(',').map((s) => s.trim()).filter(Boolean);
    else if (a === '--yes') o.yes = true;
    else throw new Error(`unknown argument "${a}": ${USAGE}`);
  }
  if (!o.verb) throw new Error(USAGE);
  if (o.yes && o.verb !== 'publish') throw new Error('--yes goes with publish');
  if (o.only && o.verb === 'status') throw new Error('--only goes with build and publish');
  return o;
}

/** The view folders to release, relative to the repository: views/* minus EXCLUDED, plus EXTRA. */
export function pickFolders(viewNames) {
  return [...viewNames.filter((n) => !(n in EXCLUDED)).map((n) => `harness/extensions/views/${n}`), ...EXTRA].sort();
}

// shortcut: reads the TOML a view manifest uses (tables, "strings", [arrays], booleans, numbers); a literal 'string',
// or [[array of tables]] is refused naming the line; an inline table is kept as its text, unread. Upgrade to a TOML library when one is needed.
export function parseToml(text, file = 'orrery.toml') {
  const doc = {};
  let table = doc;
  const lines = text.split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i].trim();
    if (!line || line.startsWith('#')) continue;
    const head = /^\[([A-Za-z0-9_.-]+)\]\s*(#.*)?$/.exec(line);
    if (head) {
      table = doc;
      for (const k of head[1].split('.')) table = table[k] ??= {};
      continue;
    }
    const kv = /^([A-Za-z0-9_-]+)\s*=\s*(.*)$/.exec(line);
    if (!kv) throw new Error(`${file}:${i + 1}: this script does not read \`${line}\``);
    let [raw, open] = clean(kv[2]);
    while (open && i + 1 < lines.length) [raw, open] = clean(`${raw}\n${lines[++i]}`);
    // An inline table (an action's `input` and `returns`): nothing here reads inside one, so it stays as written.
    if (raw.startsWith('{')) {
      table[kv[1]] = raw;
      continue;
    }
    try {
      table[kv[1]] = JSON.parse(raw.replace(/,\s*\]/g, ']'));
    } catch {
      throw new Error(`${file}:${i + 1}: this script does not read the value of \`${kv[1]}\` (use "double quotes")`);
    }
  }
  return doc;
}

/** A TOML value with its comments taken out, and whether a bracket is still open. */
function clean(raw) {
  let out = '';
  let depth = 0;
  let str = false;
  for (let i = 0; i < raw.length; i++) {
    const c = raw[i];
    if (str) {
      out += c;
      if (c === '\\') out += raw[++i] ?? '';
      else if (c === '"') str = false;
    } else if (c === '#') {
      while (i < raw.length && raw[i] !== '\n') i++;
      out += '\n';
    } else {
      if (c === '"') str = true;
      if (c === '[') depth++;
      if (c === ']') depth--;
      out += c;
    }
  }
  return [out.trim(), depth > 0];
}

/** What the list rules refuse in a title and a description (orrery_ext_api::manifest::listing_problems). */
export function listingProblems(title, description) {
  const out = [];
  const t = (title ?? '').trim();
  if ([...t].length < 2 || [...t].length > 32) out.push(`title \`${t}\`: 2 to 32 characters`);
  if (t.endsWith('.')) out.push(`title \`${t}\`: no full stop at the end`);
  const d = (description ?? '').trim();
  const n = [...d].length;
  if (n < 20 || n > 140) out.push(`description: 20 to 140 characters, this one has ${n}`);
  if (!/^[\p{Lu}0-9]/u.test(d)) out.push('description: start with a capital letter or a digit');
  if (!d.endsWith('.')) out.push('description: end with a full stop');
  if (d.replace(/\.+$/, '').includes('. ')) out.push('description: one sentence');
  if (/\b(decision|plan)\s+\d+/i.test(d)) out.push('description: no decision or plan numbers; say what it does');
  if (d.includes('`') || d.includes('](')) out.push('description: plain text, no code or Markdown');
  if (d.split(/\s+/).some((w) => (w.match(/\//g) ?? []).length >= 2)) out.push('description: no file paths');
  if (/as an orrery|as a first-party extension/i.test(d)) out.push('description: drop the "as an Orrery …" filler');
  return out;
}

/** A view's manifest → what its release and list entry need. Throws naming the fix. */
export function readView(text, path) {
  const m = parseToml(text, path);
  const id = m.extension?.id;
  const version = m.extension?.version;
  if (!id || !version) throw new Error(`${path}: needs \`[extension] id\` and \`version\``);
  if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version)) throw new Error(`${path}: version \`${version}\` is not a semver (e.g. 0.1.0)`);
  if (m.runtime !== 'none') throw new Error(`${path}: runtime is \`${m.runtime}\`, not "none": only JSX views are released here`);
  const rust = Object.entries(m.surface ?? {}).find(([, s]) => s?.rust);
  if (rust) throw new Error(`${path}: \`[surface.${rust[0]}] rust\`: a Rust view is not supported yet by this script; release it with the harness`);
  const title = m.listing?.title;
  const description = m.listing?.description;
  const problems = listingProblems(title, description);
  if (problems.length) throw new Error(`${path}: the list text does not follow the rules: ${problems.join('; ')}; fix \`[listing] title\` / \`description\``);
  const capabilities = Object.entries(m.requires ?? {})
    .filter(([, v]) => v !== false && !(Array.isArray(v) && v.length === 0))
    .map(([k]) => k);
  return { id, version, title: title.trim(), description: description.trim(), capabilities };
}

const JUNK_DIRS = new Set(['node_modules', 'target', 'test', 'tests', 'dist']);
const isJunkFile = (name) => name.startsWith('.') || name.endsWith('.wasm') || name === 'package.json' || name === 'tsconfig.json';

/** What a view's zip holds, relative and sorted: orrery.toml, README.md if there, and its views/ tree without junk. */
export function stagedFiles(dir) {
  const out = ['orrery.toml'];
  if (existsSync(join(dir, 'README.md'))) out.push('README.md');
  const walk = (d) => {
    if (!existsSync(d)) return;
    for (const name of readdirSync(d)) {
      const p = join(d, name);
      if (statSync(p).isDirectory()) {
        if (!JUNK_DIRS.has(name) && !name.startsWith('.')) walk(p);
      } else if (!isJunkFile(name)) out.push(relative(dir, p).replaceAll('\\', '/'));
    }
  };
  walk(join(dir, 'views'));
  return out.sort();
}

const TEXT = /\.(toml|md|tsx?|jsx?|json|css|txt)$/;

/** A view folder → its zip bytes: every text file with LF line ends, so each machine packs the same bytes. */
export function packView(dir) {
  return zip(stagedFiles(dir).map((name) => {
    let data = readFileSync(join(dir, name));
    if (TEXT.test(name)) data = Buffer.from(data.toString('utf8').replace(/\r\n/g, '\n'));
    return { name, data };
  }));
}

/**
 * A zip of `files` ({name, data}), in the order given, stored (method 0), every time 1980-01-01 00:00 and every
 * mode 0644: the same input always gives the same bytes.
 */
export function zip(files) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const { name, data } of files) {
    const n = Buffer.from(name, 'utf8');
    const crc = crc32(data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6); // UTF-8 names
    local.writeUInt16LE(0, 8); // stored
    local.writeUInt16LE(0, 10); // 00:00
    local.writeUInt16LE(0x21, 12); // 1980-01-01
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(n.length, 26);
    local.writeUInt16LE(0, 28);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE((3 << 8) | 20, 4); // made on Unix, so the mode below is read
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(0, 10);
    central.writeUInt16LE(0, 12);
    central.writeUInt16LE(0x21, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(data.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(n.length, 28);
    central.writeUInt32LE((0o100644 << 16) >>> 0, 38);
    central.writeUInt32LE(offset, 42);
    locals.push(local, n, data);
    centrals.push(central, n);
    offset += 30 + n.length + data.length;
  }
  const cd = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(cd.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, cd, end]);
}

export const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');
export const zipName = (v) => `${v.id}-${v.version}-none.zip`;
export const tagOf = (v) => `${v.id}-v${v.version}`;

/** The hash a SHA256SUMS text gives `file`, or null. */
export function sumFor(sums, file) {
  for (const line of (sums ?? '').split(/\r?\n/)) {
    const [hash, name] = line.trim().split(/\s+/);
    if (name?.replace(/^\*/, '') === file) return hash.toLowerCase();
  }
  return null;
}

/**
 * What publish does with one view's release. `remote`: null (no release), else {sha: the published zip's hash, or
 * null when the release holds none}. A published zip is never replaced.
 */
export function releaseDecision(remote, sha, manifestPath) {
  if (!remote) return { action: 'create' };
  if (!remote.sha) return { action: 'upload' };
  if (remote.sha === sha) return { action: 'skip' };
  return { error: `is already published with other contents: bump \`[extension] version\` in ${manifestPath}` };
}

/** The extensions.json entry of a view (dates set by mergeEntries). */
export function listEntry(v) {
  return {
    id: v.id,
    name: v.title,
    description: v.description,
    author: 'kouji-dev',
    source: `github:${REPO}#${v.id}@${v.version}`,
    repository: `https://github.com/${REPO}`,
    version: v.version,
    kinds: ['ui'],
    // The panel's Workspace list (decision 0144): a view works with every agent.
    groups: ['workspace'],
    capabilities: v.capabilities,
    builtin: false,
  };
}

/** `entries` merged into `list`: ours replaced in place, new ones added at the end, everyone else untouched. */
export function mergeEntries(list, entries, today) {
  const extensions = [...(list?.extensions ?? [])];
  for (const e of entries) {
    const i = extensions.findIndex((x) => x.id === e.id);
    const was = i >= 0 ? extensions[i] : null;
    if (was && (was.builtin || was.author !== 'kouji-dev')) {
      throw new Error(`${e.id} is already listed ${was.builtin ? 'as a harness built-in' : `by ${was.author}`}: ids are unique; rename the view or delist the other`);
    }
    const entry = { ...e, added: was?.added ?? today, updated: was && was.version === e.version ? (was.updated ?? today) : today };
    if (i >= 0) extensions[i] = entry;
    else extensions.push(entry);
  }
  const merged = { ...(list ?? {}), schema: list?.schema ?? 1, extensions };
  const problems = checkList(merged);
  if (problems.length) throw new Error(`extensions.json would break orrery-releases' check: ${problems.join('; ')}`);
  return merged;
}

const REQUIRED = ['id', 'name', 'description', 'author', 'source', 'repository', 'version'];
const OPTIONAL = ['keywords', 'capabilities', 'groups', 'kinds', 'npm', 'builtin', 'added', 'updated'];
const KINDS = ['client', 'provider', 'session-store', 'tools', 'commands', 'ui', 'agents'];
const DATE = /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/;
const SOURCE = /^(npm:.+|crate:.+|crates-io:.+|github:.+\/.+|gitlab:.+\/.+|https:\/\/.+|ssh:\/\/.+|git:\/\/.+|git@.+:.+)$/;

/** orrery-releases' scripts/check_extensions.py, the rules its CI runs on the list. */
export function checkList(doc) {
  const p = [];
  if (doc.schema !== 1) p.push('`schema` must be 1');
  const extra = Object.keys(doc).filter((k) => k !== 'schema' && k !== 'extensions');
  if (extra.length) p.push(`unknown top-level keys: ${extra}`);
  if (!Array.isArray(doc.extensions)) return [...p, '`extensions` must be an array'];
  const seen = new Set();
  doc.extensions.forEach((e, i) => {
    const where = `extensions[${i}] (${e.id ?? '?'})`;
    for (const k of REQUIRED) if (typeof e[k] !== 'string' || !e[k].trim()) p.push(`${where}: \`${k}\` is required`);
    for (const k of ['keywords', 'capabilities', 'groups']) {
      if (k in e && !(Array.isArray(e[k]) && e[k].every((x) => typeof x === 'string' && x))) p.push(`${where}: \`${k}\` must be an array of strings`);
    }
    if ('kinds' in e && !(Array.isArray(e.kinds) && e.kinds.every((k) => KINDS.includes(k)))) p.push(`${where}: \`kinds\` must be of ${KINDS}`);
    if (Array.isArray(e.groups) && !e.groups.every((g) => g === 'workspace' || g === 'agent')) p.push(`${where}: \`groups\` must be of workspace, agent`);
    if ('builtin' in e && typeof e.builtin !== 'boolean') p.push(`${where}: \`builtin\` must be true or false`);
    for (const k of ['added', 'updated']) if (k in e && !DATE.test(e[k])) p.push(`${where}: \`${k}\` must be YYYY-MM-DD`);
    const unknown = Object.keys(e).filter((k) => !REQUIRED.includes(k) && !OPTIONAL.includes(k));
    if (unknown.length) p.push(`${where}: unknown keys ${unknown}`);
    if (typeof e.id === 'string') {
      if (!/^[a-z0-9][a-z0-9-]*$/.test(e.id)) p.push(`${where}: \`id\` must be lowercase letters, digits and \`-\``);
      if (seen.has(e.id)) p.push(`${where}: \`id\` is used twice`);
      seen.add(e.id);
    }
    if (typeof e.source === 'string' && !SOURCE.test(e.source)) p.push(`${where}: \`source\` is not one orrery install takes`);
    if (typeof e.repository === 'string' && !e.repository.startsWith('https://')) p.push(`${where}: \`repository\` must be https://`);
  });
  return p;
}

// --- the commands -------------------------------------------------------------------------------------------------

const say = (text) => console.log(`\n=== ${text}`);

function tryOut(cmd, args) {
  try {
    return execFileSync(cmd, args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 64 << 20 }).trim();
  } catch {
    return null;
  }
}

function run(cmd, args) {
  const r = spawnSync(cmd, args, { cwd: root, stdio: 'inherit' });
  if (r.error || r.status !== 0) throw new Error(`${cmd} ${args.slice(0, 4).join(' ')} failed (${r.error?.message ?? `exit ${r.status}`})`);
}

/** Every view to release, read; `only` narrows them and names an unknown id. */
function views(only) {
  const names = readdirSync(join(root, 'harness', 'extensions', 'views')).filter((n) => existsSync(join(root, 'harness', 'extensions', 'views', n, 'orrery.toml')));
  const all = pickFolders(names).map((folder) => {
    const path = `${folder}/orrery.toml`;
    return { ...readView(readFileSync(join(root, path), 'utf8'), path), folder, path };
  }).sort((a, b) => (a.id < b.id ? -1 : 1));
  if (!only) return all;
  const unknown = only.filter((id) => !all.some((v) => v.id === id));
  if (unknown.length) throw new Error(`no view ${unknown.join(', ')}: say one of ${all.map((v) => v.id).join(', ')}`);
  return all.filter((v) => only.includes(v.id));
}

function build(o) {
  const list = views(o.only);
  say(`${list.length} view(s) into dist-views/: nothing public`);
  for (const v of list) {
    const bytes = packView(join(root, v.folder));
    const dir = join(OUT, tagOf(v));
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, zipName(v)), bytes);
    v.sha = sha256(bytes);
    writeFileSync(join(dir, 'SHA256SUMS'), `${v.sha}  ${zipName(v)}\n`);
    v.dir = dir;
    console.log(`  ${zipName(v).padEnd(32)} ${String(bytes.length).padStart(8)} B  ${v.sha}`);
  }
  return list;
}

/** Release tags on orrery-releases, newest first. */
function releaseTags() {
  const out = tryOut('gh', ['api', '--paginate', `repos/${REPO}/releases?per_page=100`, '--jq', '.[].tag_name']);
  if (out === null) throw new Error('could not read the releases: is gh logged in? (gh auth login)');
  return out.split(/\r?\n/).filter(Boolean);
}

/** The list on main and its blob sha. */
function remoteList() {
  const raw = tryOut('gh', ['api', `repos/${REPO}/contents/extensions.json`]);
  if (raw === null) throw new Error(`could not read extensions.json on ${REPO}: is gh logged in? (gh auth login)`);
  const r = JSON.parse(raw);
  return { list: JSON.parse(Buffer.from(r.content, 'base64').toString('utf8')), sha: r.sha };
}

/** null (no release), else {sha} of the published zip (null when the release holds none). */
function remoteRelease(v, tags) {
  if (!tags.includes(tagOf(v))) return null;
  const sums = tryOut('gh', ['release', 'download', tagOf(v), '--repo', REPO, '--pattern', 'SHA256SUMS', '--output', '-']);
  return { sha: sumFor(sums, zipName(v)) };
}

function status() {
  const tags = releaseTags();
  const { list } = remoteList();
  say(`views on ${REPO}`);
  console.log(`  ${'id'.padEnd(16)}${'here'.padEnd(10)}${'released'.padEnd(10)}listed`);
  for (const v of views()) {
    const released = tags.find((t) => t.startsWith(`${v.id}-v`) && /^\d/.test(t.slice(v.id.length + 2)))?.slice(v.id.length + 2) ?? '-';
    const listed = list.extensions.find((e) => e.id === v.id)?.version ?? '-';
    const next = released !== v.version || listed !== v.version ? '  next: pnpm release:views publish' : '';
    console.log(`  ${v.id.padEnd(16)}${v.version.padEnd(10)}${released.padEnd(10)}${listed}${next}`);
  }
}

async function confirm(question, expected) {
  const rl = createInterface({ input: process.stdin, output: process.stdout });
  const answer = await new Promise((ok) => rl.question(question, ok));
  rl.close();
  if (answer.trim() !== expected) throw new Error('not confirmed: nothing was published');
}

async function publish(o) {
  if (!tryOut('gh', ['auth', 'status'])) throw new Error('gh is not logged in: gh auth login');
  const list = build(o);
  const tags = releaseTags();
  const remote = remoteList();
  for (const v of list) {
    v.plan = releaseDecision(remoteRelease(v, tags), v.sha, v.path);
    if (v.plan.error) throw new Error(`${tagOf(v)} ${v.plan.error}`);
  }
  const today = new Date().toISOString().slice(0, 10);
  const merged = mergeEntries(remote.list, list.map(listEntry), today);
  const changed = JSON.stringify(merged) !== JSON.stringify(remote.list);
  say('the plan');
  for (const v of list) {
    const what = { create: 'create the release and upload', upload: 'upload into the existing release', skip: 'up to date, skipped' }[v.plan.action];
    console.log(`  ${tagOf(v).padEnd(28)} ${what}`);
  }
  console.log(`  extensions.json: ${changed ? `one commit on main (${list.length} view entr${list.length === 1 ? 'y' : 'ies'})` : 'already up to date'}`);
  if (!changed && list.every((v) => v.plan.action === 'skip')) return console.log('\nNothing to publish.');
  if (!o.yes) await confirm('A published release is not taken back. Type publish to go on: ', 'publish');
  for (const v of list) {
    const files = [join(v.dir, zipName(v)), join(v.dir, 'SHA256SUMS')];
    if (v.plan.action === 'create') {
      say(`release ${tagOf(v)}`);
      // --latest=false: the desktop app's own release stays the latest one.
      run('gh', ['release', 'create', tagOf(v), ...files, '--repo', REPO, '--title', `${v.title} ${v.version}`, '--notes', v.description, '--latest=false']);
    } else if (v.plan.action === 'upload') {
      say(`upload into ${tagOf(v)}`);
      run('gh', ['release', 'upload', tagOf(v), ...files, '--repo', REPO]);
    }
  }
  if (changed) {
    say('extensions.json on main');
    const body = mkdtempSync(join(tmpdir(), 'orrery-views-'));
    try {
      const file = join(body, 'body.json');
      const content = Buffer.from(`${JSON.stringify(merged, null, 2)}\n`).toString('base64');
      writeFileSync(file, JSON.stringify({ message: `chore(list): views ${list.map((v) => `${v.id}@${v.version}`).join(', ')}`, content, sha: remote.sha }));
      // The body goes in a file: the list in base64 is longer than a Windows command line takes.
      run('gh', ['api', '-X', 'PUT', `repos/${REPO}/contents/extensions.json`, '--input', file]);
    } finally {
      rmSync(body, { recursive: true, force: true });
    }
  }
  status();
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  try {
    const o = parseArgs(process.argv.slice(2));
    if (o.verb === 'build') build(o);
    else if (o.verb === 'status') status();
    else await publish(o);
  } catch (e) {
    console.error(`release:views: ${e.message}`);
    process.exit(1);
  }
}
