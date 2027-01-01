// .orrery/loop/index.mjs: two short lists, so that no session reads a whole large file to find where something is.
//   ideas.idx: every idea that is not closed. map.md: every docs page, decision, crate, package and board, with its path and lines
import fs from 'node:fs'
import { read, items } from '../lib.mjs'
import { home, paths } from './conf.mjs'

// A built idea stays on the list: its branch may not be merged, and then the code does not show it
const CLOSED = ['skipped', 'merged', 'split', 'released', 'done']
const short = t => (t = (t ?? '').replace(/\s+/g, ' ').replaceAll('|', '/').trim()).length > 110 ? t.slice(0, 107) + '...' : t
export const ideasIdx = items => items.filter(i => !CLOSED.includes(i.status) && !i.pool && i.kind !== 'security').sort((x, y) => x.time < y.time ? 1 : x.time > y.time ? -1 : 0)
  .map(i => [i.id, i.status, i.kind, 'P' + i.priority, i.product ?? '-', i.kept ? 'kept' : '-', short(i.title)].join(' | ') + '\n').join('')

// Every file under a folder, as paths from the root. What is generated, installed or hidden holds nothing to look for
const SKIP = /^(\..*|node_modules|target|dist|tmp)$/
function walk(root, at = '') {
  return !fs.existsSync(`${root}/${at}`) ? [] : fs.readdirSync(`${root}/${at}`, { withFileTypes: true }).sort((x, y) => x.name < y.name ? -1 : 1).flatMap(e => {
    const p = at ? `${at}/${e.name}` : e.name
    return e.isDirectory() ? SKIP.test(e.name) ? [] : walk(root, p) : e.isFile() ? [p] : []
  })
}
const linesOf = text => text.replace(/\n$/, '').split('\n')
// The "## " sections with their lines. One inside a code block is no heading
function sections(text) {
  const lines = linesOf(text), found = []
  let fence = ''
  for (const [k, l] of lines.entries()) {
    const mark = l.match(/^\s*(```+|~~~+)/)?.[1]
    if (mark) fence = !fence ? mark : mark.startsWith(fence) ? '' : fence
    else if (!fence && l.startsWith('## ')) found.push({ name: l.slice(3).trim(), from: k + 1 })
  }
  return found.map((s, k) => `${s.from}-${(found[k + 1]?.from ?? lines.length + 1) - 1} ${s.name}`)
}
const titleOf = text => text.match(/^---\n[\s\S]*?^title:\s*(.+?)\s*$[\s\S]*?^---$/m)?.[1].replace(/^(["'])(.*)\1$/, '$2') ?? text.match(/^# (.+)$/m)?.[1] ?? '-'

function decision(text, path) {
  const [, number, title] = text.match(/^# (\d{4})\s*·\s*(.+)$/m) ?? [, path.match(/(\d{4})-/)[1], titleOf(text)]
  const said = text.match(/\*\*Status\.\*\*([\s\S]*?)(?=\n\*\*|\n\s*\n|$)/)?.[1].trim() ?? ''
  // "accepted; §5 ended by [0195]": a reader of this one has to open that one too
  const by = [...new Set([...said.matchAll(/\bby \[(?:decision )?(\d{4})/gi)].map(m => m[1]))]
  return [path, number, title, (said.match(/^\w+/)?.[0] ?? 'no status') + (by.length ? `, see ${by.join(', ')}` : '')].join(' | ')
}
// The crates of [workspace] members: a folder by name, or every folder in one ("crates/*")
function crates(root) {
  const members = (read(`${root}/Cargo.toml`).match(/^members\s*=\s*\[([\s\S]*?)^\]/m)?.[1] ?? '').replace(/#.*$/gm, '')
  const dirs = [...members.matchAll(/"([^"]+)"/g)].flatMap(([, m]) => !m.endsWith('/*') ? [m] : fs.existsSync(`${root}/${m.slice(0, -2)}`) ? fs.readdirSync(`${root}/${m.slice(0, -2)}`).sort().map(d => m.slice(0, -1) + d) : [])
  return dirs.flatMap(d => {
    const text = read(`${root}/${d}/Cargo.toml`), key = k => text.match(new RegExp(`^${k}\\s*=\\s*"((?:[^"\\\\]|\\\\.)*)"`, 'm'))?.[1]
    return text ? [[key('name') ?? '-', d, key('description') ?? '-'].join(' | ')] : []
  })
}

export function map(root) {
  const files = walk(root), under = (dir, end) => files.filter(f => f.startsWith(dir) && f.endsWith(end))
  const parts = {
    Docs: under('docs-site/', '.md').flatMap(f => {
      const text = read(`${root}/${f}`), n = linesOf(text).length
      return [`${f} | ${titleOf(text)} | ${n} lines`, ...(n > 300 ? sections(text).map(s => `${f} | ${s}`) : [])]
    }),
    Decisions: ['harness/docs/decisions/', 'docs/decisions/'].flatMap(d => under(d, '.md')).filter(f => /\/\d{4}-[^/]*$/.test(f)).map(f => decision(read(`${root}/${f}`), f)),
    Vision: ['harness/docs/vision.md', 'harness/docs/architecture.md'].flatMap(f => sections(read(`${root}/${f}`)).map(s => `${f} | ${s}`)),
    Crates: crates(root),
    Packages: files.filter(f => /(^|\/)package\.json$/.test(f)).map(f => `${JSON.parse(read(`${root}/${f}`)).name ?? '-'} | ${f}`),
    Boards: under('design/', '.dc.html'),
  }
  // The map is long itself, so its first lines say where each part of it is
  const all = Object.entries(parts)
  let at = all.length + 4
  const where = all.map(([name, l]) => { const from = at; at += l.length + 2; return `${name}: lines ${from}-${from + l.length}` })
  return ['# Map of the repository. Search it, or read one part by its lines', '', ...where, '', ...all.flatMap(([name, l]) => ['## ' + name, ...l, ''])].join('\n')
}

export function writeIndex() {
  const at = { ideas: `${paths.index}/ideas.idx`, map: `${paths.index}/map.md` }
  fs.mkdirSync(paths.index, { recursive: true })
  fs.writeFileSync(at.ideas, ideasIdx(items()))
  fs.writeFileSync(at.map, map(home))
  return at
}
