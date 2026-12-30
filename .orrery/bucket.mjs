// .orrery/bucket.mjs: the feedback bucket. Lines are only ever added, so no reason is lost.
import fs from 'node:fs'
import os from 'node:os'
import { share } from './sync.mjs'
import { OPEN, combine, everywhere, dir, read, fail, who, items, dirty, unreviewed, reviewLimit, LANES, laneOf, rank, turn, isFull, notCompared, idsOf, waitsFor, newId, fileOf, append, wordsOf } from './lib.mjs'

const STATUS = ['draft', 'new', 'doing', 'later', 'skipped', 'split', 'merged', 'built', 'released', 'done']
const KINDS = ['crash', 'security', 'bug', 'improvement', 'enhancement', 'feature']
const lines = f => read(f).split('\n').filter(Boolean).map(l => JSON.parse(l))
const { args, opt } = wordsOf(process.argv.slice(2)), [cmd, a, b, c] = args
const all = items(), get = id => all.find(i => i.id === id) ?? fail('No item ' + id)
if (opt.kind && !KINDS.includes(opt.kind)) fail('Kind must be one of: ' + KINDS.join(', '))
const priority = p => Math.min(5, Math.max(1, Number(p) || 3))
const canStart = () => all.filter(i => i.status === 'new' && !waitsFor(i, all).length)
// "none" takes the link away
const after = opt.after && (opt.after === 'none' ? '' : idsOf(opt.after).map(id => get(id).id).join(' '))
// What waits for a parked idea would wait forever
const stuck = () => { const ids = idsOf(after).filter(id => ['later', 'skipped'].includes(get(id).status)); return ids.length ? `. It waits for ${ids.join(', ')}, which nobody builds now: set that to new too, or this one never starts` : '' }
const runOf = i => i.run && `${i.run}: ${i.subject}${i.step ? `, ended at ${i.step}` : ''}`
const line = i => [i.id, i.time.slice(0, 16), i.status, i.valid && 'validated', i.size === 'big' && 'big', 'P' + i.priority, i.product, i.kind, 'from ' + i.source, i.title,
  i.detail, i.group && 'group ' + i.group, i.hint && 'hint: ' + i.hint, i.parent && 'part of ' + i.parent, i.into && 'merged into ' + i.into, i.after && 'after ' + i.after, runOf(i),
  i.kept && 'the user wants it', i.scope && 'smaller, says the user, leave out: ' + i.scope, i.note && 'the user notes: ' + i.note, i.reason && `(${i.answered.slice(0, 16)}: ${i.reason})`].filter(Boolean).join(' | ')
// What the user decided on the ideas page stays, until the user changes it there
const held = i => i.held && who() !== 'user' && fail(`The user decided this one: ${i.reason} Only the user opens it again, on the ideas page`)
const ranked = i => i.ranked && who() !== 'user' && opt.priority && priority(opt.priority) !== i.priority && fail(`The user gave ${i.id} priority ${i.priority}. It stays`)
// Why the user drops an idea. The page (.claude/skills/orrery-ideas/view.html) offers the same ones.
const WHY = { useless: 'not useful', feature: 'not a real feature', exists: 'Orrery or another tool already does it', duplicate: 'the same as another idea', direction: 'not our direction',
  cost: 'too big for what it gives', facts: 'the facts are wrong', other: 'another reason' }

