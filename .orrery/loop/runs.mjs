// .orrery/loop/runs.mjs: a run's folder, branch, worktree, commit and card
import fs from 'node:fs'
import path from 'node:path'
import { spawnSync } from 'node:child_process'
import { conf, paths, usesSerena, findSerena } from './conf.mjs'
import { git, quiet, exists, changed } from './git.mjs'
import { FILE, BUCKET, append, items, parseLines, read, releasing, unnamed } from '../lib.mjs'

const { home } = paths
const folder = id => `${paths.runs}/${id}`
const branches = (...a) => git(home, 'branch', '--list', 'run/*', '--format=%(refname:short)', ...a).split('\n').filter(Boolean)

/** Is the script that holds this run still at work? */
export const working = run => { if (!run.pid) return false; try { process.kill(run.pid, 0); return true } catch (e) { return e.code === 'EPERM' } }
// A folder that is left over but is no worktree: git in it would act on whatever repository is above it
const isTree = run => fs.existsSync(`${run.dir}/.git`)

/** The commit runs start from: conf.base here, else on origin. */
export function baseRef() {
  const ref = [conf.base, `origin/${conf.base}`].find(r => exists(home, r))
  if (!ref) throw Error(`There is no branch ${conf.base}, here or on origin. Fetch it, or set loop.base in .orrery/config.json`)
  return ref
}

const within = (a, b) => !!quiet(() => (git(home, 'merge-base', '--is-ancestor', a, b), true))
/** Where the next run starts. `ref`: the newest landed run that waits for the base, so a run has what the runs before it made and a fix is
 *  made once; with none waiting, the base. `loop.startFrom` names a branch that joins runs by hand: a run that does not hold it is passed
 *  over, until the base holds that branch. `lacks`: the landed runs that wait and are not in `ref`. */
export function chain() {
  const base = baseRef(), from = conf.startFrom
  if (from && !exists(home, from)) throw Error(`There is no branch ${from}. Name a branch that exists in loop.startFrom (.orrery/config.json), or take the key out`)
  const joined = from && !within(from, base) ? from : undefined, waiting = new Set(unreviewed())
  const landed = listRuns().filter(r => r.status === 'landed' && waiting.has(r.branch))
  // The newest by its number, unless a run that landed late took it in (reopen): then that one is on top
  const held = landed.filter(r => !joined || within(joined, r.branch))
  let top = held.at(-1)
  for (const r of held) if (r !== top && within(top.branch, r.branch)) top = r
  const ref = top?.branch ?? joined ?? base
  return { ref, lacks: landed.filter(r => !within(r.branch, ref)).map(r => r.id) }
}

// The branches count too: another worktree of this repository may have made them
export function nextRunId() {
  const ids = [...items().map(i => i.run), ...(fs.existsSync(paths.runs) ? fs.readdirSync(paths.runs) : []), ...branches().map(b => b.slice(4))]
  return 'run' + (Math.max(0, ...ids.map(r => Number(/^run(\d+)$/.exec(r ?? '')?.[1]) || 0)) + 1)
}

export function saveRun(run) {
  fs.mkdirSync(folder(run.id), { recursive: true })
  const file = `${folder(run.id)}/run.json`
  fs.writeFileSync(file + '.tmp', JSON.stringify(run, null, 1)); fs.renameSync(file + '.tmp', file)    // a stop halfway never leaves half a file
  return run
}
export function loadRun(id) {
  if (!/^run\d+$/.test(id ?? '') || !fs.existsSync(`${folder(id)}/run.json`)) throw Error(`No run "${id ?? ''}". See them all: node .orrery/loop.mjs runs`)
  return JSON.parse(read(`${folder(id)}/run.json`))
}
export const listRuns = () => (fs.existsSync(paths.runs) ? fs.readdirSync(paths.runs) : []).filter(d => /^run\d+$/.test(d) && fs.existsSync(`${folder(d)}/run.json`))
  .sort((a, b) => a.slice(3) - b.slice(3)).map(loadRun)

