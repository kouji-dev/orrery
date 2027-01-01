import assert from 'node:assert/strict'
import test from 'node:test'
import { buildGate, commentShare, designGate, kindOf, reviewGate } from './gates.mjs'

const caps = { designLines: 5, commentShare: 0.1 }
const design = o => ({ blocked: '', decision: '', behaviour: false, ui: false, design: 'one\ntwo', docs: [],
  files: [{ path: 'a/src/x.rs', new: false, change: 'add y', read: [] }], tests: [{ path: 'a/tests/x.rs', name: 'x', proves: 'y' }], ...o })
const file = (path, isNew = false) => ({ path, new: isNew, change: 'c', read: [] })
const dg = (o, has = ['a/src/x.rs']) => designGate(design(o), { caps, fileExists: p => has.includes(p) })
const fails = (r, re) => { assert.equal(r.ok, false); assert.match(r.reasons.join('\n'), re) }

test('kindOf', () => {
  for (const [p, k] of Object.entries({ 'a/tests/x.rs': 'test', 'a/src/x.test.ts': 'test', 'cloud/web/e2e/mock-api.ts': 'test', 'a/src/y_test.rs': 'test', 'a/src/tests.rs': 'test',
    'docs-site/a.md': 'docs', 'design/a.dc.html': 'mockup', 'harness/docs/decisions/1.md': 'decision', 'docs/plans/2.md': 'plan', 'product/x.jsonl': 'product',
    '.orrery/loop/gates.test.mjs': 'loop', '.claude/settings.json': 'loop', 'a/src/x.rs': 'source', 'landing/index.html': 'source', 'a\\b.tsx': 'source', 'a/latest.rs': 'source', 'README.md': 'other' }))
    assert.equal(kindOf(p), k, p)
})

