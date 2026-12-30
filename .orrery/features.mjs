// .orrery/features.mjs: how an idea becomes a feature. Raw ideas wait in a private pool. Two judges who do not know where an idea comes
// from sort them with the four tests of ideas.md, then compare them two by two. The best five are grown, and only those go to the bucket.
//   add | sort, sorted 1 "..." | pairs, won 1 "..." | finals, grown ID "title" | invented | taste [save] | check STEP (step.mjs asks it before a step ends)
import fs from 'node:fs'
import { dir, root, read, fail, FILE, BUCKET, OPEN, noticed, who, items, newId, fileOf, append, parseLines, wordsOf, quiet } from './lib.mjs'

const { args: [cmd, a, b], opt } = wordsOf(process.argv.slice(2))
const all = items(), get = id => all.find(i => i.id === id) ?? fail('No item ' + id)
// Two leagues, known and bold. In each: how many compete, pairs for each of them, and how many then all meet each other. Finalists, and the places only bold ones can take
const LEAGUE = 30, ROUNDS = 3, BEST = 6, PLACES = 5, BOLD = 2
// Raise it when the tests of ideas.md change: what passed the old ones is then sorted once more
const TESTS = 2
// What the judges have in hand now. Theirs are numbers, never ids, which would tell an old idea from a new one
const FILES = [1, 2].map(n => `${dir}/judge-${n}.txt`), BATCH = dir + '/batch.json'
let batch = JSON.parse(read(BATCH) || '{}')
const save = o => fs.writeFileSync(BATCH, JSON.stringify(batch = o))

// The user decided on these, or they are parts of an idea that passed: nobody judges them again
const open = i => i.kind === 'feature' && ['raw', ...OPEN].includes(i.status) && !i.kept && !i.held && all.find(x => x.id === i.parent)?.status !== 'split'
const unsorted = () => all.filter(i => open(i) && (i.passed === undefined || (i.passed && i.tests !== TESTS)))
const competing = () => all.filter(i => open(i) && i.passed && !i.final && i.status !== 'draft')
const finalists = () => all.filter(i => i.final && !i.grown && ['raw', ...OPEN].includes(i.status))

// What a judge reads: the story, without the links, the files and the arguments that show where it comes from
function card(i, n) {
  const text = (i.detail ?? '').split(/ (?=(?:Evidence|Why us|Smallest|Weighed|Rivals?|Outside|Others)\b)/)[0].replace(/\(?[\w/.-]+\.(rs|ts|tsx|jsx|md|toml|html|mjs)\s*((:|near )[\d and,-]+)?\)?/g, '').replace(/https?:\S+/g, '').replace(/\s+/g, ' ')
  return `#${n} ${i.title}\n${text.length > 700 ? text.slice(0, 700).replace(/\s\S*$/, ' ...') : text}`
}
const liked = () => all.filter(i => i.kind === 'feature' && i.review && (i.kept || i.held)).sort((x, y) => x.review < y.review ? 1 : -1).slice(0, 30)
  .map(i => `- ${i.title}: ${i.kept ? 'kept' + (i.liked ? ', ' + i.liked : '') : `${i.status === 'later' ? 'not now' : 'dropped'}. ${i.reason.replace('The user: ', '')}`}${i.note ? ` Their note: ${i.note}` : ''}`).join('\n')

// Where the user wants to go, written by the ideator from what they keep, drop and say. Private, and shown on the ideas page
const direction = () => read(FILE.direction).trim()
const heard = () => { const last = quiet(() => fs.statSync(FILE.direction).mtime.toISOString()) ?? ''
  return all.filter(i => i.review > last && i.kind !== 'security').sort((x, y) => x.review < y.review ? 1 : -1) }
const taste = () => [direction(), liked() && 'Every feature they judged:\n' + liked()].filter(Boolean).join('\n\n')

