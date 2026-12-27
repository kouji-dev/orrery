// .orrery/bucket.mjs: the feedback bucket. Lines are only ever added, so no reason is lost.
import fs from 'node:fs'
import { dir, root, read, fail, FILE, BUCKET, who, items, dirty, unreviewed, reviewLimit, LANES, laneOf, turn, isFull, notCompared } from './lib.mjs'

const STATUS = ['draft', 'new', 'doing', 'later', 'skipped', 'split', 'merged', 'built', 'released', 'done']
const KINDS = ['crash', 'security', 'bug', 'improvement', 'enhancement', 'feature']
const lines = f => read(f).split('\n').filter(Boolean).map(l => JSON.parse(l))
const append = (f, o) => { fs.mkdirSync(FILE.shared, { recursive: true }); fs.appendFileSync(f, JSON.stringify({ ...o, at: new Date() }) + '\n') }
// The bucket is in git and may be public. Security problems go to a file that never leaves the git folder.
const fileOf = kind => kind === 'security' ? FILE.security : `${root}/${BUCKET[who()]}`
const args = [], opt = {}
for (let a = process.argv.slice(2), i = 0; i < a.length; i++)
  a[i] === '--draft' ? opt.draft = true : a[i].startsWith('--') ? opt[a[i].slice(2)] = a[++i] : args.push(a[i])
const [cmd, a, b, c] = args
const all = items(), get = id => all.find(i => i.id === id) ?? fail('No item ' + id)
if (opt.kind && !KINDS.includes(opt.kind)) fail('Kind must be one of: ' + KINDS.join(', '))
const priority = p => Math.min(5, Math.max(1, Number(p) || 3))
// Best first: a crash, then the lane whose turn it is, then priority, and a big idea before a small one
const rank = lane => (x, y) => (y.kind === 'crash') - (x.kind === 'crash') || (laneOf(y, all) === lane) - (laneOf(x, all) === lane)
  || x.priority - y.priority || (y.size === 'big') - (x.size === 'big') || x.time.localeCompare(y.time)
const canStart = () => all.filter(i => i.status === 'new' && (!i.after || finished(i.after)))
// What an item waits for is finished, also when that was merged into another one
const finished = id => { const i = all.find(i => i.id === id); return i?.into ? finished(i.into) : ['built', 'released', 'done'].includes(i?.status) }
const runOf = i => i.run && `${i.run}: ${i.subject}${i.step ? `, ended at ${i.step}` : ''}`
const line = i => [i.id, i.time.slice(0, 16), i.status, i.valid && 'validated', i.size === 'big' && 'big', 'P' + i.priority, i.product, i.kind, 'from ' + i.source, i.title,
  i.detail, i.group && 'group ' + i.group, i.hint && 'hint: ' + i.hint, i.parent && 'part of ' + i.parent, i.into && 'merged into ' + i.into, i.after && 'after ' + i.after, runOf(i),
  i.reason && `(${i.answered.slice(0, 16)}: ${i.reason})`].filter(Boolean).join(' | ')

