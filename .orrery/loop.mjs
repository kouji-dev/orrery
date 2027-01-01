// .orrery/loop.mjs: the commands of the loops. What each one does: .orrery/loop/README.md
import fs from 'node:fs'
import path from 'node:path'
import { spawnSync } from 'node:child_process'
import { conf, paths, findSerena, usesSerena } from './loop/conf.mjs'
import { fail, read } from './lib.mjs'
import * as runs from './loop/runs.mjs'
import { launcher } from './loop/session.mjs'

const argv = process.argv.slice(2), dry = argv.includes('--dry')
// An option with its value, taken out of the words that follow the command
const opt = name => { const k = argv.indexOf(name); return k < 0 ? undefined : argv.splice(k, 2)[1] ?? '' }
const count = opt('--max'), from = opt('--from'), max = count === undefined ? undefined : Number(count)
if (count !== undefined && !(Number.isInteger(max) && max > 0)) fail('--max takes a number of 1 or more: --max 3')
if (from === '') fail('--from takes a page or a file of this repository: --from https://example.com/features')
const [cmd, id, ...rest] = argv.filter(a => a !== '--dry'), why = rest.join(' ')
const cost = r => runs.spent(r.stages).toFixed(2)
const line = (r, status = r.status) => [r.id, status,![conf.base, `origin/${conf.base}`].includes(r.base) && `on ${r.base}`, `${r.items.length} item(s)`, `${cost(r)} USD`, r.subject, r.reason?.split('\n')[0]].filter(Boolean).join(' | ')

// Only what failed: a build session reads this
async function bench(what) {
  const r = await (await import('./loop/bench.mjs'))[what](path.resolve(process.env.ORRERY_RUN_DIR || process.cwd()).replaceAll('\\', '/'))
  const failed = r.commands?.filter(c => !c.ok) ?? []
  if (!r.ok) fail([...failed.map(c => `Failed: ${c.line}\n${c.tail}`), ...(r.reasons ?? [])].join('\n\n') || `The bench could not ${what} this folder`)
  console.log([`Passed: ${r.commands.length} command(s)`, ...(r.skipped ?? []).map(s => `Not covered: ${s.path}, ${s.why}`)].join('\n'))
}

function doctor() {
  let bad = 0
  const say = (ok, what, text) => { if (!ok) bad++; console.log(`${ok ? 'ok  ' : 'FIX '} ${what}: ${text}`) }
  const [major, minor] = process.versions.node.split('.').map(Number)
  say(major > 20 || (major === 20 && minor >= 11), 'node', `${process.versions.node}${major >= 20 ? '' : '. Install 20.11 or later'}`)
  const [bin, ...pre] = launcher(), v = spawnSync(bin, [...pre, '--version'], { encoding: 'utf8', timeout: 30000, windowsHide: true, input: '' })
  say(v.status === 0, 'claude', v.status === 0 ? `${v.stdout.trim()} at ${pre[0] ?? bin}` : `${bin} does not start. Install Claude Code, or set ORRERY_LOOP_CLAUDE to its path`)
  try { say(true, 'base', runs.baseRef()) } catch (e) { say(false, 'base', e.message) }
  say(true, 'serena', findSerena() ?? 'not installed, stages run without it')
  if (usesSerena()) say(fs.existsSync(`${paths.home}/.serena/cache`), 'serena cache', fs.existsSync(`${paths.home}/.serena/cache`) ? `${paths.home}/.serena` : 'none yet, so every run would index the whole repository. Build it once: node .orrery/loop.mjs index')
  say(!!process.env.CARGO_TARGET_DIR, 'CARGO_TARGET_DIR', process.env.CARGO_TARGET_DIR || 'not set, so the bench would fill a target folder of its own. Set it to the folder your worktrees share')
  for (const s of Object.keys(conf.stages)) {
    // A brief in parts (scout-looks.md): what a session reads is the brief with its longest part
    const count = t => t.trimEnd().split('\n').length, parts = fs.readdirSync(paths.stages).filter(f => f.startsWith(`${s}-`) && f.endsWith('.md')).map(f => count(read(`${paths.stages}/${f}`)))
    const text = read(`${paths.stages}/${s}.md`), lines = count(text) + Math.max(0, ...parts.map(n => n - 1))
    let schema; try { schema = JSON.parse(read(`${paths.stages}/${s}.schema.json`)) } catch { }
    const wrong = [!text && `write ${paths.stages}/${s}.md`, text && lines > conf.caps.briefLines && `its brief has ${lines} lines, cut it to ${conf.caps.briefLines}`,
      !schema && `write ${paths.stages}/${s}.schema.json as valid JSON`].filter(Boolean)
    say(!wrong.length, `stage ${s}`, wrong.join('; ') || `${lines} lines`)
  }
  say(true, 'ANTHROPIC_API_KEY', process.env.ANTHROPIC_API_KEY ? 'set in this shell, removed for sessions' : 'not set, sessions use your login')
  if (bad) process.exitCode = 1
}

