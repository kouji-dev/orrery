// .orrery/bucket.mjs: the feedback bucket. Lines are only ever added, so no reason is lost.
import fs from 'node:fs'
import { dir, root, read, fail, FILE, items, git, loopBranch } from './lib.mjs'

const STATUS = ['draft', 'new', 'doing', 'later', 'skipped', 'split', 'built', 'released', 'done']
const lines = f => read(f).split('\n').filter(Boolean).map(l => JSON.parse(l))
const append = (f, o) => fs.appendFileSync(f, JSON.stringify(o) + '\n')
const args = [], opt = {}
for (let a = process.argv.slice(2), i = 0; i < a.length; i++)
  a[i] === '--draft' ? opt.draft = true : a[i].startsWith('--') ? opt[a[i].slice(2)] = a[++i] : args.push(a[i])
const [cmd, a, b, c] = args
const urgent = i => ['crash', 'security'].includes(i.kind) ? 0 : 1
const line = i => [i.id, i.time.slice(0, 16), i.status, i.valid && 'validated', 'P' + i.priority, i.kind, 'from ' + i.source, i.title,
  i.detail, i.parent && 'part of ' + i.parent, i.after && 'after ' + i.after,
  i.reason && `(${i.answered.slice(0, 16)}: ${i.reason})`].filter(Boolean).join(' | ')

// Save the validated ideas to product/ideas.md on the loop branch, without touching the current branch
function publish(message) {
  const cell = t => String(t ?? '').replace(/\s+/g, ' ').replaceAll('|', '/')
  const text = '# Validated ideas\n\nWritten by the ideator. Do not edit.\n\n| Added | Priority | Idea | Why it is worth it | Status |\n|---|---|---|---|---|\n'
    + items().filter(i => i.valid).map(i =>
      `| ${i.time.slice(0, 10)} | ${i.priority} | ${cell(i.title)} | ${cell(i.detail)} | ${i.status} |\n`).join('')
  const path = 'product/ideas.md', env = { ...process.env, GIT_INDEX_FILE: dir + '/ideas-index' }
  for (let t = 1; ; t++) try {
    const branch = loopBranch(), ref = 'refs/heads/' + branch, old = git(['rev-parse', ref])
    const blob = git(['hash-object', '-w', '--stdin'], { input: text }), entry = `100644,${blob},${path}`
    git(['read-tree', old], { env })
    git(['update-index', '--add', '--cacheinfo', entry], { env })
    const commit = git(['commit-tree', git(['write-tree'], { env }), '-p', old, '-m', message])
    git(['update-ref', ref, commit, old])    // refused if the branch moved meanwhile, then we try again
    let here = ''
    try { here = git(['symbolic-ref', '--short', '-q', 'HEAD']) } catch {}
    if (here === branch) { git(['update-index', '--add', '--cacheinfo', entry]); fs.writeFileSync(`${root}/${path}`, text) }
    return console.log(`Saved to ${path} on ${branch}`)
  } catch (e) {
    if (t === 4) return console.log('In the bucket, but not saved to the loop branch: ' + (e.stderr || e.message).trim())
  }
}

if (cmd === 'add') {
  if (!a || !opt.source || !opt.kind) fail('Use: add "title" --source "GitHub issue 12" --kind feature --priority 2')
  const all = items(), has = id => all.some(i => i.id === id)
  const same = all.find(i => i.title.toLowerCase() === a.toLowerCase())
  if (same) fail('Already there: ' + line(same))
  for (const k of ['parent', 'after']) if (opt[k] && !has(opt[k])) fail('No item ' + opt[k])
  const id = 'F' + Date.now().toString(36) + Math.random().toString(36).slice(2, 4)
  append(FILE.bucket, { id, time: new Date(), title: a, detail: opt.detail, source: opt.source, kind: opt.kind,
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
  append(FILE.bucket, { id: a, status: b, reason: c, answered: new Date(),
    ...(i.status === 'draft' && b === 'new' && { valid: true }),
    ...(opt.priority && { priority: Number(opt.priority) }) })
  console.log(`${a} is now ${b}`)
  if (i.valid || (i.status === 'draft' && b === 'new')) publish(`${b === 'new' ? 'Add idea' : 'Idea ' + b}: ${i.title}`)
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
} else fail('Use: add, set, next, list or scanned')