// Serena keeps its symbol cache in the folder it reads. A copy of this checkout's cache makes a new worktree warm
// (24 s to index here, not 181 s). Git must never see the folder: the base may not ignore it yet.
function warm(dir) {
  if (!usesSerena()) return
  const exclude = `${git(home, 'rev-parse', '--path-format=absolute', '--git-common-dir')}/info/exclude`, from = `${home}/.serena`
  if (!/^\.serena\/$/m.test(read(exclude))) { fs.mkdirSync(path.dirname(exclude), { recursive: true }); fs.appendFileSync(exclude, '\n.serena/\n') }
  if (!fs.existsSync(`${from}/project.yml`) || fs.existsSync(`${dir}/.serena`)) return
  quiet(() => {
    fs.cpSync(`${from}/cache`, `${dir}/.serena/cache`, { recursive: true })
    fs.writeFileSync(`${dir}/.serena/project.yml`, read(`${from}/project.yml`).replace(/^project_name:.*$/m, `project_name: "${path.basename(dir)}"`))
  })
}

// `start` is the commit of `base` now: the branch named there may move, or go once it is merged
export function openRun({ subject, items, base = chain().ref }) {
  const id = nextRunId(), branch = `run/${id}`, dir = `${paths.worktrees}/${id}`
  git(home, 'worktree', 'add', '-q', '--no-track', '-b', branch, dir, base)
  warm(dir)
  const keep = ({ id, title, kind, priority, detail, kept, scope, note, hint }) => ({ id, title, kind, priority, detail, kept: !!kept, scope, note, hint })
  return saveRun({ id, subject, items: items.map(keep), base, start: git(home, 'rev-parse', base), branch, dir, status: 'open', stages: [], sessions: {}, answers: {}, pid: process.pid, at: new Date().toISOString() })
}

/** The worktree of a landed or parked run again. Its files are the run's, its HEAD is the base: the gates and the bench then see the
 *  whole run, not only what the remark changes. HEAD is detached, so a stop halfway leaves the branch as it was. */
export function reopen(run) {
  if (!['landed', 'parked'].includes(run.status)) throw Error(`${run.id} is ${run.status}. Only a landed or parked run can be sent back`)
  if (!exists(home, run.branch)) throw Error(`${run.branch} is gone: the run held no work. Drop it, then its items wait again: node .orrery/loop.mjs drop ${run.id} "why"`)
  if (!unreviewed().includes(run.branch)) throw Error(`${run.branch} is already in ${conf.base}. Add a new item to the bucket instead`)
  if (!isTree(run)) {
    git(home, 'worktree', 'add', '-q', run.dir, run.branch); warm(run.dir)
    // Runs landed beside it while it waited (it was parked, most often): it takes the newest in, lands on top of it, and the next run
    // starts from it. Not when that one is built on this run: there is nothing to take. When they do not merge, it stays where it was.
    const { ref } = chain()
    if (!within(ref, run.branch) && !within(run.branch, ref)) {
      if (quiet(() => (git(run.dir, 'merge', '-q', '--no-edit', ref), true))) Object.assign(run, { base: ref, start: git(home, 'rev-parse', ref) })
      else quiet(() => git(run.dir, 'merge', '--abort'))
    }
  }
  git(run.dir, 'checkout', '-q', '--detach')
  git(run.dir, 'reset', '-q', run.start ?? git(home, 'merge-base', run.base, run.branch))
  return saveRun(Object.assign(run, { status: 'open', reason: undefined, pid: process.pid }))
}
/** Back on the run's branch, with every file as it is now. */
function attach(run) {
  if (quiet(() => git(run.dir, 'symbolic-ref', '-q', 'HEAD'))) return
  git(run.dir, 'reset', '-q', run.branch); git(run.dir, 'checkout', '-q', run.branch)
}

