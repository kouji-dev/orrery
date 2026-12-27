// This repository is public: no personal detail, no study of another product (docs/plans/21). Run by test.yml.
//   node --test scripts/public.test.mjs
//
// shortcut: known names and shapes only, in tracked text files; a new kind of leak needs a line here.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { RIVALS } from '../.orrery/lib.mjs';

const SELF = 'scripts/public.test.mjs';
/** The address Orrery Desktop sends feedback to is meant to be seen. */
const FEEDBACK = ['harness/core/crates/orrery-config/src/ade.rs', 'design/desktop/desktop.dc.html'];
const PLACEHOLDER = 'you|user|me|name|ada|alice|bob|dev|test|runner|runneradmin|x|u|someone|public|default|shared|meow|mex|<[^>]*>';

const RULES = [
  { what: 'a personal email address', re: /[\w.+-]+@(gmail|outlook|hotmail|icloud|proton)\.\w+/gi, allow: FEEDBACK },
  { what: "a person's home folder", re: new RegExp(`[A-Z]:[\\\\/]+Users[\\\\/]+(?!(?:${PLACEHOLDER})\\b)[\\w.-]+`, 'gi') },
  { what: "a person's computer or name", re: /\bnarut\b|\bnajih\b(?!\.)|vectorgp66/gi, allow: FEEDBACK },
  { what: 'a study of another product', re: RIVALS },
];

/** Every rule `text` breaks, as `line: what (match)`. */
export function problems(file, text) {
  return RULES.filter((r) => !r.allow?.includes(file)).flatMap((r) =>
    [...text.matchAll(r.re)].map((m) => `${file}:${text.slice(0, m.index).split('\n').length}: ${r.what} (${m[0]})`));
}

test('the rules catch what they are for, and let examples through', () => {
  assert.equal(problems('a.md', 'write to jo.doe@gmail.com').length, 1);
  assert.equal(problems('a.md', 'C:\\Users\\jdoe\\code').length, 1);
  assert.equal(problems(FEEDBACK[0], 'jo.doe@gmail.com').length, 0);
  assert.deepEqual(problems('a.md', 'C:\\Users\\you\\code, ada@example.com, a semiconductor'), []);
});

test('nothing personal and no study of another product is tracked', () => {
  const files = execFileSync('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard'], { encoding: 'utf8', maxBuffer: 1 << 26 })
    .split('\0').filter((f) => f && f !== SELF && !/\.(png|jpe?g|gif|webp|ico|icns|mp4|mp3|wav|woff2?|ttf|otf|wasm|bin|lock)$|pnpm-lock\.yaml$/.test(f));
  const found = [];
  for (const f of files) {
    let text;
    try { text = readFileSync(f, 'utf8'); } catch (e) { if (e.code === 'ENOENT' || e.code === 'EISDIR') continue; throw e; }
    found.push(...problems(f, text));
  }
  assert.equal(found.length, 0, `${found.length} to remove:\n${found.slice(0, 60).join('\n')}`);
});