if (cmd === 'add') {
  if (!a || !opt.source || !opt.kind || !opt.product)
    fail('Use: add "title" --product desktop --source "GitHub issue 12" --kind feature --priority 2')
  const same = all.find(i => i.title.toLowerCase() === a.toLowerCase())
  if (same) fail('Already there: ' + line(same))
  if (opt.size && opt.size !== 'big') fail('Size is only for big ideas: --size big')
  if (opt.kind === 'feature' && who() === 'ideator' && !opt.parent && !/https:\/\/\S+/.test(opt.detail ?? ''))
    fail('A feature needs proof from the web, not from memory: put the links you opened in --detail')
  for (const k of ['parent', 'after']) if (opt[k]) get(opt[k])
  if (who() === 'ideator' && isFull(all) && !['crash', 'security'].includes(opt.kind) && laneOf(opt, all) !== 'features')
    fail('The bucket is full of these. Only features, big ideas, crashes and security problems go in until the builder has caught up')
  const id = 'F' + Date.now().toString(36) + Math.random().toString(36).slice(2, 4)
  append(fileOf(opt.kind), { id, time: new Date(), title: a, product: opt.product, detail: opt.detail, source: opt.source, kind: opt.kind,
    priority: priority(opt.priority), parent: opt.parent, after: opt.after, size: opt.size, status: 'draft' in opt ? 'draft' : 'new' })
  console.log('Added ' + id)
} else if (cmd === 'set') {
  const i = get(a)
  if (!STATUS.includes(b)) fail('Status must be one of: ' + STATUS.join(', '))
  if (!c) fail('Give a reason')
  if (b === 'doing') fail('Start a run: run "subject" ' + a)
  if (b === 'merged') fail('Name what it goes into: merge ID ' + a + ' "reason"')
  if (b === 'split' && !all.some(x => x.parent === a)) fail('Add the parts first, with --parent ' + a)
  const at = i.status === 'doing' && JSON.parse(read(dir + '/state-builder.json') || '{}').at    // where it left the run
  append(fileOf(i.kind), { id: a, status: b, reason: c, answered: new Date(), ...(at && { step: at }),
    ...(i.status === 'draft' && b === 'new' && { valid: true }), ...(opt.priority && { priority: priority(opt.priority) }) })
  console.log(`${a} is now ${b}`)
} else if (cmd === 'edit') {
  const i = get(a), change = Object.fromEntries(['product', 'kind', 'priority', 'title', 'detail', 'size'].filter(k => opt[k]).map(k => [k, opt[k]]))
  if (!Object.keys(change).length) fail('Use: edit ID --product "harness, desktop" --kind bug --priority 2 --title "..." --detail "..."')
  if (change.size && change.size !== 'big') fail('Size is only for big ideas: --size big. A big idea stays big')
  if (change.priority) change.priority = priority(change.priority)
  if (change.kind && change.kind !== i.kind && [change.kind, i.kind].includes('security')) fail('Add it again with --kind security: this text is already in the public file, or must stay out of it')
  append(fileOf(i.kind), { id: a, ...change })
  console.log(a + ' is updated')
} else if (cmd === 'merge') {
  const from = args.slice(2, -1), why = args.at(-1), into = get(a)
  if (!from.length || /^F[a-z0-9]{8,}$/.test(why)) fail('Use: merge INTO ID [ID ...] "reason"')
  for (const id of from) {
    if (id === a) fail('An item cannot go into itself')
    if (!['draft', 'new', 'doing'].includes(get(id).status)) fail(`${id} is ${get(id).status}`)
    if (get(id).kind === 'security' && into.kind !== 'security') fail('A security item stays on its own, so nothing private gets public')
  }
  if (!['draft', 'new', 'doing'].includes(into.status)) fail(`${a} is ${into.status}`)
  for (const id of from) append(fileOf(get(id).kind), { id, status: 'merged', into: a, reason: why, answered: new Date() })
  console.log(`${from.join(', ')} merged into ${a}. Put what must be kept in its text: edit ${a} --detail "..."`)
} else if (cmd === 'group' || cmd === 'alone') {    // what the builder should know when it decides to merge or split
  const hint = args.at(-1), listed = args.slice(1, -1).map(get)
  if (listed.length < (cmd === 'group' ? 2 : 1) || /^F[a-z0-9]{8,}$/.test(hint)) fail('Use: group ID ID [ID ...] "the shared cause, and what would solve them together", or: alone ID [ID ...] "why, or how to split it"')
  for (const i of listed) if (i.status !== 'new') fail(`${i.id} is ${i.status}`)
  // A group that has one of them grows, so an idea of today joins the group of last week
  const old = listed.find(i => i.group)?.group, group = cmd === 'group' ? old ?? 'G' + Date.now().toString(36) : null
  const members = cmd === 'group' ? [...new Set([...listed, ...all.filter(i => old && i.group === old && i.status === 'new')])] : listed
  if (members.some(i => i.kind === 'security') && members.some(i => i.kind !== 'security')) fail('Security problems go only with each other, in a command of their own, so nothing private gets public')
  for (const i of members) append(fileOf(i.kind), { id: i.id, group, hint, compared: true })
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
    if (i.after && !finished(i.after) && !ids.includes(i.after)) fail(`${i.id} waits for ${i.after}`)
  }
  // The first item says what the run is about. A crash never waits for its turn.
  const first = get(ids[0]), { lane } = turn(canStart(), all)
  if (first.kind !== 'crash' && lane && laneOf(first, all) !== lane) fail(`It is the turn of ${LANES[lane]}. Start with one of those: next 15. Others may join it as items 2 to 5`)
  const run = 'run' + (Math.max(0, ...all.map(i => Number(i.run?.slice(3)) || 0)) + 1)
  for (const i of ids.map(get)) append(fileOf(i.kind), { id: i.id, status: 'doing', run, subject: a, lane: laneOf(first, all), started: new Date(), step: null })
  console.log(`${run} started with ${ids.length} item(s)`)
} else if (cmd === 'next') {
  const ready = canStart(), { lane, wanted } = turn(ready, all)
  if (lane) console.log(`The turn of ${LANES[lane]}: the first item of the run is one of them.` + (lane !== wanted ? ` It would be the turn of ${LANES[wanted]}, but none is ready.` : ''))
  const shown = ready.sort(rank(lane)).slice(0, Number(a) || 1), [first] = shown
  console.log(shown.map(line).join('\n') || 'Nothing to work on')
  const mates = first?.group ? all.filter(i => i.group === first.group && i.status === 'new' && i !== first) : []
  if (mates.length) console.log(`\nIn the same group as the first one:\n` + mates.map(line).join('\n'))
} else if (cmd === 'list') {
  console.log(all.filter(i => !a || i.status === a).map(line).join('\n') || 'Empty')
} else if (cmd === 'scanned') {
  if (!a) console.log(lines(dir + '/scans.jsonl').map(s => `${s.time.slice(0, 16)} | ${s.part}`).join('\n') || 'Nothing yet')
  else append(dir + '/scans.jsonl', { time: new Date(), part: a })
} else fail('Use: add, set, edit, merge, group, alone, compare, run, next, list or scanned')
