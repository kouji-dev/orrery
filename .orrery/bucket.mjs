// .orrery/bucket.mjs: the feedback bucket. Lines are only ever added, so no reason is lost.
import fs from 'node:fs'
import { dir, root, read, fail, FILE, items } from './lib.mjs'

const STATUS = ['draft', 'new', 'doing', 'later', 'skipped', 'split', 'built', 'released', 'done']
const lines = f => read(f).split('\n').filter(Boolean).map(l => JSON.parse(l))
const append = (f, o) => fs.appendFileSync(f, JSON.stringify(o) + '\n')
// The bucket is in git and may be public. Security problems go to a file git ignores.
const fileOf = kind => kind === 'security' ? FILE.security : FILE.bucket
const args = [], opt = {}
for (let a = process.argv.slice(2), i = 0; i < a.length; i++)
  a[i] === '--draft' ? opt.draft = true : a[i].startsWith('--') ? opt[a[i].slice(2)] = a[++i] : args.push(a[i])
const [cmd, a, b, c] = args
const urgent = i => ['crash', 'security'].includes(i.kind) ? 0 : 1
const line = i => [i.id, i.time.slice(0, 16), i.status, i.valid && 'validated', 'P' + i.priority, i.product, i.kind, 'from ' + i.source, i.title,
  i.detail, i.parent && 'part of ' + i.parent, i.after && 'after ' + i.after,
  i.reason && `(${i.answered.slice(0, 16)}: ${i.reason})`].filter(Boolean).join(' | ')

// Write the validated ideas to product/ideas.md in the current branch. The user commits it.
function publish() {
  const cell = t => String(t ?? '').replace(/\s+/g, ' ').replaceAll('|', '/')
  const text = '# Validated ideas\n\nWritten by the ideator. Do not edit.\n\n| Added | Priority | Product | Idea | Why it is worth it | Status |\n|---|---|---|---|---|---|\n'
    + items().filter(i => i.valid).map(i =>
      `| ${i.time.slice(0, 10)} | ${i.priority} | ${cell(i.product)} | ${cell(i.title)} | ${cell(i.detail)} | ${i.status} |\n`).join('')
  fs.writeFileSync(root + '/product/ideas.md', text)
  console.log('Saved to product/ideas.md')
}

if (cmd === 'add') {
  if (!a || !opt.source || !opt.kind || !opt.product)
    fail('Use: add "title" --product desktop --source "GitHub issue 12" --kind feature --priority 2')
  const all = items(), has = id => all.some(i => i.id === id)
  const same = all.find(i => i.title.toLowerCase() === a.toLowerCase())
  if (same) fail('Already there: ' + line(same))
  for (const k of ['parent', 'after']) if (opt[k] && !has(opt[k])) fail('No item ' + opt[k])
  const id = 'F' + Date.now().toString(36) + Math.random().toString(36).slice(2, 4)
  append(fileOf(opt.kind), { id, time: new Date(), title: a, product: opt.product, detail: opt.detail, source: opt.source, kind: opt.kind,
    priority: Math.min(5, Math.max(1, Number(opt.priority) || 3)), parent: opt.parent, after: opt.after,
    status: 'draft' in opt ? 'draft' : 'new' })
  console.log('Added ' + id)
} else if (cmd === 'set') {
  const all = items(), i = all.find(i => i.id === a)
  if (!i) fail('No item ' + a)
  if (!STATUS.includes(b)) fail('Status must be one of: ' + STATUS.join(', '))
  if (!c) fail('Give a reason')
  const busy = all.find(x => x.status === 'doing' && x.id !== a)
  if (b === 'doing' && busy) fail('One feature at a time. Finish this first: ' + line(busy))
  if (b === 'split' && !all.some(x => x.parent === a)) fail('Add the parts first, with --parent ' + a)
  append(fileOf(i.kind), { id: a, status: b, reason: c, answered: new Date(),
    ...(i.status === 'draft' && b === 'new' && { valid: true }),
    ...(opt.priority && { priority: Number(opt.priority) }) })
  console.log(`${a} is now ${b}`)
  if (i.valid || (i.status === 'draft' && b === 'new')) publish()
} else if (cmd === 'product') {
  const i = items().find(i => i.id === a)
  if (!i || !b) fail('Use: product ID "harness, desktop"')
  append(fileOf(i.kind), { id: a, product: b })
  console.log(`${a} is for ${b}`)
  if (i.valid) publish()
} else if (cmd === 'next') {
  const all = items(), built = id => ['built', 'released', 'done'].includes(all.find(i => i.id === id)?.status)
  const [n] = all.filter(i => i.status === 'new' && (!i.after || built(i.after)))
    .sort((x, y) => urgent(x) - urgent(y) || x.priority - y.priority || x.time.localeCompare(y.time))
  console.log(n ? line(n) : 'Nothing to work on')
} else if (cmd === 'list') {
  console.log(items().filter(i => !a || i.status === a).map(line).join('\n') || 'Empty')
} else if (cmd === 'scanned') {
  if (!a) console.log(lines(dir + '/scans.jsonl').map(s => `${s.time.slice(0, 16)} | ${s.part}`).join('\n') || 'Nothing yet')
  else append(dir + '/scans.jsonl', { time: new Date(), part: a })
} else fail('Use: add, set, product, next, list or scanned')
