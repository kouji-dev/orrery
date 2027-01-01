// .orrery/loop/builder.mjs: take -> design -> build -> prove -> review -> land, one run at a time
import fs from 'node:fs'
import { conf, paths } from './conf.mjs'
import { changed, addedDiff, stat } from './git.mjs'
import { buildPrompt, runStage } from './session.mjs'
import * as runs from './runs.mjs'
import { BUCKET, items, laneOf, waitsFor } from '../lib.mjs'

const ALONE = ['crash', 'security']
const standing = i => i.kind === 'crash' || (i.kind === 'security' && i.priority === 1) || (i.kind === 'bug' && !!i.failing)

/** The items of the next run, best first, or null when nothing is ready. */
export function take(all, { unreviewed = [], taken = [], built = [] } = {}) {
  const held = new Set(taken), full = unreviewed.length >= conf.unreviewed, done = new Set(built)
  all = all.map(i => done.has(i.id) ? { ...i, status: 'built' } : i)
  const place = i => i.kind === 'crash' ? 0 : i.kept ? (i.kind === 'feature' ? 1 : 2) : 3
  const ready = all.filter(i => i.status === 'new' && !i.pool && !held.has(i.id) && (i.kept || standing(i)) && !waitsFor(i, all).length)
    .filter(i => !full || ALONE.includes(i.kind) || laneOf(i, all) === 'fixes' || (i.kept && i.priority === 1))
    .sort((x, y) => place(x) - place(y) || x.priority - y.priority || (y.size === 'big') - (x.size === 'big') || String(x.time ?? '').localeCompare(String(y.time ?? '')))
  const [first] = ready
  if (!first) return null
  const picked = [first]
  if (!ALONE.includes(first.kind) && first.group) for (const i of ready) {
    if (picked.length >= conf.itemsPerRun) break
    if (i === first || i.group !== first.group || ALONE.includes(i.kind)) continue
    if (i.kept || picked.filter(p => !p.kept).length < conf.fixesPerRun) picked.push(i)
  }
  return { items: picked, subject: first.title }
}

/** A run that cannot go on. `halt`: no session works at all, so the next run would end the same way. */
class Stop extends Error { constructor(why, halt = false) { super(why); this.halt = halt } }
const list = reasons => reasons.map(r => `- ${r}`).join('\n')
const again = reasons => `Your work does not pass yet:\n\n${list(reasons)}\n\nFix the cause of each one, then give your whole answer again.`

// One call of a stage: { answer, ok, reasons }. Throws Stop when another round cannot help.
async function ask(run, stage, round, prompt, gate, resume) {
  const r = await runStage({ stage, cwd: run.dir, prompt, run: run.id, resume }), answer = r.ok ? r.output : null
  const g = !answer ? { ok: false, reasons: [r.error] } : answer.blocked ? { ok: false, reasons: [`blocked: ${answer.blocked}`] } : await gate(answer)
  if (answer) run.answers[stage] = answer
  runs.record(run, { stage, round, ok: g.ok, reasons: g.reasons ?? [], sessionId: r.sessionId, costUsd: r.costUsd, usage: r.usage, ms: r.ms })
  if (!answer && !r.costUsd && !r.timedOut) throw new Stop(`No session works: ${r.error}`, true)    // not logged in, a usage limit, no binary
  if (answer?.blocked) throw new Stop(`${stage} is blocked: ${answer.blocked}`)
  if (g.park) throw new Stop(`${stage} needs your word: ${g.reasons.join('; ')}`)
  return { answer, ok: g.ok, reasons: g.reasons ?? [] }
}
// Until the gate passes. The same session hears why it did not.
async function until(run, stage, prompt, gate, resume) {
  let r
  for (let n = 1; n <= conf.rounds; n++) {
    r = await ask(run, stage, n, prompt, gate, resume)
    if (r.ok) return r.answer
    prompt = again(r.reasons); resume = run.sessions[stage]
  }
  throw new Stop(`${stage} did not pass in ${conf.rounds} rounds:\n${list(r.reasons)}`)
}

