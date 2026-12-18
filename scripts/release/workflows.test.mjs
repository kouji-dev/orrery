// node --test scripts/release/workflows.test.mjs
// Audit S15: every action a workflow runs is pinned to a commit, so a moved tag cannot change what CI runs.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

const dir = join(import.meta.dirname, '..', '..', '.github', 'workflows');
const files = readdirSync(dir).filter((f) => /\.ya?ml$/.test(f));

test('every `uses:` is a full commit SHA or a local path', () => {
  assert.ok(files.length > 0, 'no workflows found');
  const bad = [];
  for (const f of files) {
    readFileSync(join(dir, f), 'utf8').split(/\r?\n/).forEach((line, i) => {
      const m = line.match(/^\s*(?:-\s+)?uses:\s*['"]?([^'"\s#]+)/);
      if (!m) return;
      const ref = m[1];
      if (ref.startsWith('./') || /^[\w.-]+\/[\w./-]+@[0-9a-f]{40}$/.test(ref)) return;
      bad.push(`${f}:${i + 1} ${ref}`);
    });
  }
  assert.deepEqual(bad, [], `pin these to a commit SHA (keep the tag as a comment):\n${bad.join('\n')}`);
});
