// .orrery/step.mjs <builder|ideator>: start, show, yes "reason", no "reason", done "result". At B11 also: builder commit "what changed"
// For you only: <builder|ideator> stop, and accept
import fs from 'node:fs'
import { execSync, execFileSync } from 'node:child_process'
import { dir, root, read, fail, FILE, LOOPS, noteFile, parse, config, resting, items, git, quiet, dirty, who, adoptRules, isFull, roundFor, notCompared } from './lib.mjs'
import { adopt, share, follow, news } from './sync.mjs'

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

// Vision and workflow must match the copies you approved. What you merged into main is approved too
adoptRules()
for (const f of ['vision', 'workflow']) {
  const ok = read(`${FILE.approved}/${f}.md`)
  if (!ok) fail('Not set up yet. Ask the user to start with: bash .orrery/start.sh')
  if (read(FILE[f]) !== ok) fail(`${f}.md is not the approved version. Stop and tell the user.`)
}
if (/WRITE YOUR/.test(read(FILE.vision))) fail('vision.md is still empty. Ask the user to write it.')

const steps = parse(read(FILE.workflow))
const branch = () => quiet(() => git('symbolic-ref', '--short', 'HEAD'))
if (cmd === 'start' && loop === 'builder' && [undefined, 'main'].includes(branch()))
  fail('The builder commits each run, so it needs a branch of its own. Ask the user to run: git worktree add ../orrery-builder -b builder-loop origin/main, and to start it there')

const show = () => {
  if ((s.at === FIRST || s.at === 'I2') && follow(loop))
    return console.log(`The user changed the rules of the loops on main, and they are in place here now. Load the orrery-${loop} skill again, then run: node .orrery/step.mjs ${loop} show`)
  if (loop === 'builder' && !['I1', 'I2'].includes(s.at)) news()
  const rest = resting(loop, s)
  if (rest) return console.log(`Resting: ${rest}. End your turn now. The half-hour pulse will wake you.`)
  if (read(noteFile(loop))) { console.log(read(noteFile(loop))); fs.rmSync(noteFile(loop)) }
  if (s.at === 'D1') console.log(roundFor(items(), s.round) === 'features' ? `This round is for features${isFull(items()) ? ', because the bucket is full of other things' : ''}: answer yes.`
    : 'This round is for what makes Orrery better and safer: answer no.')
  const n = steps[s.at]
  console.log(`Now at ${n.id} (${n.stage}): ${n.text}\n${n.detail}\n`
    + (n.skill ? `Load the ${n.skill} skill if it is not loaded yet.\n` : '')
    + `Then run: node .orrery/step.mjs ${loop} ${n.question ? '<yes or no>' : 'done'} "<reason or result>"`)
}

if (cmd === 'start') {
  if (![loop, 'user'].includes(who())) fail(`The ${who()} runs in this folder. Each loop needs a git worktree of its own.`)
  adopt(loop)
  s = { at: FIRST, fails: {}, ...s, on: true }
  if (!steps[s.at] || (s.at[0] === 'D') !== (loop === 'ideator')) s.at = FIRST
  delete s.restUntil; save(); show()
} else if (!s?.on) console.log('The user stopped the loop. Do nothing and end your turn.')
else if (cmd === 'show') show()
else if (cmd === 'commit') {    // one commit per run, on this branch, never pushed
  // The last run, also when an earlier try marked its items and then failed
  const run = items().filter(i => ['doing', 'built'].includes(i.status) && i.run).map(i => i.run).sort((x, y) => y.slice(3) - x.slice(3))[0]
  if (loop !== 'builder' || s.at !== 'B11' || !run) fail('Only at B11')
  if ([undefined, 'main'].includes(branch())) fail('Not on main. Ask the user for a branch of its own.')
  if (!why) fail('Say what changed')
  if (!dirty()) fail('There is nothing to commit')
  for (const i of items().filter(i => i.run === run && i.status === 'doing'))
    execFileSync(process.execPath, [dir + '/bucket.mjs', 'set', i.id, 'built', why.trim().split('\n')[0]])
  git('add', '-A')
  git('commit', '-q', '-m', why.trim() + `\n\nOrrery-Run: ${run}`)
  console.log(`Committed ${run} as ${git('rev-parse', '--short', 'HEAD')}. Its items are marked as built.`)
}
else if (resting(loop, s)) show()
else {
  const n = steps[s.at]
  if (!(n.question ? ['yes', 'no'] : ['done']).includes(cmd)) { show(); process.exit(1) }
  if (!why) fail('Give a reason or a result')
  if (n.id === 'B11' && (dirty() || items().some(i => i.status === 'doing')))
    fail('First commit the run: node .orrery/step.mjs builder commit "what changed"')
  const check = () => { try { execFileSync(process.execPath, [dir + '/features.mjs', 'check', n.id], { stdio: 'inherit' }) } catch { process.exit(1) } }
  if (n.id === 'D1') {
    check()    // what the user said since the last round comes first
    const round = roundFor(items(), s.round)
    if ((cmd === 'yes') !== (round === 'features')) { show(); process.exit(1) }
    s.round = round
  }
  // The feature round: features.mjs knows whether its part is done
  if (['D10', 'D11', 'D12', 'D13'].includes(n.id)) check()
  if (n.id === 'D9') {
    const left = notCompared(items()), drafts = items().some(i => i.status === 'draft')
    if (left.length) fail(`${left.length} open idea(s) are not compared with the bucket yet: ${left.slice(0, 8).map(i => i.id).join(', ')}. See them with: node .orrery/bucket.mjs compare`)
    if (cmd === 'yes' && !drafts) fail('Add the solution as a draft first, with the ids of the ideas it ends')
  }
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
  if (loop === 'ideator') share(n.id)
  if (go.first) console.log('First: ' + go.first)
  show()
}