test('designGate: a good design passes, each rule refuses', () => {
  assert.deepEqual(dg({}), { ok: true, reasons: [] })
  fails(dg({ design: '1\n2\n3\n4\n5\n6' }), /6 lines, the limit is 5/)
  fails(dg({ files: [] }), /names no file/)
  fails(dg({}, []), /x\.rs does not exist/)
  fails(dg({ files: [file('a/src/x.rs', true)] }), /exists already/)
  fails(dg({ tests: [] }), /names no test/)
  fails(dg({ tests: [{ path: 'a/src/x.ts' }] }), /not a test file/)
  fails(dg({ behaviour: true }), /docs-site\//)
  fails(dg({ ui: true }), /design\//)
  fails(dg({ docs: ['product/ideas.md'] }), /never changes/)
  fails(dg({ files: [file('../other/x.rs', true)] }), /not inside the repository/)
  assert.ok(dg({ behaviour: true, ui: true, docs: ['docs-site/a.md', 'design/a.dc.html'] }).ok)
  assert.ok(dg({ files: [file('docs-site/a.md')], tests: [] }, ['docs-site/a.md']).ok)
})

test('designGate: a conflict with a decision plans a proposed one, and a blocked design is parked', () => {
  assert.match(dg({ decision: 'Against 0091.' }).reasons.join(), /plans no new one/)
  assert.equal(dg({ decision: 'Against 0091.' }).park, undefined, 'the run goes on: the person accepts the new decision at review')
  assert.deepEqual(dg({ blocked: 'Needs a key.', files: [], tests: [] }), { ok: false, park: true, reasons: ['Needs a key.'] })
  // Every item is in the code already: nothing is designed, and the proof names code that is there
  assert.ok(dg({ built: 'F1: a/src/x.rs:10-40 does it.', files: [], tests: [] }).ok)
  fails(dg({ built: 'It is all there, in a/src/gone.rs.', files: [], tests: [] }), /names no file that exists/)
})

const M = (...paths) => paths.map(path => ({ path, status: 'M' }))
const both = M('a/src/x.rs', 'a/tests/x.rs')
const bg = ({ d = {}, answer = {}, changed = both, diff = '' }) => buildGate({ design: design(d), answer: { done: true, blocked: '', outside: [], ...answer }, changed, diff }, { caps })
const added = (path, ...lines) => `diff --git a/${path} b/${path}\n--- a/${path}\n+++ b/${path}\n@@ -0,0 +1,${lines.length} @@\n${lines.map(l => '+' + l).join('\n')}\n`

test('buildGate: a good build passes, each rule refuses', () => {
  assert.deepEqual(bg({}), { ok: true, reasons: [] })
  fails(bg({ answer: { done: false } }), /not finished/)
  fails(bg({ answer: { done: false, blocked: 'no API' } }), /stopped: no API/)
  fails(bg({ changed: [...both, ...M('b.rs')] }), /b\.rs changed and the design does not name it/)
  fails(bg({ changed: [...both, ...M('b.rs')], answer: { outside: [{ path: 'b.rs', why: ' ' }] } }), /b\.rs/)
  assert.ok(bg({ changed: [...both, ...M('b.rs')], answer: { outside: [{ path: 'b.rs', why: 'its caller' }] } }).ok)
  fails(bg({ changed: M('a/tests/x.rs') }), /x\.rs is in the design and did not change/)
  // The design named a file wrongly: the build says so, and where the change is
  fails(bg({ changed: [...M('a/tests/x.rs', 'a/src/y.rs')], answer: { outside: [{ path: 'a/src/y.rs', why: 'holds it' }], unchanged: [{ path: 'a/src/x.rs', why: '' }] } }), /did not change: make its change .*or list it in "unchanged" with the reason/)
  assert.ok(bg({ changed: [...M('a/tests/x.rs', 'a/src/y.rs')], answer: { outside: [{ path: 'a/src/y.rs', why: 'holds it' }], unchanged: [{ path: 'a/src/x.rs', why: 'x.rs and x.ts would be one module: the change is in y.rs' }] } }).ok)
  // A docs page, a board and a changelog go with every change: no reason is asked. A source file still needs one
  assert.ok(bg({ changed: [...both, ...M('docs-site/use/a.md', 'design/desktop/a.dc.html', 'harness/clients/desktop/CHANGELOG.md')] }).ok)
  fails(bg({ changed: [...both, ...M('harness/clients/desktop/NOTES.md')] }), /NOTES\.md changed and the design does not name it/)
  fails(bg({ changed: M('a/src/x.rs') }), /No test file changed/)
  fails(bg({ changed: [...M('a/src/x.rs'), { path: 'a/tests/x.rs', status: 'D' }] }), /No test file changed/)
  fails(bg({ d: { behaviour: true, docs: ['docs-site/a.md'] } }), /no docs-site\/ page/)
  fails(bg({ d: { ui: true, docs: ['design/a.dc.html'] } }), /no design\/ file/)
  fails(bg({ changed: [...both, ...M('product/x')], answer: { outside: [{ path: 'product/x', why: 'w' }] } }), /never touches/)
  assert.ok(bg({ d: { files: [file('docs-site/a.md')], tests: [] }, changed: M('docs-site/a.md') }).ok)
})

test('buildGate: the comment share counts from 40 lines on', () => {
  const code = n => Array.from({ length: n }, () => 'let a = 1;'), notes = n => Array.from({ length: n }, () => '// a')
  fails(bg({ diff: added('a/src/x.rs', ...code(35), ...notes(5)) }), /5 of 40 added source lines are comments/)
  assert.ok(bg({ diff: added('a/src/x.rs', ...code(34), ...notes(5)) }).ok)
  assert.ok(bg({ diff: added('a/src/x.rs', ...code(36), ...notes(4)) }).ok)
})

test('commentShare leaves out doc comments, blank lines, tests and docs', () => {
  const diff = added('a/src/x.rs', '/// doc', '//! doc', '', '// why', '*count += 1;', '++ b/not/a/header.md', 'let a = 1;')
    + added('b.ts', '/** one line */', 'f()', '/**', ' * block', ' */', '/* plain', ' * more', ' */')
    + added('a/tests/x.rs', '// t') + added('docs-site/a.md', '// d')
  assert.deepEqual(commentShare(diff), { lines: 8, comment: 4, share: 0.5 })
  assert.deepEqual(commentShare(''), { lines: 0, comment: 0, share: 0 })
  assert.equal(commentShare('+++ b/a.rs\n@@ -1,2 +1,2 @@\n // kept\n-old\n+new()\n').lines, 1)
})

test('reviewGate: only an important finding sends the work back', () => {
  const f = severity => ({ file: 'a.rs', line: 3, severity, what: 'Panics on "".', fix: 'return early' })
  assert.deepEqual(reviewGate({ verdict: 'change', findings: [f('important'), f('nit')] }), { ok: false, reasons: ['a.rs:3 Panics on "". Fix: return early'] })
  assert.ok(reviewGate({ verdict: 'change', findings: [f('nit')] }).ok)
  assert.ok(reviewGate({ verdict: 'approve', findings: [f('important')] }).ok)
})

test('a Rust tests module beside the code counts as the test', () => {
  const rs = { path: 'harness/core/crates/a/src/x.rs', new: false, change: 'x', read: [] }, d = { blocked: '', decision: '', behaviour: false, ui: false, design: 'one', docs: [], files: [rs], tests: [{ path: rs.path, name: 't', proves: 'p' }] }
  assert.ok(designGate(d, { caps: { designLines: 150 }, fileExists: () => true }).ok)
  const answer = { done: true, blocked: '', summary: '', changed: [rs.path], tests: [rs.path], outside: [], notes: '' }, head = '+++ b/' + rs.path + '\n@@ -1,0 +1,3 @@\n'
  const gate = diff => buildGate({ design: d, answer, changed: [{ path: rs.path, status: 'M' }], diff }, { caps: { commentShare: 0.1 } })
  assert.ok(gate(head + '+    #[tokio::test]\n+    async fn t() {}\n+fn x() {}\n').ok)
  assert.match(gate(head + '+fn x() {}\n+fn y() {}\n+fn z() {}\n').reasons.join(), /No test file changed/)
})
