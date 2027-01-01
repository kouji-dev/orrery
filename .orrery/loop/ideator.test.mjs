// node --test .orrery/loop/ideator.test.mjs: each test has a copy of the scripts in a folder of its own, and no session is started
import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { pathToFileURL } from 'node:url'

const from = path.resolve(import.meta.dirname, '..')
const idea = o => ({ title: 'Replay a session from any step', kind: 'feature', products: ['harness', 'desktop'], look: 'combine', problem: 'Someone loses an hour.', withIt: 'They press Replay.',
  smallest: 'One session.', way: 'store.rs:12', evidence: [{ claim: 'People ask', where: 'https://example.com/a' }], whyUs: 'Sessions.', against: 'Cost.', needs: [], priority: 3, size: 'normal', feature: '', ...o })
const YES = { story: true, newAbility: true, ownPlace: true, needsNoFlaw: true, changesWork: true, bold: false, noticed: true, usedAgain: true, wouldTell: true, wouldMiss: true, staysSimple: true, reason: 'Clear.' }
const VALID = { exists: false, factsRight: true, buildable: true, invariant: '', decisions: '', kind: 'feature', priority: 2, size: 'big', corrections: 'store.rs:14', unchecked: '', reason: 'store.rs:12 has it.' }

/** A repository with the scripts only. `stages` gives each stage's answer, or a function of the prompt. */
async function setup(t, { bucket = [], loop = {}, stages = {} } = {}) {
  const top = fs.mkdtempSync(path.join(os.tmpdir(), 'ideator-'))
  t.after(() => fs.rmSync(top, { recursive: true, force: true }))
  for (const d of ['.git', 'product', '.orrery/loop']) fs.mkdirSync(`${top}/${d}`, { recursive: true })
  for (const f of ['lib.mjs', 'loop/conf.mjs', 'loop/index.mjs', 'loop/ideator.mjs']) fs.copyFileSync(`${from}/${f}`, `${top}/.orrery/${f}`)
  fs.writeFileSync(`${top}/.orrery/config.json`, JSON.stringify({ loop: { products: ['harness', 'desktop'], inbox: 3, ...loop } }))
  fs.writeFileSync(`${top}/product/bucket.jsonl`, bucket.map((i, k) => JSON.stringify({ id: 'F' + k, time: '2026-12-01', at: '2026-12-01', priority: 3, status: 'new', kind: 'bug', ...i }) + '\n').join(''))
  const { ideate, ideateFrom } = await import(pathToFileURL(`${top}/.orrery/loop/ideator.mjs`).href), calls = []
  const answers = { scout: { ideas: [] }, screen: YES, validate: VALID, ...stages }
  const run = async ({ stage, prompt }) => {
    calls.push({ stage, vars: prompt })
    const output = typeof answers[stage] === 'function' ? answers[stage](prompt) : answers[stage]
    return output ? { ok: true, output } : { ok: false, error: 'it broke' }
  }
  const lines = f => fs.existsSync(`${top}/${f}`) ? fs.readFileSync(`${top}/${f}`, 'utf8').split('\n').filter(Boolean).map(l => JSON.parse(l)) : []
  return { calls, go: max => ideate({ max, run, prompt: (_, vars) => vars }), from: source => ideateFrom(source, { run, prompt: (_, vars) => vars }), public: () => lines('product/bucket-ideator.jsonl'),
    state: () => JSON.parse(fs.readFileSync(`${top}/.orrery/index/ideator.json`, 'utf8')),
    pool: () => lines('.git/orrery-loops/pool.jsonl'), security: () => lines('.git/orrery-loops/security.jsonl') }
}

test('it rests while enough ideas wait for the user, and counts only those', async t => {
  const full = await setup(t, { bucket: [{ title: 'a' }, { title: 'b' }, { title: 'c' }] })
  assert.deepEqual(await full.go(5), { rounds: 0, added: 0 })
  assert.equal(full.calls.length, 0)
  const judged = await setup(t, { bucket: [{ title: 'a', kept: true }, { title: 'b', held: true }, { title: 'c', kind: 'security' }, { title: 'd', pool: true }, { title: 'e' }] })
  assert.equal((await judged.go(1)).rounds, 1)
})

