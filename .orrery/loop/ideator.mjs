// .orrery/loop/ideator.mjs: scout -> screen -> validate -> bucket, one small session for each. With a source the user names: survey -> scout -> ...
// There is no tournament here. The old loop let features meet in pairs before two judges, and only the best five of a round were grown and kept.
// Here every feature that passes the four tests and the validator reaches the user. Lost with it: an order between good features, a second judge,
// the inventors who never see the product, and the developer who made a winner stronger. The user's Keep does the choosing, and conf.inbox bounds how much waits.
import fs from 'node:fs'
import { read, items, newId, append, FILE, BUCKET } from '../lib.mjs'
import { home, conf, paths } from './conf.mjs'
import { writeIndex } from './index.mjs'

const STATE = `${paths.index}/ideator.json`
const load = () => ({ next: 0, left: [], ...JSON.parse(read(STATE) || '{}') })
const save = s => { fs.mkdirSync(paths.index, { recursive: true }); fs.writeFileSync(STATE, JSON.stringify(s, null, 1)) }

/** What the user has not judged yet. Security problems are not counted: they are few, private, and must never stop the search. */
export const waiting = all => all.filter(i => i.status === 'new' && !i.kept && !i.held && !i.pool && i.kind !== 'security').length

const plain = t => t.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim(), words = t => new Set(plain(t).split(' '))
/** The ideas that nobody had before: no title twice, whatever became of the first, and none that says almost the same as an open one or as one the user dropped. */
export function fresh(ideas, all) {
  const titles = new Set(all.map(i => plain(i.title))), open = all.filter(i => ['raw', 'draft', 'new', 'later', 'doing'].includes(i.status) || i.held).map(i => words(i.title))
  return ideas.filter(i => {
    const own = words(i.title), same = open.some(o => [...own].filter(w => o.has(w)).length / Math.max(own.size, o.size) >= 0.8)
    if (same || !plain(i.title) || titles.has(plain(i.title))) return false
    titles.add(plain(i.title)); open.push(own)
    return true
  })
}

const line = t => t.replace(/\s+/g, ' ').trim()
const join = parts => parts.filter(([, t]) => t && line(t)).map(([name, t]) => `${name}: ${line(t)}`).join(' ')
const story = i => [['Problem', i.problem], ['With it', i.withIt], ['Smallest version', i.smallest]]
const full = i => [...story(i), ['The way there', i.way], ['Evidence', i.evidence.map(e => `${e.claim} (${e.where})`).join('; ')], ['Why us', i.whyUs], ['Against it', i.against]]

// The script counts, the session only answers: no session calls its own idea a feature
const TESTS = ['newAbility', 'ownPlace', 'needsNoFlaw', 'changesWork'], HUMAN = ['noticed', 'usedAgain', 'wouldTell', 'wouldMiss', 'staysSimple']
/** Why the screen refuses an idea, or nothing. A feature passes all four tests, an addition at most one weak answer of the human test. A flaw only needs its story. */
export function screened(kind, s) {
  const no = list => list.flatMap((k, n) => s[k] ? [] : [n + 1])
  if (!s.story) return `No story: who it is for, when, and what they see. ${s.reason}`
  if (kind === 'feature' && no(TESTS).length) return `No feature, it fails test ${no(TESTS).join(', ')}. ${s.reason}`
  if (['enhancement', 'improvement'].includes(kind) && no(HUMAN).length > 1) return `Weak in the human test, questions ${no(HUMAN).join(', ')}. ${s.reason}`
}
/** Why the validator's answers refuse an idea, or nothing. Breaking a decision does not: a new one is proposed, and the user has the last word. */
export const stopped = v => v.exists ? `Orrery does it already. ${v.reason}` : v.invariant ? `It breaks an invariant: ${v.invariant}. ${v.reason}`
  : !v.factsRight ? `The facts are wrong. ${v.reason}` : !v.buildable ? `It cannot be built as described. ${v.reason}` : undefined