// Bradley-Terry: beating a strong idea counts more than beating a weak one. One win and one loss against an average idea are added to each.
const matches = parseLines(read(FILE.matches))
function ratings() {
  let r = Object.fromEntries(matches.flatMap(m => [[m.win, 1], [m.lose, 1]]))
  for (let n = 0; n < 50; n++) {
    const won = {}, met = {}
    for (const { win, lose } of matches) { won[win] = (won[win] ?? 0) + 1; for (const x of [win, lose]) met[x] = (met[x] ?? 0) + 1 / (r[win] + r[lose]) }
    r = Object.fromEntries(Object.keys(r).map(id => [id, (1 + (won[id] ?? 0)) / (2 / (r[id] + 1) + met[id])]))
  }
  return r
}
// Keeps the answer of one judge. True when both have answered
function answered(kind, n, answers) {
  if (batch.kind !== kind || batch.done) fail(`Nothing waits for this. First: node .orrery/features.mjs ${kind}`)
  if (!['1', '2'].includes(n)) fail('Name the judge: 1 or 2')
  save(Object.assign(batch, { answers: { ...batch.answers, [n]: answers } }))
  if (Object.keys(batch.answers).length < 2) console.log(`Judge ${n} is saved. The other one is missing.`)
  return Object.keys(batch.answers).length === 2
}
// Who meets whom, in two stages. Three pairs each find the best ideas, but do not put them in order: so those then all meet each other
function draw() {
  const second = batch.kind === 'pairs' && batch.done && !batch.picked && batch.stage !== 2
  const r = ratings(), list = [], pairs = [], mixed = l => l.map(x => [Math.random(), x]).sort(([x], [y]) => x - y).map(([, x]) => x), key = (x, y) => [x, y].sort().join()
  // Judges prefer what they know, so bold ideas only meet bold ones
  for (const bold of [false, true]) {
    const all = mixed((second ? batch.list.map(get) : competing()).filter(i => !!i.bold === bold).map(i => i.id))
    if (second) {    // who does better than an average idea
      const best = all.filter(id => (r[id] ?? 1) >= 1).sort((x, y) => (r[y] ?? 1) - (r[x] ?? 1)).slice(0, BEST), met = new Set(batch.pairs.map(p => key(...p)))
      pairs.push(...mixed(best.flatMap((x, k) => best.slice(k + 1).map(y => [x, y])).filter(p => !met.has(key(...p)))))
      list.push(...mixed(best))
      continue
    }
    // Newcomers, by chance when there are too many, then the best of the earlier rounds. Who has met fewer others chooses first
    const ids = all.sort((x, y) => (x in r) - (y in r) || (r[y] ?? 0) - (r[x] ?? 0)).slice(0, LEAGUE), met = new Set(), games = Object.fromEntries(ids.map(id => [id, 0]))
    for (let n = 0; n < ROUNDS; n++) for (const left = mixed(ids).sort((x, y) => games[x] - games[y]); left.length;) {
      const x = left.shift(), at = left.findIndex(y => !met.has(key(x, y)))
      if (at < 0) continue
      const [y] = left.splice(at, 1)
      met.add(key(x, y)); games[x]++; games[y]++; pairs.push([x, y])
    }
    list.push(...mixed(ids))
  }
  save({ kind: 'pairs', stage: second || !pairs.length ? 2 : 1, list, pairs, done: !pairs.length })
}
const START = `Give each of these files to a judge of its own, a \`judge\` agent that gets nothing else from you:\n${FILES.join('\n')}\n`