/** After a failed proof: may the build try again? `s` is kept between the proofs of one run. A proof with fewer failing tests than any before
 *  earns the rounds again, since that session gets there; three times as many proofs in all is the end. */
export function goesOn(s, commands, n, rounds = conf.rounds) {
  const failing = commands.filter(c => !c.ok).reduce((k, c) => k + Math.max(1, (c.tail.match(/^test .+ \.\.\. FAILED$|^\s*(not ok|✖|×|FAIL)\s/gm) ?? []).length), 0)
  if (failing < (s.best ?? Infinity)) Object.assign(s, { best: failing, left: rounds })
  return --s.left > 0 && n < rounds * 3
}

const itemText = i => [`- ${i.id} | ${i.kind} | P${i.priority} | ${i.title}`, i.detail, i.scope && `Smaller, says the user. Leave out: ${i.scope}`, i.note && `The user notes: ${i.note}`, i.hint && `Hint: ${i.hint}`]
  .filter(Boolean).join('\n  ')
const fileText = d => [...d.files.map(f => `- ${f.path}${f.new ? ' (new)' : ''}: ${f.change}${f.read.length ? ` Read ${f.read.join(', ')}` : ''}`), ...d.docs.map(p => `- ${p} (docs)`)].join('\n')

// From a build prompt to a run that is proven and reviewed
async function make(run, prompt, resume) {
  const gates = await import('./gates.mjs'), bench = await import('./bench.mjs'), { design } = run.answers
  // The bucket lines of a run that landed before are the script's own, not the session's
  const mine = c => run.sha && c.path === BUCKET.builder
  const gate = answer => gates.buildGate({ design, answer, changed: changed(run.dir).filter(c => !mine(c)), diff: addedDiff(run.dir) }, { caps: conf.caps })
  const fix = reasons => until(run, 'build', again(reasons), gate, run.sessions.build)
  const prove = async () => {
    for (let n = 1, progress = {}; ; n++) {
      const start = Date.now(), p = await bench.prove(run.dir, { also: run.answers.build?.tests ?? [] })
      const reasons = p.ok ? [] : p.commands.filter(c => !c.ok).map(c => `\`${c.line}\` failed:\n${c.tail}`)
      run.proof = { ok: p.ok, commands: p.commands.map(({ line, ok, ms }) => ({ line, ok, ms })), skipped: p.skipped }
      fs.writeFileSync(`${paths.runs}/${run.id}/prove.json`, JSON.stringify(p, null, 1))
      runs.record(run, { stage: 'prove', round: n, ok: p.ok, reasons, ms: Date.now() - start })
      if (p.ok) return
      if (!reasons.length) throw new Stop(`The bench could not prove the run: ${(p.reasons ?? ['it gave no reason']).join('; ')}`)
      if (!goesOn(progress, p.commands, n)) throw new Stop(`The tests did not pass in ${n} rounds:\n${list(reasons)}`)
      await fix(reasons)
    }
  }
  await until(run, 'build', prompt, gate, resume)
  await prove()
  const files = () => stat(run.dir).map(f => `- ${f.path} +${f.added} -${f.removed}`).join('\n')
  const left = b => [...b.outside.map(o => `- ${o.path} is not in the design: ${o.why}`), ...(b.unchanged ?? []).map(o => `- ${o.path} is in the design and did not change: ${o.why}`)].join('\n') || 'Nowhere.'
  let brief = buildPrompt('review', { design: design.design, stat: files(), left: left(run.answers.build) }), session
  for (let n = 1; ; n++) {
    const r = await ask(run, 'review', n, brief, gates.reviewGate, session)
    if (r.ok) return
    if (n >= conf.rounds) throw new Stop(`The review did not pass in ${n} rounds:\n${list(r.reasons)}`)
    session = run.sessions.review
    if (!r.answer) { brief = again(r.reasons); continue }
    await fix(r.reasons); await prove()
    brief = `The findings were sent back and the change is proven again. Read it again: say which findings are fixed, and whether the fixes broke something.\n\n${files()}`
  }
}