async function judge(idea, ask, map) {
  if (idea.kind === 'feature' && !idea.evidence.some(e => /https:\/\/\S/.test(e.where))) return { refused: 'A feature needs proof from a web page, and this one names none.' }
  const s = await ask('screen', { idea: `${idea.title}\n\n${join(story(idea))}` })    // without its kind or its proof, so the screen does not guess what we hope for
  if (!s.ok) return { failed: s.error }
  const weak = screened(idea.kind, s.output)
  if (weak) return { refused: weak }
  const r = await ask('validate', { idea: `${idea.title}\nkind: ${idea.kind}, product: ${idea.products.join(', ')}, priority: ${idea.priority}, size: ${idea.size}\n\n${join(full(idea))}`, map })
  if (!r.ok) return { failed: r.error }
  const v = r.output, passed = TESTS.every(k => s.output[k])
  // A security problem never turns into something public, and nothing becomes a feature without the four tests
  const kind = idea.kind === 'security' || (v.kind === 'feature' && !passed) ? idea.kind : v.kind
  return { refused: stopped(v), v, kind, bold: passed && s.output.bold }
}

/** Writes one judged idea where it belongs: the private security file, the private pool when it is refused, else the public bucket. */
function record(idea, { refused, v, kind = idea.kind, bold }, all) {
  const now = new Date(), open = new Set(all.filter(i => ['new', 'draft', 'doing', 'built'].includes(i.status)).map(i => i.id)), after = idea.needs.filter(id => open.has(id)).join(' ')
  const item = { id: idea.id, time: now, title: line(idea.title), product: idea.products.join(', '),
    detail: join([...full(idea), ['Corrections', v?.corrections], ['Decisions', v?.decisions], ['Not checked', v?.unchecked]]),
    source: 'ideator, ' + idea.look, kind, priority: v?.priority ?? idea.priority, ...((v?.size ?? idea.size) === 'big' && { size: 'big' }), ...(after && { after }),
    ...(refused ? { status: 'skipped', reason: line(refused) } : { status: 'new', valid: true, reason: line(v.reason), ...(kind === 'feature' && { passed: true, bold }) }), answered: now }
  if (kind === 'security') append(FILE.security, item)
  else if (refused) append(FILE.pool, { ...item, pool: true })
  else append(`${home}/${BUCKET.ideator}`, item)
  console.log(`  ${refused ? 'refused' : 'added'} ${item.id} ${kind === 'security' ? '(a security problem, private)' : `${item.title}${refused ? `: ${item.reason}` : ''}`}`)
}

/** Judges what the scouts found and writes each idea where it belongs, counting into `n`. An idea whose judge failed stays for the next pass, once. */
async function judgeAll(s, ask, map, n = { added: 0, refused: 0 }) {
  for (const idea of [...s.left]) {
    let answer = await judge(idea, ask, map)
    if (answer.failed) {
      idea.failed = (idea.failed ?? 0) + 1
      if (idea.failed < 2) { save(s); console.error(`  not judged: ${answer.failed}. It is tried once more`); continue }
      answer = { refused: `Not judged, the session failed twice: ${answer.failed}` }
    }
    record(idea, answer, items())
    n[answer.refused ? 'refused' : 'added']++
    s.left = s.left.filter(i => i !== idea)
    save(s)
  }
  return n
}

async function round(ask) {
  const at = writeIndex(), s = load()
  // What an earlier round found and could not judge goes first: it is paid for
  if (!s.left.length) {
    const product = conf.products[s.next % conf.products.length]
    s.next = (s.next + 1) % conf.products.length
    save(s)    // before the session, so a product whose scout fails does not hold up the others
    console.log(`Scouting ${product}`)
    const r = await ask('scout', { task: 'looks', product, ideas: at.ideas, map: at.map, count: String(conf.ideasPerScout) })
    if (!r.ok) { console.error(`The scout of ${product} gave no ideas: ${r.error}. The next round takes the next product`); return 0 }
    const found = r.output.ideas.slice(0, conf.ideasPerScout)
    s.left = fresh(found, items()).map(i => ({ ...i, id: newId() }))    // the id now: judged twice after a crash, it is still one item
    save(s)
    console.log(`  ${found.length} idea(s), ${found.length - s.left.length} known already`)
  }
  return (await judgeAll(s, ask, at.map)).added
}