const COMMANDS = {
  async build() {
    const done = await (await import('./loop/builder.mjs')).build({ max, dry })
    if (dry) return console.log(done[0]?.items.map(i => `${i.id} | P${i.priority} | ${i.kind} | ${i.title}`).join('\n') || 'Nothing is ready')
    console.log(done.map(line).join('\n') || 'Nothing is ready. Keep ideas on the ideas page, or review the runs that wait: node .orrery/loop.mjs runs')
  },
  async ideate() {
    const m = await import('./loop/ideator.mjs'), r = from ? await m.ideateFrom(from) : await m.ideate({ max })
    console.log(from ? `${r.read} feature(s) read: ${r.added} idea(s) added, ${r.refused} refused by a judge, ${r.left} gave no idea, ${r.known} known already` : `${r.rounds} round(s), ${r.added} idea(s) added`)
  },
  runs() {
    const { ref, lacks } = runs.chain(), waiting = runs.unreviewed()
    console.log(runs.listRuns().map(r => line(r, r.status === 'landed' && !waiting.includes(r.branch) ? `landed, in ${conf.base}` : r.status)).join('\n') || 'No runs yet')
    console.log(`The next run starts from ${ref}` + (lacks.length ? `, which lacks ${lacks.join(', ')}. Merge them with ${ref} into one branch, and name that branch in loop.startFrom (.orrery/config.json)` : ''))
  },
  show() { console.log(runs.card(runs.loadRun(id))) },
  async sendback() { const r = await (await import('./loop/builder.mjs')).sendback(id, why); console.log(line(r)); if (r.status !== 'landed') process.exitCode = 1 },
  async deliver() {
    const r = await runs.deliver(runs.loadRun(id), (await import('./loop/bench.mjs')).prove)
    console.log(`In ${conf.base} at ${r.sha.slice(0, 8)}: ${r.runs.join(', ')}` + (r.local ? '' : `\nThe branch ${conf.base} of this computer did not move: a folder has it checked out. Pull there`))
  },
  drop() { if (!why) fail('Say why: node .orrery/loop.mjs drop RUN "why"'); const r = runs.loadRun(id); runs.drop(r, why); console.log(`${r.id} is dropped. Its items wait again`) },
  async index() {
    console.log(Object.values(await (await import('./loop/index.mjs')).writeIndex()).join('\n'))
    if (!usesSerena()) return
    // Runs start from a copy of this cache. The languages count only the first time: after that Serena reads its project.yml
    const r = spawnSync(findSerena(), ['project', 'index', paths.home, ...(conf.serenaLanguages ?? ['rust', 'typescript']).flatMap(l => ['--ls', l]), '--log-level', 'ERROR'], { stdio: ['ignore', 'ignore', 'inherit'], windowsHide: true })
    if (r.status !== 0) fail('Serena could not index this folder. Try it by hand: serena project index .')
    console.log(`${paths.home}/.serena/cache`)
  },
  check: () => bench('check'), prove: () => bench('prove'), doctor,
}
if (!Object.hasOwn(COMMANDS, cmd ?? '')) fail(`Use: ${Object.keys(COMMANDS).join(', ')}. What each one does: .orrery/loop/README.md`)
try { await COMMANDS[cmd]() } catch (e) { fail(e.message) }