export function record(run, entry) {
  run.stages.push({ ...entry, at: new Date().toISOString() })
  if (entry.sessionId) run.sessions[entry.stage] = entry.sessionId
  return saveRun(run)
}

const clip = s => s.length > 72 ? s.slice(0, 71).trimEnd() + '…' : s
const wip = run => `wip: ${run.id}, parked`
const commit = (run, ...parts) => { git(run.dir, 'add', '-A'); git(run.dir, 'commit', '-q', ...parts.filter(Boolean).flatMap(p => ['-m', unnamed(p)])) }
// Windows keeps a folder while a process of the session still holds a file in it. What is left is only a folder: the work is on the branch.
function removeTree(run) {
  if (!fs.existsSync(run.dir)) return
  // Serena lists every folder it read in its own config: a run's folder leaves that list with the run
  if (fs.existsSync(`${run.dir}/.serena`) && findSerena()) spawnSync(findSerena(), ['project', 'remove', run.dir], { timeout: 60000, windowsHide: true })
  quiet(() => git(home, 'worktree', 'remove', '--force', run.dir))
  quiet(() => fs.rmSync(run.dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 }))
  quiet(() => git(home, 'worktree', 'prune'))
  if (fs.existsSync(run.dir)) console.error(`${run.dir} is still in use. Delete it when nothing holds it, then: git worktree prune`)
}
function close(run, change) {
  saveRun(Object.assign(run, change, { pid: undefined }))
  fs.writeFileSync(`${folder(run.id)}/card.md`, card(run))
}

/** One commit on the run's branch with the run's bucket lines in it. */
export function land(run, { subject, body = '' }) {
  attach(run)
  // A run that was parked left its unfinished work as a commit. The run is one commit, so that one is taken back into it
  while (git(run.dir, 'log', '-1', '--format=%s') === wip(run)) git(run.dir, 'reset', '-q', '--soft', 'HEAD~1')
  const fileOf = i => i.kind === 'security' ? FILE.security : `${run.dir}/${BUCKET.builder}`
  const built = i => append(fileOf(i), { id: i.id, status: 'built', run: run.id, subject: run.subject, reason: body || subject, answered: new Date() })
  const todo = run.items.filter(i => !parseLines(read(fileOf(i))).some(l => l.id === i.id && l.run === run.id && l.status === 'built'))    // sent back: they are there
  fs.mkdirSync(`${run.dir}/product`, { recursive: true })
  todo.filter(i => i.kind !== 'security').forEach(built)
  if (changed(run.dir).length) commit(run, clip(unnamed(subject)), body, `Orrery-Run: ${run.id}\nOrrery-Items: ${run.items.map(i => i.id).join(' ')}`)
  const sha = git(run.dir, 'rev-parse', 'HEAD')
  todo.filter(i => i.kind === 'security').forEach(built)    // every worktree sees this file at once, so only after the commit
  close(run, { status: 'landed', sha, reason: undefined })
  removeTree(run)
  return sha
}

/** Put a run aside. What it wrote is committed on its branch first; a branch with nothing of its own goes. */
export function park(run, reason) {
  if (isTree(run)) {
    attach(run)
    if (changed(run.dir).length) commit(run, wip(run), 'Not finished and not proven. The run card says why.')
  }
  removeTree(run)
  const held = exists(home, run.branch) && git(home, 'rev-list', '--count', `${run.start ?? run.base}..${run.branch}`) !== '0'
  if (!held && exists(home, run.branch)) git(home, 'branch', '-q', '-D', run.branch)
  close(run, { status: 'parked', reason, sha: held ? git(home, 'rev-parse', run.branch) : undefined })
}