if (cmd === 'add') {    // one idea per line on stdin: title | what a person can do with it
  const seen = new Set(all.map(i => i.title.toLowerCase())), rows = fs.readFileSync(0, 'utf8').split('\n').map(l => l.trim()).filter(Boolean).map(l => l.split(/\s*\|\s*/))
  if (!opt.source || !rows.length || rows.some(([title, text, more]) => !title || !text || more)) fail('Use: add --source "inventor, another field", with one idea per line: title | Problem: ... With it: ...')
  const fresh = rows.filter(([title]) => !seen.has(title.toLowerCase()) && seen.add(title.toLowerCase()))
  append(FILE.pool, ...fresh.map(([title, detail]) => ({ id: newId(), time: new Date(), title, detail, source: opt.source, kind: 'feature', priority: 3, status: 'raw', pool: true })))
  console.log(`${fresh.length} in the pool` + (fresh.length < rows.length ? `, ${rows.length - fresh.length} had a title that is there already` : ''))
} else if (cmd === 'sort') {
  const list = unsorted()
  if (!list.length) fail('Everything is sorted')
  const cards = list.map((i, k) => card(i, k + 1))
  for (const [k, f] of FILES.entries()) fs.writeFileSync(f, 'Job: sort\n\n' + (k ? cards.toReversed() : cards).join('\n\n') + '\n')
  save({ kind: 'sort', list: list.map(i => i.id) })
  console.log(`${START}Then save what each one answers: node .orrery/features.mjs sorted 1 "1 yyyy 2 ynyyb ..."`)
} else if (cmd === 'sorted') {
  const said = Object.fromEntries([...(b ?? '').matchAll(/(\d+)[\s:=]+([yn]{4})(b?)/gi)].map(m => [m[1], m[2].toLowerCase() + m[3].toLowerCase()]))
  const missing = (batch.list ?? []).map((_, k) => k + 1).filter(n => !said[n])
  if (batch.kind === 'sort' && missing.length) fail('No answer for ' + missing.join(', '))
  if (answered('sort', a, said)) {
    const result = { feature: [], other: [] }
    for (const [k, id] of batch.list.entries()) {
      const i = get(id), two = [1, 2].map(n => batch.answers[n][k + 1]), passed = two.every(t => t.startsWith('yyyy'))
      const no = [1, 2, 3, 4].filter(n => two.some(t => t[n - 1] === 'n')).join(', ')
      append(fileOf(i), { id, passed, tests: TESTS, ...(passed ? { bold: two.every(t => t.endsWith('b')) }
        : i.pool ? { status: 'skipped', reason: 'No feature, it fails test ' + no, answered: new Date() } : { kind: 'enhancement', failed: no }) })
      result[passed ? 'feature' : 'other'].push(`${id} ${i.title}${passed ? '' : `: fails ${no}${i.pool ? '' : ', now an enhancement'}`}`)
    }
    save({ ...batch, done: true })
    console.log(`${result.feature.length} passed the four tests:\n${result.feature.join('\n')}\n\n${result.other.length} did not:\n${result.other.join('\n')}`)
  }
} else if (cmd === 'pairs') {
  if (unsorted().length) fail(`${unsorted().length} are not sorted yet: node .orrery/features.mjs sort`)
  if (finalists().length) fail('The last finalists are not grown yet: node .orrery/features.mjs finals')
  if (batch.kind !== 'pairs' || batch.done) draw()    // asked again halfway: the same pairs
  const { list, pairs } = batch
  if (batch.done) { console.log(`${list.length} idea(s) compete, and there is nothing more to compare. Go on with: node .orrery/features.mjs finals`); process.exit(0) }
  const cards = list.map((id, k) => card(get(id), k + 1)), no = id => list.indexOf(id) + 1, wants = taste()
  for (const [k, f] of FILES.entries()) fs.writeFileSync(f, 'Job: choose\n\n' + (wants ? `Where the user wants to go, and what they kept and dropped. Learn what they care about, not which words they like:\n${wants}\n\n` : '')
    + (k ? cards.toReversed() : cards).join('\n\n') + '\n\nPairs\n' + pairs.map((p, n) => `${n + 1}. ${(k ? p.toReversed() : p).map(id => '#' + no(id)).join(' or ')}`).join('\n') + '\n')
  console.log(`${list.length} ideas, ${pairs.length} pairs. ${START}Then save the winner of each pair: node .orrery/features.mjs won 1 "1=7 2=12 ..."`)
} else if (cmd === 'won') {
  const said = Object.fromEntries([...(b ?? '').matchAll(/(\d+)\s*[=:]\s*#?(\d+)/g)].map(m => [m[1], batch.list?.[m[2] - 1]]))
  const wrong = (batch.pairs ?? []).map((p, k) => [k + 1, p]).filter(([n, p]) => !p.includes(said[n])).map(([n]) => n)
  if (batch.kind === 'pairs' && wrong.length) fail('No winner, or one that is not in the pair: ' + wrong.join(', '))
  if (answered('pairs', a, said)) {
    const results = Object.values(batch.answers).flatMap(w => batch.pairs.map((p, k) => ({ win: w[k + 1], lose: p.find(id => id !== w[k + 1]) })))
    append(FILE.matches, ...results)
    const kept = read(FILE.matches).split('\n').filter(Boolean)
    if (kept.length > 5000) fs.writeFileSync(FILE.matches, kept.slice(-4000).join('\n') + '\n')
    save({ ...batch, done: true })
    console.log(`Both agreed on ${batch.pairs.filter((_, k) => batch.answers[1][k + 1] === batch.answers[2][k + 1]).length} of ${batch.pairs.length}. ${batch.stage === 1 ? 'Now the best meet each other: node .orrery/features.mjs pairs' : 'Now: node .orrery/features.mjs finals'}`)
  }
} else if (cmd === 'finals') {
  if (batch.kind !== 'pairs' || !batch.done || batch.stage !== 2) fail('First let them compete: node .orrery/features.mjs pairs')
  if (!batch.picked) {
    const r = ratings(), best = batch.list.map(get).sort((x, y) => (r[y.id] ?? 1) - (r[x.id] ?? 1)), bold = best.filter(i => i.bold)
    const known = best.filter(i => !i.bold).slice(0, PLACES - BOLD)    // a place for a bold one stays empty when there is none
    for (const i of [...known, ...bold.slice(0, PLACES - known.length)]) { append(fileOf(i), { id: i.id, final: true }); i.final = true }
    save({ ...batch, picked: true })
  }
  console.log(finalists().map(i => [i.id, i.bold && 'bold', i.title, i.detail].filter(Boolean).join(' | ')).join('\n\n') || 'No finalist waits to be grown')
} else if (cmd === 'grown') {    // the full story of a finalist: a draft in the bucket, for the validator
  const i = get(a)
  if (!i.final || i.grown) fail(`${a} is ${i.grown ? 'grown already. Change it with: node .orrery/bucket.mjs edit' : 'no finalist'}`)
  const detail = b && opt.product && fs.readFileSync(0, 'utf8').replace(/\s+/g, ' ').trim()
  if (!detail) fail('Use: grown ID "title" --product desktop [--size big], with the story, the way there and the evidence on stdin')
  if (!/https:\/\/\S+/.test(detail)) fail('A feature needs proof from the web, not from memory: put the links you opened in the text')
  if (opt.size && opt.size !== 'big') fail('Size is only for big ideas: --size big')
  // A raw idea leaves the pool here, so its whole line goes to the bucket
  append(`${root}/${BUCKET[who()]}`, { ...(i.pool && { ...i, pool: false }), id: a, title: b, detail, product: opt.product, ...(opt.size && { size: opt.size }), grown: true, compared: false, status: 'draft' })
  console.log(`${a} is a draft in the bucket` + noticed(opt.product))
} else if (cmd === 'invented')    // the same model has the same ideas again each round, unless it knows which are taken
  console.log(all.filter(i => i.source?.startsWith('inventor')).slice(-150).map(i => `- ${i.title}: ${(i.detail ?? '').split('With it: ').at(-1).split(' ').slice(0, 18).join(' ')} ...`).join('\n') || 'Nothing yet')
else if (cmd === 'taste' && a === 'save') {
  const text = fs.readFileSync(0, 'utf8').trim()
  if (!text || text.length > 6000) fail('Give the whole new text on stdin, at most 6000 characters. What you leave out is forgotten, and nobody reads a long one')
  fs.mkdirSync(FILE.shared, { recursive: true })
  if (direction()) fs.copyFileSync(FILE.direction, FILE.direction + '.before')
  fs.writeFileSync(FILE.direction, text + '\n')
  console.log('Saved. The inventors, the judges and the ideas page have it now')
} else if (cmd === 'taste') {
  const words = i => `- ${i.kind}, ${i.title}: ${i.kept ? 'kept' + (i.liked ? ', ' + i.liked : '') : ['skipped', 'later'].includes(i.status) ? i.reason?.replace('The user: ', '') ?? i.status : 'changed'}${i.note ? ` Their note: ${i.note}` : ''}`
  console.log(taste() || 'The user has not reviewed any idea yet')
  if (heard().length) console.log(`\nNot in the direction yet. Work it in, with the whole new text on stdin: node .orrery/features.mjs taste save\n${heard().map(words).join('\n')}`)
}
else if (cmd === 'check') {
  if (a === 'D1' && heard().length) fail(`The user judged ${heard().length} idea(s) since you last wrote down where they want to go. Learn from it first: node .orrery/features.mjs taste`)
  const wait = all.filter(i => i.asked && OPEN.includes(i.status))
  if (a === 'D1' && wait.length) fail(`The user wrote about these, and waits for an answer. Rework each, then: node .orrery/bucket.mjs answer ID "what changed"\n${wait.map(i => `  ${i.id} ${i.title}`).join('\n')}`)
  if (a === 'D10' && !unsorted().length) fail('The pool has nothing new. Put the ideas of the inventors in it: node .orrery/features.mjs add')
  if (a === 'D11' && unsorted().length) fail(`${unsorted().length} are not sorted yet: node .orrery/features.mjs sort`)
  if (a === 'D12' && !(batch.kind === 'pairs' && batch.done && batch.stage === 2)) fail('They have not competed yet: node .orrery/features.mjs pairs')
  if (a === 'D13' && !batch.picked) fail('First choose the finalists: node .orrery/features.mjs finals')
  if (a === 'D13' && finalists().length) fail('Not grown yet: ' + finalists().map(i => `${i.id} ${i.title}`).join(', '))
} else fail('Use: add, sort, sorted, pairs, won, finals, grown, invented or taste')
