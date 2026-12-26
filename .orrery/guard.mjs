// .orrery/guard.mjs: run by Claude Code itself, never by Claude.
// Keeps both loops going, and is the only code that can change vision.md or workflow.md.
import fs from 'node:fs'
import { dir, read, FILE, LOOPS, noteFile, blocks, idOf, merge, resting } from './lib.mjs'

const input = JSON.parse(fs.readFileSync(0, 'utf8'))
const block = m => { console.error(m); process.exit(2) }
const note = t => { for (const l in LOOPS) fs.appendFileSync(noteFile(l), t + '\n') }

function change(target, text) {    // the full new file, or an error
  if (target === 'workflow') return merge(read(FILE.workflow), text)
  if (/^## /m.test(text)) throw Error('Leave out ## headings')
  const [core, current] = read(FILE.vision).split(/^## Current$/m)
  if (current === undefined) throw Error('vision.md needs a "## Current" heading')
  return core + '## Current\n' + text + '\n'
}
// Put back a locked file that was changed some other way, and keep the changed copy
function restore() {
  for (const f of ['vision', 'workflow']) {
    const ok = read(`${FILE.approved}/${f}.md`)
    if (!ok || read(FILE[f]) === ok) continue
    if (read(FILE[f])) fs.copyFileSync(FILE[f], `${dir}/unapproved-${f}-${Date.now()}.md`)
    fs.writeFileSync(FILE[f], ok)
    note(`${f}.md was changed without approval, so it was put back. Tell the user.`)
  }
}
function approvals() {
  // 1. Is there an answer? Only an exact "yes" changes anything.
  const q = read(FILE.approvals).match(
    /^# Change the (vision|workflow)\?[\s\S]*?\n## Proposed\n([\s\S]*?)\n## Your answer[^\n]*\n([\s\S]*)$/)
  const answer = q?.[3].trim().toLowerCase()
  if (answer === 'yes') {
    try {
      const text = change(q[1], q[2].trim())
      fs.writeFileSync(FILE[q[1]], text)
      fs.writeFileSync(`${FILE.approved}/${q[1]}.md`, text)
      note(`The ${q[1]} change was approved.` + (q[1] === 'vision' ? ' Set the "later" ideas that now fit back to new.' : ''))
    } catch (e) { note('An approved change could not be applied: ' + e.message) }
  } else if (answer === 'no') note(`The ${q[1]} change was refused. Do not propose it again without new evidence.`)
  if (['yes', 'no'].includes(answer)) fs.writeFileSync(FILE.approvals, '')

  // 2. Ask the next question, one at a time.
  if (read(FILE.approvals).trim() || !fs.existsSync(FILE.proposals)) return
  const [draft] = fs.readdirSync(FILE.proposals).filter(f => f.endsWith('.md')).sort()
  if (!draft) return
  const [head, why, ...rest] = read(`${FILE.proposals}/${draft}`).trim().split('\n')
  const target = head.match(/^Target: (vision|workflow)$/)?.[1], text = rest.join('\n').trim()
  try {
    if (!target || !text) throw Error('line 1 is "Target: vision" or "Target: workflow", line 2 is why, then the text')
    change(target, text)
    const ids = blocks(text).map(idOf)
    const now = target === 'vision' ? read(FILE.vision).split(/^## Current$/m)[1].trim()
      : blocks(read(FILE.workflow)).filter(b => ids.includes(idOf(b))).join('').trim() || '(new steps)'
    fs.writeFileSync(FILE.approvals, `# Change the ${target}?\n\n${why}\n\n## Now\n${now}\n\n## Proposed\n${text}\n\n`
      + '## Your answer (write yes or no below, then save)\n')
  } catch (e) { note(`${draft} was rejected: ${e.message}`) }
  fs.rmSync(`${FILE.proposals}/${draft}`)
}

const mine = Object.keys(LOOPS).find(l => read(`${dir}/session-${l}`) === input.session_id)   // leave other sessions alone

// One guard at a time, in case two sessions are open
const lock = dir + '/.lock'
try {
  if (fs.existsSync(lock) && Date.now() - fs.statSync(lock).mtimeMs > 30000) fs.rmdirSync(lock)
  fs.mkdirSync(lock)
  try { if (mine) restore(); approvals() } finally { fs.rmdirSync(lock) }
} catch (e) { if (e.code !== 'EEXIST') block('Guard problem: ' + e.message) }


// 3. Claude is about to stop: send it back to its step.
const s = mine && read(`${dir}/state-${mine}.json`) ? JSON.parse(read(`${dir}/state-${mine}.json`)) : null
if (input.hook_event_name === 'SessionStart') {    // after a summary, a restart or a resume
  if (s?.on) console.log(`The Orrery ${mine} loop is running. Load the orrery-${mine} skill, then run: node .orrery/step.mjs ${mine} show`)
  process.exit(0)
}
if (input.hook_event_name === 'Stop') {
  if (s?.on && !resting(mine, s)) console.log(JSON.stringify({ decision: 'block',
    reason: `The ${mine} loop is still running. Run: node .orrery/step.mjs ${mine} show` }))
  process.exit(0)
}

// 4. Claude is about to use a tool: refuse anything that touches the locked files.
// This repository only: the app's data folder is named com.kouji.orrery, and two places in ~/.claude stay usable
const known = c => c.replaceAll('\\', '/').replace(/com\.kouji\.orrery/gi, 'app-data')
  .replace(/^node ~\/\.claude\/scripts\/cargo-shared-target\.mjs( --check| --json)?$/, 'cargo-check')
const t = input.tool_input ?? {}, cmd = (t.command ?? '').trim(), seen = known(cmd)
const path = (t.file_path ?? t.notebook_path ?? '').replaceAll('\\', '/')
const memory = /^[a-z]:\/Users\/[^/]+\/\.claude\/projects\/[^/]+\/memory\/[^/]+\.md$/i.test(path)
if (!memory && /(^|\/)product\/(vision|workflow|approvals)\.md$|(^|\/)product\/(bucket\.jsonl|ideas\.md)$|(^|\/)\.(orrery|claude)\//i.test(path))
  block('Locked. Use bucket.mjs for the bucket. For the vision or workflow, write a file in product/proposals/.')
if (path && !memory && mine === 'ideator' && !/(^|\/)product\/proposals\/[^/]+\.md$/.test(path))
  block('The ideator only looks and suggests. The builder changes the product.')
const allowed = /^node \.orrery\/(step|bucket)\.mjs( ([\w.:-]+|"[^"$`\\]*"|'[^']*'))+$/
if (/(vision|workflow|approvals)\.md|bucket\.jsonl|\.orrery|\.claude/i.test(seen)
  && (!allowed.test(cmd) || /step\.mjs (accept|\w+ stop)/.test(cmd)))
  block('Locked for shell commands. Open these files with the Read tool, and use plain words in reasons.')
const start = cmd.match(/^node \.orrery\/step\.mjs (builder|ideator) start$/)?.[1]
if (start) fs.writeFileSync(`${dir}/session-${start}`, input.session_id)
