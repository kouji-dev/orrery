// .orrery/lib.mjs: shared by the other scripts
import fs from 'node:fs'
import { execFileSync } from 'node:child_process'

export const dir = import.meta.dirname, root = dir + '/..'
export const read = f => fs.existsSync(f) ? fs.readFileSync(f, 'utf8').replace(/\r/g, '') : ''
export const fail = m => { console.error(m); process.exit(1) }
export const FILE = { vision: root + '/product/vision.md', workflow: root + '/product/workflow.md',
  approvals: root + '/product/approvals.md', proposals: root + '/product/proposals',
  bucket: root + '/product/bucket.jsonl', approved: dir + '/approved', main: dir + '/main' }
export const LOOPS = { builder: 'I1', ideator: 'D1' }    // where each loop starts
export const noteFile = loop => `${dir}/note-${loop}.txt`
export const config = JSON.parse(read(dir + '/config.json') || '{}')

export const items = () => {
  const all = new Map()
  for (const l of read(FILE.bucket).split('\n').filter(Boolean).map(l => JSON.parse(l)))
    all.set(l.id, { ...all.get(l.id), ...l })
  return [...all.values()]
}

// Why a loop should rest now, or nothing. The limits are in config.json.
export function resting(loop, s) {
  if (s.restUntil > Date.now()) return 'nothing to do for the moment'
  const today = new Date().toLocaleDateString('sv')
  const log = read(dir + '/log.jsonl').split('\n').filter(Boolean).map(l => JSON.parse(l))
    .filter(l => l.loop === loop && new Date(l.time).toLocaleDateString('sv') === today)
  if (log.length >= (config.stepsPerDay ?? 300)) return `${log.length} steps done today`
  const built = log.filter(l => l.step === 'B11').length
  if (s.at === 'I1' && built >= (config.featuresPerDay ?? 1)) return `${built} feature(s) finished today`
  const open = items().filter(i => i.status === 'new').length
  if (s.at === 'D1' && open >= (config.openIdeas ?? 20)) return `${open} ideas are already waiting`
}

export const git = (args, opt = {}) =>
  execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe'], ...opt }).trim()
export function mainBranch() {
  for (const b of [config.mainBranch, 'main', 'master'].filter(Boolean))
    try { git(['rev-parse', '--verify', '-q', 'refs/heads/' + b]); return b } catch {}
  throw Error('No main branch found. Set "mainBranch" in config.json.')
}
// Both loops commit here. Only the user merges it into main.
export function loopBranch() {
  try { git(['rev-parse', '--verify', '-q', 'refs/heads/orrery-loop']) } catch { git(['branch', 'orrery-loop', mainBranch()]) }
  return 'orrery-loop'
}

// workflow.md: "## Stage", then "### ID text" or "### ID ? question", then the arrows
export const blocks = md => md.split(/^(?=#{2,3} )/m).filter(b => /^#{2,3} /.test(b))
export const idOf = b => b.match(/^### (\S+)/)?.[1]
export function parse(md) {
  const steps = {}
  let stage = '', skill = ''
  for (const b of blocks(md)) {
    if (b.startsWith('## ')) {
      stage = b.slice(3).split('\n')[0].trim(); skill = b.match(/^Skill: (.+)$/m)?.[1] ?? ''
      continue
    }
    const [head, ...lines] = b.trim().split('\n')
    const [, id, q, text] = head.match(/^### (\S+) (\? )?(.*)$/) ?? []
    if (!id) throw Error('Cannot read: ' + head)
    const s = { id, stage, skill, question: !!q, text, detail: '', go: {} }
    for (const l of lines) {
      const a = l.match(/^- (yes|no|next) -> (\w+)(?:: (.*))?$/)
      if (a) s.go[a[1]] = { to: a[2], first: a[3] }
      else if (l.trim()) s.detail += (s.detail ? ' ' : '') + l.trim()
    }
    if (steps[id]) throw Error(id + ' appears twice')
    steps[id] = s
  }
  for (const s of Object.values(steps)) {
    for (const k of s.question ? ['yes', 'no'] : ['next'])
      if (!steps[s.go[k]?.to]) throw Error(`${s.id}: "${k}" leads nowhere`)
  }
  return steps
}
// Put changed steps into the workflow, matched by ID
export function merge(md, changes) {
  const list = blocks(md)
  for (const c of blocks(changes)) {
    const id = idOf(c)
    if (!id) throw Error('Propose steps only, not stage headings')
    const at = list.findIndex(b => idOf(b) === id)
    const last = list.findLastIndex(b => idOf(b)?.[0] === id[0])
    if (at >= 0) list[at] = c.trim() + '\n\n'
    else if (last >= 0) list.splice(last + 1, 0, c.trim() + '\n\n')
    else throw Error('No stage for ' + id)
  }
  const out = md.slice(0, md.search(/^## /m)) + list.join('')
  parse(out)
  return out
}
