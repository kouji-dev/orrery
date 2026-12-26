// node .claude/skills/orrery-ideas/view.mjs [port]: shows the loops and their ideas at http://localhost:4500. It only reads files.
import http from 'node:http'
import fs from 'node:fs'
import { dir, read, items, FILE, LOOPS } from '../../../.orrery/lib.mjs'

const port = Number(process.argv[2]) || 4500
const lines = f => read(f).split('\n').filter(Boolean).map(l => JSON.parse(l))
const data = () => {
  const log = lines(dir + '/log.jsonl')
  // The bucket only grows, so its lines are the history of each item
  const history = Object.groupBy([...lines(FILE.bucket), ...lines(FILE.security)], l => l.id)
  return { items: items().map(i => ({ ...i, history: history[i.id] })), scans: lines(dir + '/scans.jsonl'),
    loops: Object.keys(LOOPS).filter(l => read(`${dir}/state-${l}.json`)).map(l =>
      ({ name: l, ...JSON.parse(read(`${dir}/state-${l}.json`)), last: log.filter(x => x.loop === l).at(-1) })) }
}

http.createServer((req, res) => {
  // Private security items are shown too, so only this computer may ask, and only by this name
  if (![`localhost:${port}`, `127.0.0.1:${port}`].includes(req.headers.host)) return res.writeHead(403).end()
  try {
    const json = req.url === '/data'
    if (!json && req.url !== '/') return res.writeHead(404).end()
    const body = json ? JSON.stringify(data()) : fs.readFileSync(import.meta.dirname + '/view.html')
    res.writeHead(200, { 'content-type': json ? 'application/json' : 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(body)
  } catch (e) { res.writeHead(500).end(e.message) }
}).on('error', e => { console.error(e.code === 'EADDRINUSE' ? `Port ${port} is taken. Try: node .claude/skills/orrery-ideas/view.mjs ${port + 1}` : e.message); process.exit(1) })
  .listen(port, '127.0.0.1', () => console.log(`Open http://localhost:${port}`))