if (cmd === 'add') {
  if (!a || !opt.source || !opt.kind || !opt.product)
    fail('Use: add "title" --product desktop --source "GitHub issue 12" --kind feature --priority 2')
  const same = all.find(i => i.title.toLowerCase() === a.toLowerCase())
  if (same) fail('Already there: ' + line(same))
  if (opt.size && opt.size !== 'big') fail('Size is only for big ideas: --size big')
  const parent = opt.parent && get(opt.parent)
  if (opt.kind === 'feature' && who() === 'ideator' && parent?.kind !== 'feature')
    fail('A feature starts in the pool, where it has to pass the four tests and win against others: node .orrery/features.mjs add. Is it really one? See ideas.md')
  if (who() === 'ideator' && isFull(all) && !['crash', 'security', 'feature'].includes(opt.kind) && !opt.size)
    fail('The bucket is full of these. Only features, big ideas, crashes and security problems go in until the builder has caught up')
  const id = newId()
  append(fileOf(opt), { id, time: new Date(), title: a, product: opt.product, detail: opt.detail, source: opt.source, kind: opt.kind,
    priority: priority(opt.priority), parent: opt.parent, after, size: opt.size, status: 'draft' in opt ? 'draft' : 'new' })
  console.log('Added ' + id + stuck())
} else if (cmd === 'set') {
  const i = get(a)
  if (!STATUS.includes(b)) fail('Status must be one of: ' + STATUS.join(', '))
  if (!c) fail('Give a reason')
  held(i); ranked(i)
  if (i.kept && who() === 'ideator' && ['skipped', 'later'].includes(b)) fail('The user wants this one. Only the builder may put it aside, when it cannot be built')
  if (who() === 'ideator' && i.kind === 'feature' && !i.kept && all.find(x => x.id === i.parent)?.status !== 'split') {
    if (b === 'new' && !i.final && !all.some(x => x.final && idsOf(x.after).includes(a))) fail('Only a finalist of the tournament, or what one needs first, becomes a feature to build: node .orrery/features.mjs')
    // The judges and the user say whether people want it. The validator only says whether it can be built, and when
    if (i.final && b === 'later') fail(`A finalist is not parked. Set it to new with a priority that says when, and name what it needs first: edit ${a} --after ID`)
    if (i.final && b === 'skipped' && !opt.breaks) fail('A finalist is refused only when it breaks an invariant or the core vision, or when Orrery does it already: add --breaks "which one, with the file and line"')
  }
  if (b === 'doing') fail('Start a run: run "subject" ' + a)
  if (b === 'merged') fail('Name what it goes into: merge ID ' + a + ' "reason"')
  if (b === 'split' && !all.some(x => x.parent === a)) fail('Add the parts first, with --parent ' + a)
  const at = i.status === 'doing' && JSON.parse(read(dir + '/state-builder.json') || '{}').at    // where it left the run
  append(fileOf(i), { id: a, status: b, reason: c, answered: new Date(), ...(at && { step: at }), ...(opt.breaks && { breaks: opt.breaks }),
    ...(i.status === 'draft' && b === 'new' && { valid: true }), ...(opt.priority && { priority: priority(opt.priority) }) })
  console.log(`${a} is now ${b}`)
} else if (cmd === 'edit') {
  const i = get(a), change = Object.fromEntries(['product', 'kind', 'priority', 'title', 'detail', 'size'].filter(k => opt[k]).map(k => [k, opt[k]]))
  if (after !== undefined) change.after = after
  if (!Object.keys(change).length) fail('Use: edit ID --product "harness, desktop" --kind bug --priority 2 --title "..." --detail "..." --after "ID ID"')
  if (idsOf(after).includes(a)) fail('An item cannot wait for itself')
  if (change.kind === 'feature' && who() === 'ideator' && !i.passed) fail('It has not passed the four tests. Put it in the pool: node .orrery/features.mjs add')
  if (change.size && change.size !== 'big') fail('Size is only for big ideas: --size big. A big idea stays big')
  ranked(i)
  if (change.priority) change.priority = priority(change.priority)
  if (change.kind && change.kind !== i.kind && [change.kind, i.kind].includes('security')) fail('Add it again with --kind security: this text is already in the public file, or must stay out of it')
  append(fileOf(i), { id: a, ...change })
  console.log(a + ' is updated' + stuck())
} else if (cmd === 'merge') {
  const from = args.slice(2, -1), why = args.at(-1), into = get(a)
  if (!from.length || /^F[a-z0-9]{8,}$/.test(why)) fail('Use: merge INTO ID [ID ...] "reason"')
  for (const id of from) {
    if (id === a) fail('An item cannot go into itself')
    if (!['draft', 'new', 'doing'].includes(get(id).status)) fail(`${id} is ${get(id).status}`)
    if (get(id).kind === 'security' && into.kind !== 'security') fail('A security item stays on its own, so nothing private gets public')
  }
  if (!['draft', 'new', 'doing'].includes(into.status)) fail(`${a} is ${into.status}`)
  for (const id of from) append(fileOf(get(id)), { id, status: 'merged', into: a, reason: why, answered: new Date() })
  console.log(`${from.join(', ')} merged into ${a}. Put what must be kept in its text: edit ${a} --detail "..."`)
} else if (cmd === 'group' || cmd === 'alone') {    // what the builder should know when it decides to merge or split
  const hint = args.at(-1), listed = args.slice(1, -1).map(get)
  if (listed.length < (cmd === 'group' ? 2 : 1) || /^F[a-z0-9]{8,}$/.test(hint)) fail('Use: group ID ID [ID ...] "the shared cause, and what would solve them together", or: alone ID [ID ...] "why, or how to split it"')
  for (const i of listed) if (i.status !== 'new') fail(`${i.id} is ${i.status}`)
  // A group that has one of them grows, so an idea of today joins the group of last week
  const old = listed.find(i => i.group)?.group, group = cmd === 'group' ? old ?? 'G' + Date.now().toString(36) : null
  const members = cmd === 'group' ? [...new Set([...listed, ...all.filter(i => old && i.group === old && i.status === 'new')])] : listed
  if (members.some(i => i.kind === 'security') && members.some(i => i.kind !== 'security')) fail('Security problems go only with each other, in a command of their own, so nothing private gets public')
  for (const i of members) append(fileOf(i), { id: i.id, group, hint, compared: true })
  console.log(group ? `${group} holds ${members.map(i => i.id).join(', ')}` : `${members.length} compared`)
} else if (cmd === 'compare') {    // the whole bucket on one page: short lines, the new ones first, then group by group
  const short = i => [i.id, 'P' + i.priority, i.product, i.kind, i.size === 'big' && 'big', i.title, i.hint && 'hint: ' + i.hint].filter(Boolean).join(' | ')
  const open = all.filter(i => i.status === 'new' && i.compared), fresh = notCompared(all)
  const groups = Object.entries(Object.groupBy(open, i => i.group || 'Alone')).sort(([x], [y]) => (x === 'Alone') - (y === 'Alone'))
  console.log([`Not compared yet (${fresh.length}):`, ...fresh.map(short), ...groups.flatMap(([g, l]) => ['', g + ':', ...l.map(short)])].join('\n'))
} else if (cmd === 'run') {
  const ids = args.slice(2)
  if (!a || !ids.length) fail('Use: run "subject" ID [ID ...]')
  const busy = all.filter(i => i.status === 'doing')
  if (busy.length) fail('One run at a time. Finish this one first:\n' + busy.map(line).join('\n'))
  const wait = unreviewed()
  if (wait.length >= reviewLimit()) fail(`${wait.length} runs wait for the user's review: ${wait.join(', ')}`)
  if (dirty()) fail('A run starts from a clean folder, so that its commit holds only that run. Put these aside with: git stash -u -m "leftovers", and tell the user:\n' + dirty())
  if (ids.length > 5) fail('At most five items in a run')
  if (ids.length > 1 && ids.some(id => get(id).kind === 'crash' || get(id).kind === 'security')) fail('A crash or a security problem runs alone')
  for (const i of ids.map(get)) {
    if (i.status !== 'new') fail(`${i.id} is ${i.status}`)
    const open = waitsFor(i, all).filter(id => !ids.includes(id))
    if (open.length) fail(`${i.id} waits for ${open.join(', ')}`)
  }
  // The first item says what the run is about. A crash never waits for its turn.
  const first = get(ids[0]), { lane } = turn(canStart(), all)
  if (first.kind !== 'crash' && lane && laneOf(first, all) !== lane) fail(`It is the turn of ${LANES[lane]}. Start with one of those: next 15. Others may join it as items 2 to 5`)
  const run = 'run' + (Math.max(0, ...all.map(i => Number(i.run?.slice(3)) || 0)) + 1)
  for (const i of ids.map(get)) append(fileOf(i), { id: i.id, status: 'doing', run, subject: a, lane: laneOf(first, all), started: new Date(), step: null })
  console.log(`${run} started with ${ids.length} item(s)`)
} else if (cmd === 'next') {
  const ready = canStart(), { lane, wanted } = turn(ready, all)
  if (lane) console.log(`The turn of ${LANES[lane]}: the first item of the run is one of them.` + (lane !== wanted ? ` It would be the turn of ${LANES[wanted]}, but none is ready.` : ''))
  const shown = ready.sort(rank(lane, all)).slice(0, Number(a) || 1), [first] = shown
  console.log(shown.map(line).join('\n') || 'Nothing to work on')
  const mates = first?.group ? all.filter(i => i.group === first.group && i.status === 'new' && i !== first) : []
  if (mates.length) console.log(`\nIn the same group as the first one:\n` + mates.map(line).join('\n'))
  // A parked feature has its own way back: it competes in each round for features
  const awake = all.filter(i => i.status === 'later' && i.kind !== 'feature' && !i.held && i.after && !waitsFor(i, all).length)
  if (awake.length) console.log('\nPut aside until something else was built, and that is done now. Set them to new, unless another reason still holds:\n' + awake.map(line).join('\n'))
} else if (cmd === 'review') {    // what the user decided on the ideas page. The guard refuses it when the user is not here
  if (!a) fail('Use: review FILE [FILE ...], the files that Export on the ideas page saved')
  const now = combine(everywhere()), text = t => t === undefined || (typeof t === 'string' && t.length <= 2000), one = t => t?.replace(/\s+/g, ' ').trim() || undefined
  // Read everything before anything is written, so a bad file changes nothing
  const reviews = args.slice(1).map(f => {
    let r; try { r = JSON.parse(read(f.replace(/^~(?=[\\/])/, () => os.homedir()))) } catch { fail(`${f} is not there, or is not a review`) }
    if (typeof r?.made !== 'string' || !Array.isArray(r.changes)) fail(f + ' is not a review')
    for (const c of r.changes) if (!c || !/^F[a-z0-9]+$/.test(c.id) || ![undefined, 'keep', 'drop', 'later'].includes(c.verdict) || (c.verdict === 'drop' && !Object.hasOwn(WHY, c.why))
      || ![undefined, 1, 2, 3, 4, 5].includes(c.priority) || ![c.comment, c.scope, c.note].every(text)) fail(`${f} has a change this script does not know: ${JSON.stringify(c)}`)
    return r
  })
  const left = [], done = {}
  for (const { made, changes } of reviews.sort((x, y) => x.made < y.made ? -1 : 1)) for (const c of changes) {
    const i = now.find(i => i.id === c.id), said = one(c.comment)
    if (!i || !OPEN.includes(i.status)) { left.push(`  ${c.id} ${i ? `is ${i.status} by now: ${i.title}` : 'is in no bucket of this computer'}`); continue }
    if (i.review >= made) { left.push(`  ${c.id} was saved before: ${i.title}`); continue }
    const o = { id: c.id, review: made,
      ...(c.verdict === 'keep' && { status: 'new', valid: true, kept: true, held: false, ...(i.status !== 'new' && { reason: 'The user wants it.', answered: new Date() }) }),
      ...(c.verdict === 'drop' && { status: 'skipped', kept: false, held: true, why: c.why, reason: `The user: ${WHY[c.why]}.${said ? ' ' + said : ''}`, answered: new Date() }),
      ...(c.verdict === 'later' && { status: 'later', kept: false, held: true, reason: `The user: not now.${said ? ' It waits for: ' + said : ''}`, answered: new Date() }),
      ...(c.priority && { priority: c.priority, ranked: true }), ...(one(c.scope) && { scope: one(c.scope) }), ...(one(c.note) && !i.note?.includes(one(c.note)) && { note: [i.note, one(c.note)].filter(Boolean).join(' / ') }) }
    append(fileOf(i), o); Object.assign(i, o)
    const what = c.verdict ? { keep: 'kept', drop: 'dropped', later: 'for later' }[c.verdict] : 'changed'
    done[what] = (done[what] ?? 0) + 1
  }
  console.log('Saved: ' + (Object.entries(done).map(([w, n]) => `${n} ${w}`).join(', ') || 'nothing') + (left.length ? `\nNot changed:\n${left.join('\n')}` : ''))
  const often = Object.entries(Object.groupBy(now.filter(i => i.why && i.status === 'skipped'), i => i.why)).filter(([w, l]) => w !== 'other' && l.length >= 5)
  if (often.length) console.log('Dropped often for one reason. Look less for these, and propose a rule: ' + often.map(([w, l]) => `${WHY[w]} (${l.length})`).join(', '))
  if (Object.keys(done).length && who() === 'ideator') share('D8')    // the builder reads them from main
} else if (cmd === 'list') {
  console.log(all.filter(i => a === 'raw' ? i.status === a : !i.pool && (!a || i.status === a)).map(line).join('\n') || 'Empty')
} else if (cmd === 'scanned') {
  if (!a) console.log(lines(dir + '/scans.jsonl').map(s => `${s.time.slice(0, 16)} | ${s.part}`).join('\n') || 'Nothing yet')
  else append(dir + '/scans.jsonl', { time: new Date(), part: a })
} else fail('Use: add, set, edit, merge, group, alone, compare, run, next, list or scanned. For the user: review FILE')
