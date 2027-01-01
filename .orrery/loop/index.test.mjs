// node --test .orrery/loop/index.test.mjs
import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { ideasIdx, map } from './index.mjs'

const idea = o => ({ id: 'F1', time: '2027-01-01', status: 'new', kind: 'bug', priority: 2, product: 'harness', title: 'A title', ...o })

test('the list of ideas: newest first, without what is closed, private or raw', () => {
  const text = ideasIdx([idea({}), idea({ id: 'F2', time: '2027-01-02', kept: true, title: 'x'.repeat(200) }), idea({ id: 'F3', kind: 'security' }),
    idea({ id: 'F4', pool: true }), idea({ id: 'F5', status: 'skipped' }), idea({ id: 'F6', status: 'merged' })])
  assert.equal(text, `F2 | new | bug | P2 | harness | kept | ${'x'.repeat(107)}...\nF1 | new | bug | P2 | harness | - | A title\n`)
})

test('the map: a path for everything, line ranges for long pages, no contents', t => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'map-'))
  t.after(() => fs.rmSync(root, { recursive: true, force: true }))
  const put = (f, text) => { fs.mkdirSync(path.dirname(`${root}/${f}`), { recursive: true }); fs.writeFileSync(`${root}/${f}`, text) }
  put('docs-site/use/short.md', '---\ntitle: "Short"\n---\n## Not listed\ntext\n')
  put('docs-site/use/long.md', `---\ntitle: Long\n---\n## One\n\`\`\`\n## in code\n\`\`\`\n${'secret words\n'.repeat(300)}## Two\nend\n`)
  put('harness/docs/decisions/0001-first.md', '# 0001 · The first\n\n**Status.** accepted; §5 ended\nby [0002](0002-second.md)\n**Date.** 2027\n')
  put('harness/docs/decisions/README.md', '# Format\n')
  put('docs/decisions/0002-second.md', '# 0002 · The second\n\n**Status.** proposed · 2027-01-01\n')
  put('harness/docs/vision.md', '# Vision\n## Target\na\nb\n## Invariants\nc\n')
  put('Cargo.toml', '[workspace]\nmembers = [\n  "crates/*",\n  # "gone",\n  "tool",\n]\n')
  put('crates/a/Cargo.toml', '[package]\nname = "orrery-a"\ndescription = "Does a."\n')
  put('tool/Cargo.toml', '[package]\nname = "tool"\n')
  put('other/Cargo.toml', '[package]\nname = "not-a-member"\n')
  put('ui/package.json', '{ "name": "@getorrery/ui" }')
  put('ui/node_modules/x/package.json', '{ "name": "x" }')
  put('design/app/app.dc.html', '<p>secret words</p>')
  const text = map(root), lines = text.split('\n')
  for (const l of ['docs-site/use/short.md | Short | 5 lines', 'docs-site/use/long.md | Long | 309 lines', 'docs-site/use/long.md | 4-307 One', 'docs-site/use/long.md | 308-309 Two',
    'harness/docs/decisions/0001-first.md | 0001 | The first | accepted, see 0002', 'docs/decisions/0002-second.md | 0002 | The second | proposed',
    'harness/docs/vision.md | 2-4 Target', 'harness/docs/vision.md | 5-6 Invariants', 'orrery-a | crates/a | Does a.', 'tool | tool | -', '@getorrery/ui | ui/package.json', 'design/app/app.dc.html'])
    assert.ok(lines.includes(l), `missing: ${l}\n${text}`)
  assert.doesNotMatch(text, /secret|in code|Not listed|README|not-a-member|node_modules|gone/)
  const [, from, to] = text.match(/^Crates: lines (\d+)-(\d+)$/m)
  assert.deepEqual(lines.slice(from - 1, to), ['## Crates', 'orrery-a | crates/a | Does a.', 'tool | tool | -'])
})