/** One session of a stage. The scout has one brief for two tasks, and `task` names the part that says which: scout-looks.md, scout-source.md. */
async function asker(run, prompt) {
  if (!run || !prompt) { const s = await import('./session.mjs'); run ??= s.runStage; prompt ??= s.buildPrompt }
  return (stage, { task, ...vars }) => run({ stage, cwd: home, prompt: prompt(stage, task ? { ...vars, task: prompt(`${stage}-${task}`, vars) } : vars), run: 'ideas' })
}

/** Rounds until enough ideas wait for the user, or max rounds. Nothing is pushed or committed. `run` and `prompt` are for the tests. */
export async function ideate({ max = Infinity, run, prompt } = {}) {
  if (!conf.products.length) throw Error('No product to look at. Name at least one in .orrery/config.json (loop.products)')
  const ask = await asker(run, prompt)
  let rounds = 0, added = 0, dry = 0
  while (rounds < max) {
    const wait = waiting(items())
    if (wait >= conf.inbox) { console.log(`${wait} ideas wait for your verdict, and the limit is ${conf.inbox}. Keep or drop some on the ideas page (node .claude/skills/orrery-ideas/view.mjs), or raise loop.inbox in .orrery/config.json`); break }
    const got = await round(ask)
    rounds++; added += got; dry = got ? 0 : dry + 1
    // Without this, a login that has run out or a product with nothing left would cost money all night
    if (dry >= conf.products.length) { console.log(`${dry} rounds in a row added nothing, so it stops. If sessions failed: node .orrery/loop.mjs doctor. If not, try again after some runs have landed`); break }
  }
  return { rounds, added }
}

/** Every feature of a source the user names gives an idea, or a line that says why not. conf.inbox does not hold it: the user asked for these,
 *  and no number bounds them. Stopped halfway, the same command goes on where it was. */
export async function ideateFrom(source, { run, prompt } = {}) {
  const ask = await asker(run, prompt), s = load()
  if (s.from?.source !== source) {
    if (s.from) console.log(`Left unfinished: ${s.from.source}, ${s.from.todo.length} feature(s) not read`)
    const r = await ask('survey', { source })
    if (!r.ok || !r.output.features.length) throw Error(`No feature was read from ${source}. Check that it opens, or name the page that lists the features. The session said: ${r.ok ? line(r.output.missed) || 'it has none' : r.error}`)
    s.from = { source, todo: r.output.features, read: r.output.features.length, added: 0, refused: 0, left: 0, known: 0 }
    save(s)
    console.log(`${s.from.read} feature(s) in ${source}${line(r.output.missed) ? `. Not read: ${line(r.output.missed)}` : ''}`)
  }
  const f = s.from
  while (f.todo.length || s.left.length) {
    const at = writeIndex()
    await judgeAll(s, ask, at.map, f)    // first what an earlier part found: it is paid for, and the next scout must see it
    const part = f.todo.slice(0, conf.ideasPerScout)
    if (part.length) {
      const vars = { task: 'source', source, count: String(part.length), features: part.map(p => `- ${line(p.name)}: ${line(p.gives)} (${line(p.where)})`).join('\n'), ideas: at.ideas, map: at.map }
      let r = await ask('scout', vars)
      if (!r.ok) r = await ask('scout', vars)
      if (!r.ok) { save(s); throw Error(`The scout failed twice on ${part.map(p => line(p.name)).join(', ')}. Nothing is lost: run the same command again, and it goes on from here. If it fails at the same place, lower loop.ideasPerScout in .orrery/config.json. The error: ${r.error}`) }
      const { ideas, left } = r.output, kept = fresh(ideas, items()), answered = new Set([...ideas, ...left].map(x => plain(x.feature)))
      const out = [...left, ...part.filter(p => !answered.has(plain(p.name))).map(p => ({ feature: p.name, why: 'The scout gave no answer for it.' }))]
      for (const l of out) console.log(`  no idea from ${line(l.feature)}: ${line(l.why)}`)
      for (const i of ideas.filter(i => !kept.includes(i))) console.log(`  known already: ${line(i.title)} (from ${line(i.feature)})`)
      s.left.push(...kept.map(i => ({ ...i, id: newId() })))
      Object.assign(f, { todo: f.todo.slice(part.length), left: f.left + out.length, known: f.known + ideas.length - kept.length })
    }
    save(s)
  }
  delete s.from
  save(s)
  return { read: f.read, added: f.added, refused: f.refused, left: f.left, known: f.known }
}