/** Delete a run's branch. Its items wait again. */
export function drop(run, reason) {
  if (run.status === 'dropped') throw Error(`${run.id} is already dropped`)
  if (run.status === 'open' && run.pid !== process.pid && working(run)) throw Error(`${run.id} is being built by process ${run.pid}. Stop that with Ctrl+C first`)
  if (run.status === 'landed' && exists(home, run.branch) && !unreviewed().includes(run.branch)) throw Error(`${run.branch} is already in ${conf.base}. Revert its commit there instead: git revert ${run.sha}`)
  // Its commit is in every run that started from it: deleting the branch would not take the work out of them
  const over = exists(home, run.branch) ? listRuns().filter(r => r.id.slice(3) - run.id.slice(3) > 0 && r.status !== 'dropped' && exists(home, r.branch) && within(run.branch, r.branch)).map(r => r.id) : []
  if (over.length) throw Error(`Built on ${run.id}: ${over.join(', ')}. Its work would stay in them. Drop the newest first (${over.at(-1)}), or say what to change: node .orrery/loop.mjs sendback ${run.id} "what to change"`)
  removeTree(run)
  if (exists(home, run.branch)) git(home, 'branch', '-q', '-D', run.branch)
  // The other items were built only on the branch. A security problem was marked in the shared file.
  for (const i of run.items) if (i.kind === 'security' && run.status === 'landed') append(FILE.security, { id: i.id, status: 'new', reason: `${run.id} was dropped: ${reason}`, answered: new Date() })
  close(run, { status: 'dropped', reason })
}

/** What the person accepted goes to the base on origin: this run and the runs it is built on. Fast-forward only, never during a release.
 *  When the base has moved there, it is merged in and `prove` (the bench) runs on all that goes, before anything is pushed.
 *  Returns { sha, runs: the ids that went, local: did the base of this computer move too }. */
export async function deliver(run, prove) {
  const waiting = unreviewed(), there = `origin/${conf.base}`, dir = `${paths.worktrees}/deliver-${run.id}`
  if (run.status !== 'landed') throw Error(`${run.id} is ${run.status}. Only a landed run goes to ${conf.base}`)
  if (!waiting.includes(run.branch)) throw Error(`${run.branch} is already in ${conf.base}`)
  if (releasing()) throw Error(`A release is running, and nothing goes to ${conf.base} during one. Run this again when it is out`)
  git(home, 'fetch', '-q', 'origin', `+refs/heads/${conf.base}:refs/remotes/${there}`)
  let sha = git(home, 'rev-parse', run.branch)
  if (!within(there, sha)) {
    git(home, 'worktree', 'add', '-q', '--detach', dir, run.branch)
    try {
      if (!quiet(() => (git(dir, 'merge', '-q', '--no-edit', there), true))) throw Error(`${conf.base} has moved and does not merge with ${run.branch}: ${git(dir, 'diff', '--name-only', '--diff-filter=U').replaceAll('\n', ', ')}. Merge ${conf.base} into ${run.branch} by hand, then run this again`)
      sha = git(dir, 'rev-parse', 'HEAD')
      git(dir, 'reset', '-q', there)    // the bench tests what differs from HEAD: now that is all that goes
      const p = await prove(dir)
      if (!p.ok) throw Error(`${conf.base} has moved, and with it in, ${run.branch} does not pass:\n${p.commands.filter(c => !c.ok).map(c => `- ${c.line}`).join('\n') || (p.reasons ?? []).join('; ')}\nNothing was pushed. Merge ${conf.base} into ${run.branch} by hand and fix what fails, then run this again`)
    } finally { removeTree({ dir }) }
  }
  try { git(home, 'push', '-q', 'origin', `${sha}:refs/heads/${conf.base}`) } catch (e) {
    throw Error(`origin did not take it: ${String(e.stderr || e.message).trim().split('\n').at(-1)}. Nothing is lost: run this again`)
  }
  quiet(() => git(home, 'fetch', '-q', 'origin', `${conf.base}:${conf.base}`))    // refused while that branch is checked out in a folder
  return { sha, runs: listRuns().filter(r => r.status === 'landed' && waiting.includes(r.branch) && within(r.branch, sha)).map(r => r.id), local: quiet(() => git(home, 'rev-parse', conf.base)) === sha }
}

