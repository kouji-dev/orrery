// node .claude/skills/orrery-ideas/view.mjs [port]: shows the loops and their ideas at http://localhost:4500. It only reads files.
// It looks in every worktree of this clone, so one page shows both loops.
import http from 'node:http'
import fs from 'node:fs'
import path from 'node:path'
import { root, read, texts, combine, stamped, parse, git, quiet, mergedRuns, laneOf, turn, reviewLimit, BUCKET, LOOPS } from '../../../.orrery/lib.mjs'

const port = Number(process.argv[2]) || 4500
const worktrees = () => (quiet(() => git('worktree', 'list', '--porcelain')) ?? '').split('\n\n').filter(Boolean).map(w => ({
  dir: w.match(/^worktree (.*)$/m)?.[1], branch: w.match(/^branch refs\/heads\/(.*)$/m)?.[1] })).filter(w => w.dir && fs.existsSync(w.dir))

/** The bucket of every worktree as one: a line that several hold counts once. */
function bucket(trees) {
  const all = texts()
  for (const [by, file] of Object.entries(BUCKET))
    all[by] = [...new Set([read(`${root}/${file}`), ...trees.map(w => read(path.join(w.dir, file)))].join('\n').split('\n').filter(Boolean))].join('\n')
  return all
}

/** Where an idea stands, for the person who reads it. */
function group(i, all, merged) {
  if (i.status === 'doing') return 'building'
  if (i.status === 'built') return merged.has(i.run) ? 'closed' : 'review'
  if (i.status === 'new') return 'next'
  return { draft: 'draft', later: 'later' }[i.status] ?? 'closed'
}

function data() {
  const trees = worktrees(), lines = bucket(trees), all = combine(lines)
  const merged = all.some(i => i.status === 'built') ? mergedRuns() : new Set()
  const history = Object.groupBy(Object.values(lines).flatMap(stamped).sort((x, y) => x.at < y.at ? -1 : 1), l => l.id)
  const finished = id => { const i = all.find(x => x.id === id); return i?.into ? finished(i.into) : ['built', 'released', 'done'].includes(i?.status) }
  const { lane } = turn(all.filter(i => i.status === 'new' && (!i.after || finished(i.after))), all), later = i => i.kind === 'crash' ? 0 : laneOf(i, all) === lane ? 1 : 2
  const items = all.map(i => ({ ...i, group: group(i, all, merged), history: history[i.id],
    waits: i.after && !finished(i.after) ? i.after : undefined }))
    .sort((x, y) => (x.waits ? 1 : 0) - (y.waits ? 1 : 0) || later(x) - later(y) || x.priority - y.priority || (y.size === 'big') - (x.size === 'big') || x.time.localeCompare(y.time))
  const loops = Object.keys(LOOPS).map(name => {
    const found = trees.map(w => ({ ...w, s: JSON.parse(read(path.join(w.dir, `.orrery/state-${name}.json`)) || 'null') })).filter(w => w.s)
    const w = found.find(f => f.s.on) ?? found[0]
    if (!w) return { name }
    const log = read(path.join(w.dir, '.orrery/log.jsonl')).split('\n').filter(l => l.includes(`"loop":"${name}"`))
    const step = quiet(() => parse(read(path.join(w.dir, '.orrery/workflow.md'))))?.[w.s.at]
    return { name, on: w.s.on, at: w.s.at, text: step?.text, stage: step?.stage, dir: w.dir, branch: w.branch, rests: w.s.restUntil > Date.now(),
      last: log.length ? JSON.parse(log.at(-1)) : undefined }
  })
  return { items, loops, limit: reviewLimit(),
    questions: trees.map(w => ({ dir: w.dir, text: read(path.join(w.dir, 'product/approvals.md')).trim() })).filter(q => q.text),
    scans: trees.flatMap(w => read(path.join(w.dir, '.orrery/scans.jsonl')).split('\n').filter(Boolean).map(l => JSON.parse(l))).sort((x, y) => x.time < y.time ? 1 : -1) }
}

const PAGES = { '/': ['text/html', import.meta.dirname + '/view.html'], '/tokens.css': ['text/css', root + '/ui/styles/tokens.css'] }
http.createServer((req, res) => {
  // Private security items are shown too, so only this computer may ask, and only by this name
  if (![`localhost:${port}`, `127.0.0.1:${port}`].includes(req.headers.host)) return res.writeHead(403).end()
  try {
    const page = PAGES[req.url]
    if (!page && req.url !== '/data') return res.writeHead(404).end()
    const body = page ? fs.readFileSync(page[1]) : JSON.stringify(data())
    res.writeHead(200, { 'content-type': (page?.[0] ?? 'application/json') + '; charset=utf-8', 'cache-control': 'no-store' }).end(body)
  } catch (e) { res.writeHead(500).end(e.message) }
}).on('error', e => { console.error(e.code === 'EADDRINUSE' ? `Port ${port} is taken. Try: node .claude/skills/orrery-ideas/view.mjs ${port + 1}` : e.message); process.exit(1) })
  .listen(port, '127.0.0.1', () => console.log(`Open http://localhost:${port}`))
