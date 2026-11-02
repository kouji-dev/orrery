// Merge a release's built-in entries into orrery-releases' extensions.json
// (decisions 0097 and 0104 §5, plan 46 step 6).
//
//   node scripts/release/merge-list.mjs --list releases-repo/extensions.json \
//     --entries entries.json [--date 2026-11-02]
//
// `entries.json` is `cargo xtask list-entries`: the visible built-ins only.
// Every `"builtin": true` entry already in the list is replaced; every other
// entry is kept as it is, in its place.
//
// Limits: a built-in whose id a third party already lists is refused (ids are
// unique); a built-in the release no longer ships is dropped from the list.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

/** @returns {{schema: number, extensions: object[]}} */
export function mergeList(list, entries, today) {
  const old = list?.extensions ?? [];
  const oldBuiltin = new Map(old.filter((e) => e.builtin).map((e) => [e.id, e]));
  const others = old.filter((e) => !e.builtin);
  const taken = new Set(others.map((e) => e.id));
  for (const e of entries) {
    if (!e.id || e.builtin !== true) throw new Error(`entry ${JSON.stringify(e.id)} is not a built-in (builtin: true)`);
    if (e.hidden) throw new Error(`${e.id} is hidden; a hidden extension is never listed`);
    if (taken.has(e.id)) throw new Error(`${e.id} is already listed by a third party: ids are unique; ask them to rename or delist`);
  }
  const builtins = entries
    .map((e) => {
      const was = oldBuiltin.get(e.id);
      return { ...e, added: was?.added ?? today, updated: was && was.version === e.version ? (was.updated ?? today) : today };
    })
    .sort((a, b) => (a.id < b.id ? -1 : 1));
  return { ...(list ?? {}), schema: list?.schema ?? 1, extensions: [...builtins, ...others] };
}

function arg(argv, name) {
  const i = argv.indexOf(name);
  return i >= 0 ? argv[i + 1] : undefined;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const argv = process.argv.slice(2);
  const file = arg(argv, '--list');
  const entriesFile = arg(argv, '--entries');
  if (!file || !entriesFile) {
    console.error('usage: node merge-list.mjs --list extensions.json --entries entries.json [--date YYYY-MM-DD]');
    process.exit(2);
  }
  const today = arg(argv, '--date') ?? new Date().toISOString().slice(0, 10);
  const list = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : null;
  const entries = JSON.parse(readFileSync(entriesFile, 'utf8'));
  try {
    const merged = mergeList(list, entries, today);
    writeFileSync(file, `${JSON.stringify(merged, null, 2)}\n`);
    console.log(`merge-list: ${entries.length} built-in(s), ${merged.extensions.length - entries.length} other(s) kept`);
  } catch (e) {
    console.error(`merge-list: ${e.message}`);
    process.exit(1);
  }
}