test('a valid idea reaches the bucket, with what the ideas page shows', async t => {
  const s = await setup(t, { bucket: [{ title: 'Store steps' }], stages: { scout: { ideas: [idea({ needs: ['F0', 'Fnone'] })] } } })
  assert.deepEqual(await s.go(1), { rounds: 1, added: 1 })
  const [i] = s.public()
  assert.match(i.id, /^F[a-z0-9]{8,}$/)
  for (const [k, v] of Object.entries({ status: 'new', valid: true, kind: 'feature', passed: true, bold: false, product: 'harness, desktop', priority: 2, size: 'big', after: 'F0', source: 'ideator, combine' })) assert.equal(i[k], v, k)
  assert.match(i.detail, /^Problem: .* With it: .* Evidence: People ask \(https:\/\/example.com\/a\).* Corrections: store.rs:14$/)
  assert.ok(i.time && i.answered && i.reason)
  assert.equal(s.pool().length, 0)
})

test('a repeat is dropped before any judge sees it', async t => {
  const s = await setup(t, { bucket: [{ title: 'Replay a session, from any step!', status: 'skipped' }, { title: 'Show the cost of every run in the sidebar' }],
    stages: { scout: { ideas: [idea(), idea({ title: 'Show the cost of each run in the sidebar' }), idea({ title: 'Something else' }), idea({ title: 'something  else' })] } } })
  await s.go(1)
  assert.deepEqual(s.public().map(i => i.title), ['Something else'])
  assert.equal(s.calls.filter(c => c.stage === 'screen').length, 1)
})

test('a refused idea goes to the private pool with its reason', async t => {
  const s = await setup(t, { stages: { scout: { ideas: [idea({ title: 'one' }), idea({ title: 'two' }), idea({ title: 'three', evidence: [{ claim: 'x', where: 'a.rs:1' }] })] },
    screen: v => ({ ...YES, newAbility: !v.idea.startsWith('one') }), validate: { ...VALID, invariant: 'Policy stays in core' } } })
  assert.deepEqual(await s.go(1), { rounds: 1, added: 0 })
  assert.equal(s.public().length, 0)
  assert.deepEqual(s.pool().map(i => [i.title, i.status, i.pool]), [['one', 'skipped', true], ['two', 'skipped', true], ['three', 'skipped', true]])
  for (const [k, why] of [/fails test 1\./, /Policy stays in core/, /web page/].entries()) assert.match(s.pool()[k].reason, why)
})

test('a security problem is private, valid or refused, and whoever noticed it', async t => {
  const s = await setup(t, { stages: { scout: { ideas: [idea({ title: 'one', kind: 'security' }), idea({ title: 'two', kind: 'bug' }), idea({ title: 'three', kind: 'security' })] },
    validate: v => ({ ...VALID, kind: v.idea.startsWith('two') ? 'security' : 'bug', exists: v.idea.startsWith('three') }) } })
  await s.go(1)
  assert.deepEqual(s.security().map(i => [i.title, i.kind, i.status]), [['one', 'security', 'new'], ['two', 'security', 'new'], ['three', 'security', 'skipped']])
  assert.equal(s.public().length + s.pool().length, 0)
})

test('nothing becomes a feature without the four tests', async t => {
  const s = await setup(t, { stages: { scout: { ideas: [idea({ kind: 'enhancement' })] }, screen: { ...YES, ownPlace: false } } })
  await s.go(1)
  assert.equal(s.public()[0].kind, 'enhancement')
})

test('products take turns, and it stops when a whole turn adds nothing', async t => {
  const s = await setup(t, { stages: { scout: undefined } })
  assert.deepEqual(await s.go(), { rounds: 2, added: 0 })
  assert.deepEqual(s.calls.map(c => c.vars.product), ['harness', 'desktop'])
})

test('an idea whose judge failed is tried again, then put aside', async t => {
  const s = await setup(t, { stages: { scout: { ideas: [idea()] }, screen: undefined } })
  await s.go(1)
  assert.equal(s.pool().length, 0)
  await s.go(1)
  assert.equal(s.calls.filter(c => c.stage === 'scout').length, 1)
  assert.match(s.pool()[0].reason, /failed twice: it broke/)
})

