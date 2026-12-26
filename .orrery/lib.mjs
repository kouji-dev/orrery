// .orrery/lib.mjs: shared by the other scripts
import fs from 'node:fs'
import path from 'node:path'
import { execFileSync } from 'node:child_process'

export const dir = import.meta.dirname, root = dir + '/..'
export const read = f => fs.existsSync(f) ? fs.readFileSync(f, 'utf8').replace(/\r/g, '') : ''
export const fail = m => { console.error(m); process.exit(1) }
// The approved copies sit in this checkout's git folder. In a worktree, .git is a file that names it.
const dotGit = root + '/.git'
const gitDir = fs.statSync(dotGit).isFile() ? path.resolve(root, read(dotGit).replace('gitdir:', '').trim()) : dotGit
// Security problems stay in the common git folder: every worktree of this computer sees them at once, and no commit ever does
const common = fs.existsSync(gitDir + '/commondir') ? path.resolve(gitDir, read(gitDir + '/commondir').trim()) : gitDir
// Each side adds only to its own file, so git never has two writers to join. items() reads them as one bucket.
export const BUCKET = { user: 'product/bucket.jsonl', builder: 'product/bucket-builder.jsonl', ideator: 'product/bucket-ideator.jsonl' }
export const FILE = { vision: root + '/product/vision.md', workflow: dir + '/workflow.md',
  approvals: root + '/product/approvals.md', proposals: root + '/product/proposals', gitDir,
  shared: common + '/orrery-loops', security: common + '/orrery-loops/security.jsonl', approved: gitDir + '/orrery-approved' }
export const LOOPS = { builder: 'I1', ideator: 'D1' }    // where each loop starts
export const noteFile = loop => `${dir}/note-${loop}.txt`
export const config = JSON.parse(read(dir + '/config.json') || '{}')

// Whose folder is this? A loop writes to its own file, a chat with the user to the user's
export const who = () => Object.keys(LOOPS).find(l => JSON.parse(read(`${dir}/state-${l}.json`) || '{}').on) ?? 'user'

// Every line of every file, oldest first. A line from before they were stamped counts as old as the one above it.
export const parseLines = text => text.split('\n').filter(Boolean).map(l => JSON.parse(l))
export function stamped(text) {
  let last = ''
  return parseLines(text).map(l => ({ ...l, at: last = l.at ?? l.answered ?? l.started ?? l.time ?? last }))
}
export function combine(texts) {
  const all = new Map(), taken = new Set()
  const lines = Object.entries(texts).flatMap(([by, text]) => stamped(text).map(l => ({ l, by }))).sort((x, y) => x.l.at < y.l.at ? -1 : x.l.at > y.l.at ? 1 : 0)
  for (const { l, by } of lines) {
    if (by === 'ideator' && taken.has(l.id)) continue    // the builder has it: a change that crossed it on the way comes too late
    if (by === 'builder' && l.status && l.status !== 'new') taken.add(l.id)
    all.set(l.id, { ...all.get(l.id), ...l })
  }
  return [...all.values()]
}
// A big idea changes how Orrery is built, so it and its parts wait for the user's yes. Gives the big one that waits.
export function waitsForYes(i, all) {
  for (let n = 0; i && n < 20; n++, i = all.find(x => x.id === i.parent)) if (i.size === 'big' && !i.approved) return i
}
export const texts = () => ({ ...Object.fromEntries(Object.entries(BUCKET).map(([by, f]) => [by, read(`${root}/${f}`)])), security: read(FILE.security) })
export const items = () => combine(texts())

export const git = (...a) => execFileSync('git', a, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 120000,
  maxBuffer: 1 << 28, env: { ...process.env, GIT_TERMINAL_PROMPT: '0' } }).trim()
export const quiet = f => { try { return f() } catch { } }
// Changed files outside product/, where designs of dropped runs may stay
export const dirty = () => git('status', '--porcelain', '--', '.', ':!product')

// Runs that are built, but whose commit is not in origin/main yet. The commit names its run, so a rebase or a squash still counts.
export const mergedRuns = () => new Set([...(quiet(() => git('log', 'origin/main', '--grep=Orrery-Run: ', '--format=%B')) ?? '')
  .matchAll(/Orrery-Run: (\w+)/g)].map(m => m[1]))    // no origin/main: nothing is merged
export function unreviewed() {
  const runs = new Map(items().filter(i => i.status === 'built' && i.run).map(i => [i.run, i.subject]))
  const names = runs.size ? mergedRuns() : new Set()
  return [...runs].filter(([run]) => !names.has(run)).map(([run, subject]) => `${run} (${subject})`)
}
export const reviewLimit = () => config.unreviewedRuns ?? 2

// Why a loop should rest now, or nothing. The limits are in config.json.
export function resting(loop, s) {
  if (s.restUntil > Date.now()) return 'nothing to do for the moment'
  const open = items().filter(i => i.status === 'new').length
  if (['I1', 'I2'].includes(s.at)) {
    const wait = unreviewed()
    if (wait.length >= reviewLimit()) return `${wait.length} runs wait for the user's review: ${wait.join(', ')}. The next run starts once one is in origin/main`
  }
  if (s.at === 'D1' && open >= (config.openIdeas ?? 20)) return `${open} ideas are already waiting`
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
