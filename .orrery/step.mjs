// .orrery/step.mjs <builder|ideator>: start, show, yes "reason", no "reason", done "result".
// For you only: <builder|ideator> stop, and accept
import fs from 'node:fs'
import { execSync } from 'node:child_process'
import { dir, root, read, fail, FILE, LOOPS, noteFile, parse, config, resting, git, mainBranch } from './lib.mjs'

const [loop, cmd, why] = process.argv.slice(2)
const FIRST = LOOPS[loop]
if (!FIRST && loop !== 'accept') fail('Name the loop: builder or ideator')
const file = `${dir}/state-${loop}.json`
let s = read(file) ? JSON.parse(read(file)) : null
const save = () => fs.writeFileSync(file, JSON.stringify(s, null, 2))
if (cmd === 'stop') {
  if (s) { s.on = false; save() }
  console.log('Stopped. Start it again to continue from ' + (s?.at ?? FIRST))
  process.exit(0)
}

if (loop === 'accept') {    // you accept vision.md and workflow.md as they are now
  parse(read(FILE.workflow))
  fs.mkdirSync(FILE.approved, { recursive: true })
  for (const f of ['vision', 'workflow']) fs.writeFileSync(`${FILE.approved}/${f}.md`, read(FILE[f]))
  console.log('Accepted the current vision and workflow.')
  process.exit(0)
}

// Vision and workflow must match the copies you approved
for (const f of ['vision', 'workflow']) {
  const ok = read(`${FILE.approved}/${f}.md`)
  if (!ok) fail('Not set up yet. Ask the user to start with: bash .orrery/start.sh')
  if (read(FILE[f]) !== ok) fail(`${f}.md is not the approved version. Stop and tell the user.`)
}
if (/WRITE YOUR/.test(read(FILE.vision))) fail('vision.md is still empty. Ask the user to write it.')

const steps = parse(read(FILE.workflow))
// The ideator studies the main branch in its own folder, never the builder's unfinished work
function refreshMain() {
  const main = mainBranch()
  if (fs.existsSync(FILE.main)) git(['-C', FILE.main, 'checkout', '-q', '--detach', main])
  else git(['worktree', 'add', '-q', '--detach', FILE.main, main])
}
const show = () => {
  const rest = resting(loop, s)
  if (rest) return console.log(`Resting: ${rest}. End your turn now. The half-hour pulse will wake you.`)
  if (read(noteFile(loop))) { console.log(read(noteFile(loop))); fs.rmSync(noteFile(loop)) }
  if (s.at === 'D1') refreshMain()
  const n = steps[s.at]
  console.log(`Now at ${n.id} (${n.stage}): ${n.text}\n${n.detail}\n`
    + (n.skill ? `Load the ${n.skill} skill if it is not loaded yet.\n` : '')
    + `Then run: node .orrery/step.mjs ${loop} ${n.question ? '<yes or no>' : 'done'} "<reason or result>"`)
}

if (cmd === 'start') {
  s = { at: FIRST, fails: {}, ...s, on: true }
  if (!steps[s.at] || (s.at[0] === 'D') !== (loop === 'ideator')) s.at = FIRST
  delete s.restUntil; save(); show()
} else if (!s?.on) console.log('The user stopped the loop. Do nothing and end your turn.')
else if (cmd === 'show') show()
else if (resting(loop, s)) show()
else {
  const n = steps[s.at]
  if (!(n.question ? ['yes', 'no'] : ['done']).includes(cmd)) { show(); process.exit(1) }
  if (!why) fail('Give a reason or a result')
  let answer = cmd
  if (answer === 'yes' && config.proof?.[n.id]) {
    try { execSync(config.proof?.[n.id], { cwd: root, stdio: 'inherit' }) }
    catch { answer = 'no'; console.log('The check failed, so the answer is no.') }
  }
  const go = n.go[n.question ? answer : 'next']
  let to = go.to
  if (to === 'B2' && answer === 'no') {
    s.fails[n.id] = (s.fails[n.id] ?? 0) + 1
    if (s.fails[n.id] >= 3 && steps.P8) to = 'P8'    // the design is probably wrong
  }
  if (to === 'P8' || to === 'I1') s.fails = {}
  fs.appendFileSync(dir + '/log.jsonl',
    JSON.stringify({ time: new Date(), loop, step: n.id, answer, why, to }) + '\n')
  if (to === s.at) s.restUntil = Date.now() + 25 * 60000    // the same step again: wait a little first
  s.at = to; save()
  if (go.first) console.log('First: ' + go.first)
  show()
}