test('a source the user names: each feature gives an idea or a reason, and the ideas that wait do not hold it', async t => {
  const features = ['Caching', 'Routing', 'Keys', 'Logs'].map(name => ({ name, gives: `It does ${name}.`, where: `https://example.com/${name}` }))
  const s = await setup(t, { loop: { ideasPerScout: 3 }, bucket: [{ title: 'a' }, { title: 'b' }, { title: 'c' }, { title: 'Show budgets for every key in the sidebar', status: 'skipped', held: true }],
    stages: { survey: { features, missed: '' }, scout: v => v.features.includes('Caching')
      // Keys gets no answer, and Routing gives what the user dropped, in other words
      ? { ideas: [idea({ title: 'Answers kept', feature: 'Caching' }), idea({ title: 'Show budgets for each key in the sidebar', feature: 'Routing' })], left: [] }
      : { ideas: [], left: [{ feature: 'Logs', why: 'Orrery has it: log.rs:3' }] } } })
  assert.deepEqual(await s.go(5), { rounds: 0, added: 0 }, 'three wait and the limit is three: the search by itself rests')
  assert.deepEqual(await s.from('https://example.com/features'), { read: 4, added: 1, refused: 0, left: 2, known: 1 })
  assert.deepEqual(s.calls.filter(c => c.stage === 'scout').map(c => [c.vars.count, c.vars.features.split('\n'), c.vars.task.source]),
    [['3', ['- Caching: It does Caching. (https://example.com/Caching)', '- Routing: It does Routing. (https://example.com/Routing)', '- Keys: It does Keys. (https://example.com/Keys)'], 'https://example.com/features'],
      ['1', ['- Logs: It does Logs. (https://example.com/Logs)'], 'https://example.com/features']])
  assert.deepEqual(s.public().map(i => i.title), ['Answers kept'])
  assert.deepEqual([s.state().from, s.state().left], [undefined, []])
})

test('a source stopped halfway goes on where it was, and is listed once', async t => {
  let broken = true
  const s = await setup(t, { stages: { survey: { features: [{ name: 'Caching', gives: 'x', where: 'https://example.com/c' }], missed: '' }, scout: () => broken ? undefined : { ideas: [idea({ feature: 'Caching' })], left: [] } } })
  await assert.rejects(s.from('https://example.com/f'), /failed twice on Caching\. Nothing is lost: run the same command again.* The error: it broke$/)
  broken = false
  assert.deepEqual(await s.from('https://example.com/f'), { read: 1, added: 1, refused: 0, left: 0, known: 0 })
  assert.deepEqual(s.calls.map(c => c.stage), ['survey', 'scout', 'scout', 'scout', 'screen', 'validate'])
  const none = await setup(t, { stages: { survey: { features: [], missed: 'The page asks for a login.' } } })
  await assert.rejects(none.from('https://example.com/f'), /No feature was read from https:\/\/example.com\/f\. Check that it opens.* The session said: The page asks for a login\.$/)
})

test('the briefs are short and hold the names the script fills', () => {
  const size = stage => fs.readFileSync(`${from}/loop/stages/${stage}.md`, 'utf8').trimEnd().split('\n').length
  // What a scout reads is its brief with one of the two tasks in it
  for (const task of ['scout-looks', 'scout-source']) assert.ok(size('scout') + size(task) - 1 <= 40, `scout.md with ${task}.md is over 40 lines`)
  for (const [stage, names] of Object.entries({ scout: ['ideas', 'map', 'task'], 'scout-looks': ['count', 'product'], 'scout-source': ['count', 'features', 'source'], survey: ['source'], screen: ['idea'], validate: ['idea', 'map'] })) {
    const text = fs.readFileSync(`${from}/loop/stages/${stage}.md`, 'utf8')
    assert.ok(size(stage) <= 40, `${stage}.md is over 40 lines`)
    assert.deepEqual([...new Set([...text.matchAll(/\{\{(\w+)\}\}/g)].map(m => m[1]))].sort(), names)
  }
})
