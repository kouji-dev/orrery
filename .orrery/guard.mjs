// .orrery/guard.mjs: run by Claude Code itself, never by Claude.
// Keeps both loops going, and guards vision.md, workflow.md and the loop's own files.
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { dir, root, read, FILE, LOOPS, noteFile, blocks, idOf, merge, resting } from './lib.mjs'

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

// The user wrote to this loop: for half an hour a locked file is asked about, not refused.
// Automatic messages do not count. If one slips through, the worst case is a question that waits.
const userFile = `${dir}/user-${mine}`
if (input.hook_event_name === 'UserPromptSubmit') {
  const automatic = /^\s*(Orrery \w+ pulse:|\/orrery-|Another Claude session|\[SYSTEM NOTIFICATION|<(task-notification|agent-message|system-reminder)\b)/
  if (mine && !automatic.test(input.prompt ?? '')) fs.writeFileSync(userFile, '')
  process.exit(0)
}
const userHere = mine && fs.existsSync(userFile) && Date.now() - fs.statSync(userFile).mtimeMs < 30 * 60000
const alone = mine && !userHere

// One guard at a time, in case two sessions are open
const lock = dir + '/.lock'
try {
  if (fs.existsSync(lock) && Date.now() - fs.statSync(lock).mtimeMs > 30000) fs.rmdirSync(lock)
  fs.mkdirSync(lock)
  try { if (alone) restore(); approvals() } finally { fs.rmdirSync(lock) }
} catch (e) { if (e.code !== 'EEXIST') block('Guard problem: ' + e.message) }


// 3. Claude is about to stop: send it back to its step, but only if it did a step since the last stop.
// If not, it is talking with the user or waiting for subagents, so let it stop. The pulse resumes the loop.
const s = mine && read(`${dir}/state-${mine}.json`) ? JSON.parse(read(`${dir}/state-${mine}.json`)) : null
if (input.hook_event_name === 'SessionStart') {    // after a summary, a restart or a resume
  if (s?.on) console.log(`The Orrery ${mine} loop is running. Load the orrery-${mine} skill, then run: node .orrery/step.mjs ${mine} show`)
  process.exit(0)
}
if (input.hook_event_name === 'Stop') {
  if (s?.on && !resting(mine, s)) {
    const seen = `${dir}/stop-${mine}`
    const last = read(dir + '/log.jsonl').split('\n').filter(l => l.includes(`"loop":"${mine}"`)).at(-1) ?? ''
    if (last !== read(seen)) {
      fs.writeFileSync(seen, last)
      console.log(JSON.stringify({ decision: 'block',
        reason: `The ${mine} loop is still running. Run: node .orrery/step.mjs ${mine} show` }))
    }
  }
  process.exit(0)
}

// 4. Claude is about to use a tool. A locked file is refused in a loop, and asked about in a chat with you.
const ask = reason => {
  console.log(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse',
    permissionDecision: 'ask', permissionDecisionReason: reason } }))
  process.exit(0)
}
const slash = p => p.replaceAll('\\', '/').replace(/^\/([a-z])\//i, '$1:/')
const home = slash(os.homedir()), here = slash(path.resolve(root))
// The locked file a path points to, or nothing
function lockedFile(p, cwd) {
  const q = slash(p).replace(/^(~|\$HOME|\$\{HOME\}|\$env:USERPROFILE)(?=\/|$)/i, () => home)
    .replace(/^(\$PWD|\$\{PWD\}|\$CLAUDE_PROJECT_DIR)(?=\/|$)/, () => here)
  const full = slash(path.resolve(cwd, q)), low = full.toLowerCase()
  const inside = d => low === d.toLowerCase() || low.startsWith(d.toLowerCase() + '/')
  if (inside(home + '/.claude') && !/\/\.claude\/projects\/[^/]+\/memory(\/[^/]+\.md)?$/.test(low)) return full
  if (inside(slash(path.resolve(FILE.approved)))) return full
  if (inside(here + '/.claude') || inside(here + '/.orrery')) return full.slice(here.length + 1)
  if (inside(here) && /^product\/(vision\.md|workflow\.md|approvals\.md|bucket\.jsonl|ideas\.md)$/.test(low.slice(here.length + 1)))
    return full.slice(here.length + 1)
}
const t = input.tool_input ?? {}, cmd = (t.command ?? '').trim(), cwd = input.cwd || root
const file = slash(t.file_path ?? t.notebook_path ?? '')
const allowed = /^node \.orrery\/(step|bucket)\.mjs( ([\w.:-]+|"[^"$`\\]*"|'[^']*'))+$/
const free = (allowed.test(cmd) && !/step\.mjs (accept|\w+ stop)/.test(cmd))
  || /^node ~\/\.claude\/scripts\/cargo-shared-target\.mjs( --check| --json)?$/.test(cmd)

if (alone) {    // a loop runs alone and reads text written by strangers: always refuse, and by plain text
  if (file && lockedFile(file, cwd))
    block('Locked. Use bucket.mjs for the bucket. For the vision or workflow, write a file in product/proposals/.')
  if (file && mine === 'ideator' && !/(^|\/)product\/proposals\/[^/]+\.md$/.test(file) && !/\/\.claude\/projects\/[^/]+\/memory\/[^/]+\.md$/.test(file))
    block('The ideator only looks and suggests. The builder changes the product.')
  if (!free && /(vision|workflow|approvals)\.md|bucket\.jsonl|orrery-approved|\.orrery|\.claude/i.test(slash(cmd).replace(/com\.kouji\.orrery/gi, 'app-data')))
    block('Locked for shell commands. Open these files with the Read tool, and use plain words in reasons.')
} else {
  const hit = file ? lockedFile(file, cwd) : !free && cmd.split(/[\s"'`=<>|;&(),]+/).filter(Boolean)
    .map(w => /^(vision|workflow|approvals)\.md$|^bucket\.jsonl$/i.test(w) ? 'product/' + w : lockedFile(w, cwd)).find(Boolean)
  if (hit) ask(`The guard protects ${hit}. Allow this ${file ? 'change' : 'command'}?`)
}
const start = cmd.match(/^node \.orrery\/step\.mjs (builder|ideator) start$/)?.[1]
if (start) fs.writeFileSync(`${dir}/session-${start}`, input.session_id)