/** Run branches not merged into the base. A squash or a rebase counts as merged: the commit there still names its run. */
export function unreviewed() {
  const base = baseRef(), open = branches('--no-merged', base)
  const merged = open.length ? new Set([...git(home, 'log', base, '--grep=^Orrery-Run: run', '--format=%B').matchAll(/^Orrery-Run: (\w+)/gm)].map(m => m[1])) : new Set()
  return open.filter(b => !merged.has(b.slice(4)))
}

const sum = (l, f) => l.reduce((n, x) => n + (f(x) || 0), 0), k = n => n ? (n / 1000).toFixed(1) + 'k' : '-'
/** What these stage records cost, in USD. A session that is resumed reports its cost since it began, so a session counts once, at its highest. */
export function spent(stages) {
  const bySession = new Map()
  for (const s of stages) if (s.costUsd) bySession.set(s.sessionId ?? s.at, Math.max(bySession.get(s.sessionId ?? s.at) ?? 0, s.costUsd))
  return sum([...bySession.values()], n => n)
}
export function card(run) {
  const { design, build, review } = run.answers ?? {}, section = (title, ...l) => l.flat().filter(Boolean).length ? [`## ${title}`, '', ...l.flat().filter(Boolean), ''] : []
  const row = (name, l) => `| ${name} | ${l.length} | ${spent(l).toFixed(2)} | ${k(sum(l, s => s.usage?.in + s.usage?.cacheRead + s.usage?.cacheWrite))} | ${k(sum(l, s => s.usage?.out))} | ${(sum(l, s => s.ms) / 60000).toFixed(1)} |`
  const stages = [...new Set(run.stages.map(s => s.stage))].map(n => [n, run.stages.filter(s => s.stage === n)]), me = `node .orrery/loop.mjs`, held = run.sha && run.status !== 'dropped'
  return [`# ${run.id}: ${run.subject}`, '', `**${run.status}**${run.reason ? `: ${run.reason}` : ''}`, '',
    ...section('Items', run.items.map(i => `- ${i.id}, ${i.kind}, P${i.priority}${i.kept ? ', you kept it' : ''}: ${i.title}`)),
    ...section('Built already, says the design', !build && design?.built),
    ...section('What changed', build?.summary ?? design?.summary, build?.notes && `\n${build.notes}`, build?.changed?.length && '\n' + build.changed.map(f => `- ${f}`).join('\n'),
      build?.unchanged?.length && '\nIn the design and not changed:\n' + build.unchanged.map(o => `- ${o.path}: ${o.why}`).join('\n')),
    ...section('How it is proven', run.proof && !run.proof.commands.length && '- No command covers this change. Look at it yourself.', run.proof?.commands.map(c => `- ${c.ok ? 'passed' : 'FAILED'}: \`${c.line}\``), run.proof?.skipped?.map(s => `- not run: ${s.path}, ${s.why}`)),
    ...section('Review', review?.summary, review?.findings?.map(f => `- ${f.severity}: ${f.file}:${f.line}: ${f.what}`)),
    ...section('Questions for you', design?.questions?.map(q => `- ${q}`), design?.decision && `- Decision to accept: ${design.decision}`),
    ...section('You sent it back', run.remarks?.map(r => `- ${r}`)),
    ...section('Cost', stages.length && ['| Stage | Rounds | USD | Tokens in | Tokens out | Minutes |', '|---|---|---|---|---|---|', ...stages.map(([n, l]) => row(n, l)), row('all', run.stages)]),
    ...section('Look at it', '```text', held && `git diff ${run.base}...${run.branch}`, run.status === 'landed' && `${me} deliver ${run.id}`, held && `${me} sendback ${run.id} "what to change"`,
      run.status !== 'dropped' && `${me} drop ${run.id} "why"`, run.status === 'dropped' && `${me} runs`, '```')].join('\n')
}
