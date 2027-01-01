// .orrery/lib.mjs: shared by the other scripts
import fs from 'node:fs'
import path from 'node:path'
import { execFileSync } from 'node:child_process'

export const dir = import.meta.dirname, root = dir + '/..'
/** The icons a screen of an idea may show, by name: the design system's, and those only an idea has yet, from Lucide as all of them */
export const icons = () => ({ ...Object.fromEntries([...read(root + '/ui/angular/src/lib/icon/icons.ts').matchAll(/^  "([a-z0-9-]+)": (".*"),?\r?$/gm)].map(([, name, svg]) => [name, JSON.parse(svg)])),
  pin: '<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>',
  'pin-off': '<path d="M12 17v5"/><path d="M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89"/><path d="m2 2 20 20"/><path d="M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11"/>',
  'circle-dot': '<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="1"/>' })
/** The styles the screens of an idea may use, as the ideas page serves them: the design system, then the window of the desktop app out of its own mockups */
export const looks = () => {
  const window = read(root + '/design/design-system/components/bundle.js').match(/id: 'sessions', text: String\.raw`([^`]*)`/)
  if (!window) throw Error('The styles of the desktop app are no longer in design/design-system/components/bundle.js. Find them, and change looks() in .orrery/lib.mjs')
  return { ...Object.fromEntries(['tokens', 'base', 'layout', 'components'].map(n => [n, read(`${root}/ui/styles/${n}.css`)])), window: window[1].replaceAll('ds-icon', '.o-icon') + read(root + '/.claude/skills/orrery-ideas/window.css') }
}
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
  shared: common + '/orrery-loops', notes: common + '/orrery-loops/notes.jsonl', security: common + '/orrery-loops/security.jsonl',
  pool: common + '/orrery-loops/pool.jsonl', matches: common + '/orrery-loops/matches.jsonl', direction: common + '/orrery-loops/direction.md', approved: gitDir + '/orrery-approved' }
export const LOOPS = { builder: 'I1', ideator: 'D1' }    // where each loop starts
export const noteFile = loop => `${dir}/note-${loop}.txt`
export const config = JSON.parse(read(dir + '/config.json') || '{}')

// Whose folder is this? A loop writes to its own file, a chat with the user to the user's
export const who = () => Object.keys(LOOPS).find(l => JSON.parse(read(`${dir}/state-${l}.json`) || '{}').on) ?? 'user'

// Products this repository never studies in public (scripts/public.test.mjs refuses them). The ideator may, so its ideas go to main without the name.
export const RIVALS = /\b(Orc[a]|Conducto[r]|DeepSee[k] harness)\b/g    // spelled so that this line does not match itself
export const unnamed = text => text.replace(RIVALS, 'another product')

// Every line of every file, oldest first. A line from before they were stamped counts as old as the one above it.
export const parseLines = text => text.split('\n').filter(Boolean).map(l => JSON.parse(l))
export function stamped(text) {
  let last = ''
  return parseLines(text).map(l => ({ ...l, at: last = l.at ?? l.answered ?? l.started ?? l.time ?? last }))
}
// What the user may still decide on: the builder does not have it, and it is not closed
export const OPEN = ['draft', 'new', 'later']
// The product says who notices an idea. With several, the code is often in one and the people in another
export const noticed = product => product?.includes(',') ? `. For each of ${product}: would someone who uses only that one notice it? Where the code is does not count` : ''
export function combine(texts) {
  const all = new Map(), taken = new Set()
  const lines = Object.entries(texts).flatMap(([by, text]) => stamped(text).map(l => ({ l, by }))).sort((x, y) => x.l.at < y.l.at ? -1 : x.l.at > y.l.at ? 1 : 0)
  for (const { l, by } of lines) {
    const users = l.review && OPEN.includes(all.get(l.id)?.status)    // the user's word counts in whichever file it came, until it is being built
    if (by === 'ideator' && taken.has(l.id) && !users) {    // the builder has it: a change that crossed it on the way comes too late. Only a right product still counts
      if (l.product) all.set(l.id, { ...all.get(l.id), product: l.product })
      continue
    }
    if (by === 'ideator' && taken.has(l.into)) continue    // merged into one that is already being built without it: it stays an idea of its own
    if (by === 'builder' && l.status && l.status !== 'new') taken.add(l.id)
    all.set(l.id, { ...all.get(l.id), ...l })
  }
  return [...all.values()]
}
// What the builder works on, in runs out of ten. The user sets it in config.json.
export const LANES = { features: 'new features', care: 'security and enhancements', fixes: 'bugs and fixes' }
const mix = () => config.mix ?? { features: 5, care: 3, fixes: 2 }
// By its kind alone: big work is no feature. Only the parts of an idea that was split belong where that idea belongs
export function laneOf(i, all) {
  for (let n = 0, up; n < 20 && (up = all.find(x => x.id === i.parent))?.status === 'split'; n++) i = up
  return i.kind === 'feature' ? 'features' : ['bug', 'crash'].includes(i.kind) ? 'fixes' : 'care'
}
// Best first: a crash, then the lane whose turn it is, then what the user kept, then priority, and a big idea before a small one
export const rank = (lane, all) => (x, y) => (y.kind === 'crash') - (x.kind === 'crash') || (laneOf(y, all) === lane) - (laneOf(x, all) === lane)
  || !!y.kept - !!x.kept || x.priority - y.priority || (y.size === 'big') - (x.size === 'big') || x.time.localeCompare(y.time)
// The ids an item still waits for. One is finished when it is built, also inside another one or in parts
const finished = (id, all) => { const i = all.find(x => x.id === id)
  return i?.into ? finished(i.into, all) : i?.status === 'split' ? all.filter(x => x.parent === id).every(x => finished(x.id, all)) : ['built', 'released', 'done'].includes(i?.status) }
export const idsOf = after => (after ?? '').split(/[\s,]+/).filter(Boolean)
export const waitsFor = (i, all) => idsOf(i.after).filter(id => !finished(id, all))
// Whose turn it is: the lane that is furthest behind its share of the last nine runs, among those with something ready.
// Only runs that recorded their lane count, so the runs from before the mix do not weigh on it.
export function turn(ready, all) {
  const runs = [...new Map(all.filter(i => i.run && i.lane).map(i => [i.run, i.lane]))].sort((x, y) => x[0].slice(3) - y[0].slice(3)).map(([, l]) => l).slice(-9)
  const open = new Set(ready.map(i => laneOf(i, all))), behind = l => (mix()[l] ?? 0) - runs.filter(r => r === l).length
  const best = lanes => lanes.sort((x, y) => behind(y) - behind(x))[0]
  return { lane: best(Object.keys(LANES).filter(l => open.has(l))), wanted: best(Object.keys(LANES)) }
}
export const texts = () => ({ ...Object.fromEntries(Object.entries(BUCKET).map(([by, f]) => [by, read(`${root}/${f}`)])), security: read(FILE.security), pool: read(FILE.pool) })
export const items = () => combine(texts())
export const newId = () => 'F' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6)
// The bucket is in git and may be public. Security problems and raw ideas go to files that never leave the git folder.
export const fileOf = i => i.kind === 'security' ? FILE.security : i.pool ? FILE.pool : `${root}/${BUCKET[who()]}`
export const append = (f, ...lines) => { fs.mkdirSync(FILE.shared, { recursive: true }); fs.appendFileSync(f, unnamed(lines.map(o => JSON.stringify({ ...o, at: new Date() }) + '\n').join(''))) }
// The words of a command: { args, opt }. --draft takes no value
export function wordsOf(argv) {
  const args = [], opt = {}
  for (let i = 0; i < argv.length; i++) argv[i] === '--draft' ? opt.draft = true : argv[i].startsWith('--') ? opt[argv[i].slice(2)] = argv[++i] : args.push(argv[i])
  return { args, opt }
}

export const git = (...a) => execFileSync('git', a, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 120000,
  maxBuffer: 1 << 28, env: { ...process.env, GIT_TERMINAL_PROMPT: '0' } }).trim()
export const quiet = f => { try { return f() } catch { } }
// A harness release pushes its own commit to main, and one in between stops it (CLAUDE.md). It shows as a release/ branch,
// or before that as a tag of today that only this computer has.
export function releasing() {
  const remote = git('ls-remote', 'origin', 'refs/heads/release/*', 'refs/tags/harness-v*')
  if (remote.includes('refs/heads/release/')) return true
  const day = Date.now() / 1000 - 86400
  return git('for-each-ref', '--format=%(creatordate:unix) %(refname)', 'refs/tags/harness-v*').split('\n').filter(Boolean)
    .map(l => l.split(' ')).some(([at, ref]) => at > day && !remote.split('\n').some(r => r.endsWith('\t' + ref)))
}
export const worktrees = () => (quiet(() => git('worktree', 'list', '--porcelain')) ?? '').split('\n\n').filter(Boolean).map(w => ({
  dir: w.match(/^worktree (.*)$/m)?.[1], branch: w.match(/^branch refs\/heads\/(.*)$/m)?.[1] })).filter(w => w.dir && fs.existsSync(w.dir))
/** The bucket of every worktree as one: a line that several hold counts once. */
export function everywhere(trees = worktrees()) {
  const all = texts()
  for (const [by, file] of Object.entries(BUCKET))
    all[by] = [...new Set([read(`${root}/${file}`), ...trees.map(w => read(path.join(w.dir, file)))].join('\n').split('\n').filter(Boolean))].join('\n')
  return all
}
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

// Open ideas that nobody has compared with the rest of the bucket yet
export const notCompared = all => all.filter(i => i.status === 'new' && !i.compared)

// The ideator may always look for features while few of them wait, also when the bucket is full of other things
export const isFull = all => all.filter(i => i.status === 'new').length >= (config.openIdeas ?? 20)
export const lacksFeatures = all => all.filter(i => i.status === 'new' && laneOf(i, all) === 'features').length < (config.openFeatures ?? 20)
// What the next round looks for. A full bucket takes features only. Otherwise the two kinds of round take turns while few features wait.
export const roundFor = (all, last) => isFull(all) || (lacksFeatures(all) && last !== 'features') ? 'features' : 'care'

// What was asked, answered and refused. Private: it stays in the git folder, and it never grows past half a megabyte.
export const notes = () => parseLines(read(FILE.notes))
export function logNote(n) {
  fs.mkdirSync(FILE.shared, { recursive: true })
  if (quiet(() => fs.statSync(FILE.notes).size) > 500000) {    // the questions and answers stay, old refusals go
    const all = notes()
    fs.writeFileSync(FILE.notes, all.filter((x, k) => ['question', 'answer'].includes(x.kind) || k > all.length / 2).map(x => JSON.stringify(x) + '\n').join(''))
  }
  fs.appendFileSync(FILE.notes, JSON.stringify({ at: new Date(), ...n }) + '\n')
}

// The vision and workflow on main are the user's word: only they merge there. So a version that is exactly the one on main
// counts as approved. Main is fetched first, so a local ref that something else moved proves nothing.
export const fetchMain = () => quiet(() => (git('fetch', '-q', 'origin', '+refs/heads/main:refs/remotes/origin/main'), true))
export function adoptRules() {
  const changed = ['vision', 'workflow'].filter(f => read(`${FILE.approved}/${f}.md`) && read(FILE[f]) !== read(`${FILE.approved}/${f}.md`))
  if (!changed.length || !fetchMain()) return
  for (const f of changed) if (quiet(() => (git('diff', '--quiet', 'origin/main', '--', path.relative(root, FILE[f]).replaceAll('\\', '/')), true)))
    fs.writeFileSync(`${FILE.approved}/${f}.md`, read(FILE[f]))
}

// Why a loop should rest now, or nothing. The limits are in config.json.
export function resting(loop, s) {
  if (s.restUntil > Date.now()) return 'nothing to do for the moment'
  if (['I1', 'I2'].includes(s.at)) {
    const wait = unreviewed()
    if (wait.length >= reviewLimit()) return `${wait.length} runs wait for the user's review: ${wait.join(', ')}. The next run starts once one is in origin/main`
  }
  if (s.at === 'D1') {
    const all = items()
    if (isFull(all) && !lacksFeatures(all)) return 'enough ideas and features are already waiting'
  }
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