// A commit may become public before the fix is released, so it does not say what the hole was
function land(run) {
  const secret = run.items.some(i => i.kind === 'security'), { build, design } = run.answers
  if (secret) return runs.land(run, { subject: 'fix: a security problem' })
  // The design found every item in the code: the commit holds the bucket lines alone, and the proof is the person's to check
  if (!build) return runs.land(run, { subject: `chore: built already, ${run.subject}`, body: design.built })
  return runs.land(run, { subject: `${run.items.some(i => !['bug', 'crash'].includes(i.kind)) ? 'feat' : 'fix'}: ${run.subject}`, body: build.summary })
}
// Runs `work` and lands it, or parks the run. Returns false when the loop must stop.
async function finish(run, work) {
  try { await work(); land(run); console.log(`${run.id} landed on ${run.branch}: ${run.subject}`) } catch (e) {
    const halt = !(e instanceof Stop) || e.halt
    // Nothing is written and no session works: the items wait again
    if (e.halt && run.status === 'open' && !run.answers.design) runs.drop(run, e.message); else runs.park(run, e.message)
    console.log(`${run.id} is ${run.status}: ${e.message}`)
    return !halt
  }
  return true
}

/** Builds until nothing is ready, or `max` runs. `dry`: only what the next run would take. */
export async function build({ max = Infinity, dry = false } = {}) {
  const done = []
  if (!dry) for (const run of runs.listRuns()) if (run.status === 'open' && !runs.working(run)) runs.park(run, 'The script was stopped in the middle of it.')
  while (done.length < max) {
    const live = runs.listRuns().filter(r => r.status !== 'dropped'), ids = l => l.flatMap(r => r.items.map(i => i.id)), waiting = runs.unreviewed()
    // A run that is in the base is built, also while this folder has not pulled its bucket lines: what waited for it is free
    const next = take(items(), { unreviewed: waiting, taken: ids(live), built: ids(live.filter(r => r.status === 'landed' && !waiting.includes(r.branch))) })
    if (dry) return next ? [next] : []
    if (!next) break
    const gates = await import('./gates.mjs')
    await (await import('./index.mjs')).writeIndex()
    const run = runs.openRun(next)
    done.push(run)
    console.log(`${run.id} started from ${run.base} with ${run.items.length} item(s): ${run.subject}`)
    const on = await finish(run, async () => {
      const design = await until(run, 'design', buildPrompt('design', { items: run.items.map(itemText).join('\n'), map: `${paths.index}/map.md`, designLines: conf.caps.designLines }),
        d => gates.designGate(d, { caps: conf.caps, fileExists: p => fs.existsSync(`${run.dir}/${p}`) }))
      fs.writeFileSync(`${paths.runs}/${run.id}/design.md`, design.design + '\n')
      if (design.built?.trim()) return
      await make(run, buildPrompt('build', { design: design.design, files: fileText(design), tests: design.tests.map(t => `- ${t.path}: ${t.name}. Proves: ${t.proves}`).join('\n'), check: `\`node "${paths.cli}" check\`` }))
    })
    if (!on) { console.error('The loop stops here. Fix that, then start it again: node .orrery/loop.mjs build'); break }
  }
  return done
}

/** Builds a landed or parked run again with the user's remark, in the session that built it. */
export async function sendback(id, why) {
  const run = runs.loadRun(id)
  if (!why) throw Error(`Say what to change: node .orrery/loop.mjs sendback ${id} "what to change"`)
  if (!run.answers.design || !run.sessions.build) throw Error(`${id} was never built, so there is nothing to change. Drop it, then its items wait again: node .orrery/loop.mjs drop ${id} "why"`)
  runs.reopen(run)
  run.remarks = [...(run.remarks ?? []), why]
  await finish(run, () => make(run, `The user looked at the result and sends it back:\n\n${why}\n\nChange the work that is in this folder, tests and docs included, then give your whole answer again.`, run.sessions.build))
  return run
}
