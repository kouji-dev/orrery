// node .claude/skills/orrery-ideas/view.mjs [port]: shows the loops and their ideas at http://localhost:4500. It only reads files.
// It looks in every worktree of this clone, so one page shows both loops.
import http from 'node:http'
import fs from 'node:fs'
import path from 'node:path'
import { root, read, combine, everywhere, worktrees, stamped, parse, quiet, mergedRuns, rank, turn, waitsFor, LOOPS } from '../../../.orrery/lib.mjs'

const port = Number(process.argv[2]) || 4500

/** Where an idea stands, for the person who reads it. */
function group(i, merged) {
  if (i.status === 'doing') return 'building'
  if (i.status === 'built') return merged.has(i.run) ? 'closed' : 'review'
  if (i.status === 'new') return i.grown && !i.review ? 'short' : 'next'    // short: it won its round, and the user has not judged it yet
  return { draft: 'draft', later: 'later' }[i.status] ?? 'closed'
}

function data() {
  const trees = worktrees(), lines = everywhere(trees), all = combine(lines).filter(i => !i.pool)    // raw ideas are nothing to look at yet
  const merged = all.some(i => i.status === 'built') ? mergedRuns() : new Set()
  const history = Object.groupBy(Object.values(lines).flatMap(stamped).sort((x, y) => x.at < y.at ? -1 : 1), l => l.id)
  const items = all.map(i => ({ ...i, group: group(i, merged), history: history[i.id], waits: waitsFor(i, all) }))
  const best = rank(turn(items.filter(i => i.status === 'new' && !i.waits.length), all).lane, all)
  items.sort((x, y) => !!x.waits.length - !!y.waits.length || best(x, y))
  const loops = Object.keys(LOOPS).map(name => {
    const found = trees.map(w => ({ ...w, s: JSON.parse(read(path.join(w.dir, `.orrery/state-${name}.json`)) || 'null') })).filter(w => w.s)
    const w = found.find(f => f.s.on) ?? found[0]
    if (!w) return { name }
    const log = read(path.join(w.dir, '.orrery/log.jsonl')).split('\n').filter(l => l.includes(`"loop":"${name}"`))
    const step = quiet(() => parse(read(path.join(w.dir, '.orrery/workflow.md'))))?.[w.s.at]
    return { name, on: w.s.on, at: w.s.at, text: step?.text, stage: step?.stage, dir: w.dir, branch: w.branch, rests: w.s.restUntil > Date.now(),
      last: log.length ? JSON.parse(log.at(-1)) : undefined }
  })
  return { items, loops,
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
