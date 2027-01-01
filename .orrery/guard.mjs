// .orrery/guard.mjs: run by Claude Code itself, never by Claude.
// Keeps both loops going, and guards vision.md, workflow.md and the loop's own files.
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

const input = JSON.parse(fs.readFileSync(0, 'utf8'))
// Most commands name nothing that is protected and no loop runs here: done, before anything else is loaded
const said = JSON.stringify(input.tool_input ?? '')
if (input.hook_event_name === 'PreToolUse' && !/orrery|claude|vision|workflow|approvals|guard|product|settings|[*?[$~]|\b(cd|rm|mv|del|ri|git)\b|remove-item|move-item/i.test(said)
  && !fs.readdirSync(import.meta.dirname).some(f => f.startsWith('session-'))) process.exit(0)
const { dir, root, read, FILE, LOOPS, noteFile, blocks, idOf, merge, resting, adoptRules, logNote, quiet } = await import('./lib.mjs')
const { commands, writes, onlyReads, sends } = await import('./writes.mjs')
// Every refusal is recorded, so one that comes back again and again gets a rule instead (ask.mjs repeats)
const refused = (kind, text) => quiet(() => logNote({ kind, text: text.split('\n')[0].slice(0, 200), what: (input.tool_input?.command ?? input.tool_input?.file_path ?? '').slice(0, 300) }))
// ORRERY_GUARD=ask: nothing is refused outright. The question waits for the user's answer (a loop with nobody there is still refused).
const block = m => {
  if (input.hook_event_name === 'PreToolUse' && process.env.ORRERY_GUARD === 'ask') {
    console.log(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', permissionDecision: 'ask', permissionDecisionReason: m } })); process.exit(0)
  }
  if (input.hook_event_name === 'PreToolUse') refused('block', m); console.error(m); process.exit(2)
}
// The loops themselves are rewritten on this branch, in a chat with the user: nothing is asked or refused there while no loop runs in this folder.
const onBranch = read(FILE.gitDir + '/HEAD').match(/^ref: refs\/heads\/(.+)$/m)?.[1]
if (input.hook_event_name === 'PreToolUse' && onBranch === 'feat/enhance-loop' && !fs.readdirSync(dir).some(f => f.startsWith('session-'))) process.exit(0)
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
  adoptRules()    // what the user merged into main is no change without approval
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

// Auto mode refused a command of a loop: record it, and let it stand
if (input.hook_event_name === 'PermissionDenied') {
  if (mine) refused('denial', input.reason ?? 'no reason given')
  process.exit(0)
}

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

// One guard at a time, in case two sessions are open. Not before each tool: that must stay quick.
const lock = dir + '/.lock'
if (input.hook_event_name !== 'PreToolUse') try {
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

// 4. Claude is about to use a tool. Only a change of a protected file counts, never a look at it.
//    In a chat: a question, and only for what is yours to decide. In a loop alone: refused, and for the loop's other files too.
const ask = reason => {
  console.log(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse',
    permissionDecision: 'ask', permissionDecisionReason: reason } }))
  process.exit(0)
}
const slash = p => p.replaceAll('\\', '/').replace(/^\/([a-z])\//i, '$1:/')
const home = slash(os.homedir()), here = slash(path.resolve(root))
// What each protected file is, for the question
const YOURS = [
  [here + '/product/vision.md', 'the product vision'], [here + '/product/approvals.md', 'your answers to the loops'],
  [here + '/.orrery/workflow.md', 'the steps the loops follow'], [here + '/.orrery/guard.mjs', 'the guard itself'],
  [here + '/.orrery/writes.mjs', 'the guard itself'], [here + '/.claude/settings.json', 'the permissions and hooks of this project'],
  [here + '/.claude/settings.local.json', 'your permissions in this project'],
  ...['settings.json', 'settings.local.json', 'CLAUDE.md', 'hooks', 'plugins', 'skills', 'agents', 'commands', 'scripts']
    .map(f => [`${home}/.claude/${f}`, 'your own Claude Code setup, for every project'])]
const LOOPS_OWN = [here + '/.orrery', ...['bucket.jsonl', 'bucket-builder.jsonl', 'bucket-ideator.jsonl', 'ideas.md'].map(f => `${here}/product/${f}`),
  ...['builder', 'ideator', 'ideas'].map(s => `${here}/.claude/skills/orrery-${s}`), ...['ideator', 'inventor', 'judge', 'developer', 'validator', 'merger'].map(a => `${here}/.claude/agents/${a}.md`),
  ...[FILE.approved, FILE.shared].map(d => slash(path.resolve(d)))].map(f => [f, 'a file of the loops'])
const list = alone ? [...YOURS, ...LOOPS_OWN] : YOURS
// The protected file that a change of this path reaches, or nothing
function reached({ path: p, whole }, cwd) {
  const q = slash(p).replace(/^(~|\$HOME|\$\{HOME\}|\$env:USERPROFILE)(?=\/|$)/i, () => home)
    .replace(/^(\$PWD|\$\{PWD\}|\$CLAUDE_PROJECT_DIR|\$\{CLAUDE_PROJECT_DIR\})(?=\/|$)/, () => here)
  const full = slash(path.resolve(cwd, q)).toLowerCase()
  const glob = /[*?[]/.test(full) && RegExp('^' + full.replace(/[.+^${}()|\\]/g, '\\$&').replace(/\*+/g, '.*').replace(/\?/g, '.').replace(/\[(?![^\]]+\])/g, '\\[') + '(/|$)')
  return list.find(([f]) => {
    const low = f.toLowerCase()
    return full === low || full.startsWith(low + '/') || (whole && low.startsWith(full === '/' ? full : full + '/')) || (glob && glob.test(low))
  })
}
const t = input.tool_input ?? {}, cmd = (t.command ?? '').trim(), cwd = input.cwd || root
const file = slash(t.file_path ?? t.notebook_path ?? '')
if (mine && cmd && sends(cmd))
  block('The loops never push, publish, merge or switch branches by hand: the scripts exchange ideas through main, and the user does the rest in their own terminal. To save a finished run: node .orrery/step.mjs builder commit "what changed".')

// The loops' own files in .orrery. Orrery itself keeps a config.toml in folders of that name, which is not theirs.
const OWN = /\.orrery\/(step|bucket|features|batch|judge|guard|writes|lib|sync|ask|start|config\.json|workflow|security|state|session|stop|user|note|log|scans)\b|\.orrery\/[^\s/]*[*?[]|\.orrery\/?['"]/
const NAMED = RegExp(`(?<![\\w-]\\/)(vision|workflow|approvals)\\.md|product\\/(vision|approvals)\\.md|bucket[\\w-]*\\.jsonl|orrery-(approved|loops)|${OWN.source}|\\.claude\\/(settings|hooks|plugins)`, 'i')
let hit = (file ? [{ path: file }] : writes(cmd)).map(w => reached(w, cwd)).find(Boolean)
// A program written in the command itself: it counts when it names a protected file and writes
if (!hit && cmd) for (const { code } of commands(cmd))
  if (/writeFile|appendFile|copyFile|createWriteStream|write_text|write_bytes|\.write\(|rename|unlink|rmSync|rmtree|remove\(|shutil|open\([^)]*['"][wa+]/.test(code))
    hit ??= list.find(([f]) => f === here + '/.orrery' ? OWN.test(slash(code)) : code.includes(f.startsWith(here) ? f.slice(here.length + 1) : f.slice(home.length + 1)))

if (alone) {    // a loop runs alone and reads text written by strangers
  if (hit) block(`Locked: ${hit[0].replace(here + '/', '')} is ${hit[1]}. Use bucket.mjs for the bucket. For the vision or workflow, write a file in product/proposals/.`)
  const full = file && slash(path.resolve(cwd, file)).toLowerCase()
  if (file && mine === 'ideator' && full.startsWith(here.toLowerCase() + '/') && !/\/product\/proposals\/[^/]+\.md$/.test(full))
    block('The ideator only looks and suggests. The builder changes the product.')
  // A command whose effect the text does not show, on a file of the loops: not when nobody is watching
  const known = c => /^(cp|mv|rm|touch|mkdir|tee)$/.test(c.verb) || (!c.code && onlyReads([c.verb, ...c.args.map(a => `'${a.replaceAll("'", '')}'`)].join(' ')))
  const names = text => slash(text).match(NAMED)
  // Judged one command at a time: what stands beside a harmless look does not make it a change.
  // Not when the name reaches another command through a variable, $(...), xargs or a read loop: then all of them count.
  const passed = names((cmd.match(/\b\w+=\S*|\$\([^)]*\)|`[^`]*`|<\([^)]*\)/g) ?? []).join('\n')) || (/\b(read|xargs)\b/.test(cmd) && names(cmd))
  const named = cmd && commands(cmd).filter(c => !known(c)).map(c => passed || names([c.verb, ...c.args, c.code].join(' '))).find(Boolean)
  if (cmd && commands(cmd).some(c => c.verb === 'node' && /\.orrery\/ask\.mjs answer\b/.test(slash(c.args.join(' '))))) block('Only the user answers, and they are not here. Carry on without the answer.')
  if (named) block(`This command may change ${named[0]}, a file of the loops. Read it with cat, grep, git diff or the Read tool.`)
} else {
  const yes = cmd && commands(cmd).find(c => c.verb === 'node' && /\.orrery\/step\.mjs (accept|\w+ stop)\b/.test(slash(c.args.join(' '))))
  if (yes) ask(/accept/.test(yes.args.join(' ')) ? 'Accept the vision and workflow as they are now, for the loops to follow?' : `Stop the ${yes.args[1]} loop?`)
  if (hit) ask(`This changes ${hit[0].replace(here + '/', '').replace(home, '~')}: ${hit[1]}. Allow it?`)
}
const start = cmd.match(/^node \.orrery\/step\.mjs (builder|ideator) start$/)?.[1]
if (start) fs.writeFileSync(`${dir}/session-${start}`, input.session_id)
