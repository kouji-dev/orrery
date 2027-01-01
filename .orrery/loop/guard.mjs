// .orrery/loop/guard.mjs: the hook before every tool call of a stage session. It refuses, and says what to type instead.
// Limits: it reads a command's text, not the scripts a command runs. What it cannot read passes: the session's allow list is behind it.
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { commands, writes } from '../writes.mjs'

const slash = p => p.replaceAll('\\', '/').replace(/^\/([a-z])\//i, '$1:/')
const TMP = slash(os.tmpdir()), HOME = slash(os.homedir())
// posix on purpose: a drive path then reads the same on every system
const abs = (p, cwd) => path.posix.normalize(/^([a-z]:)?\//i.test(slash(p)) ? slash(p) : `${slash(cwd)}/${slash(p)}`).replace(/(.)\/$/, '$1')
const expand = (p, cwd, ctx) => slash(p).replace(/^(~|\$HOME|\$\{HOME\})(?=\/|$)/, () => HOME)
  .replace(/^(\/tmp|\$\{?(TMPDIR|TEMP|TMP)\}?)(?=\/|$)/, () => TMP).replace(/^\$\{?PWD\}?(?=\/|$)/, () => slash(cwd))
  .replace(/^\$\{?ORRERY_RUN_DIR\}?(?=\/|$)/, () => slash(ctx.runDir))
// The path inside a folder, or undefined when it is elsewhere
function inside(dir, full) {
  const d = dir && abs(dir, '/')
  return d && `${full}/`.toLowerCase().startsWith(`${d}/`.toLowerCase()) ? full.slice(d.length + 1) : undefined
}

const PNPM = 'This repository uses pnpm. Type pnpm add for a package, pnpm exec for an installed program, pnpm dlx for any other.'
const BY_NAME = 'This stops every program with that name, the user\'s own too. Stop one process by its id (kill PID), and only one you started.'
const COMMITS = 'The script commits and lands the run. Leave your changes in the folder.'
const BY_TOOL = 'Change a repo file with Edit or Write. To delete one: git rm PATH. To move one: git mv FROM TO.'
const READ_ONLY = 'This stage only reads. Put what you found in your answer.'
const bench = ctx => `Cargo and tests run only on the bench. To compile your change: node "${ctx.home}/.orrery/loop.mjs" check. Name your tests in your answer: the script runs them.`

/** Why a path may not be changed, or null. */
function locked(full, ctx) {
  const mine = inside(ctx.runDir, full), rel = mine ?? inside(ctx.home, full)
  if (/^\.(orrery|claude)(\/|$)/i.test(rel ?? '')) return 'The user and the loop\'s script own .orrery/ and .claude/. Leave the file, and say in your answer what should change.'
  if (/^product\/(bucket[^/]*\.jsonl$|ideas\.md$|designs(\/|$))/i.test(rel ?? '')) return 'The script writes the bucket, product/ideas.md and product/designs/. Put the text in your answer.'
  if (mine !== undefined) return ctx.writes === false ? READ_ONLY : null
  return rel === undefined && inside(TMP, full) !== undefined ? null : `This path is outside your run. Change files under ${ctx.runDir}, and keep scratch files under ${TMP}.`
}
function shellWrite(p, cwd, ctx) {
  if (/^(\/dev\/(null|stdout|stderr|tty|fd\/\d+)|nul)$/i.test(p)) return null
  if (ctx.writes === false) return READ_ONLY
  const q = expand(p, cwd, ctx)
  if (/[$`]/.test(q)) return null
  const full = abs(q, cwd)
  return locked(full, ctx) ?? (inside(ctx.runDir, full) === undefined ? null : BY_TOOL)
}

const RAW = /(^|\/)(product\/((bucket|[*?])[\w*?-]*\.jsonl|ideas\.md)|pnpm-lock\.yaml|Cargo\.lock)$/i
const raw = (full, ctx) => !RAW.test(full) ? null : /lock(\.yaml)?$/i.test(full) ? 'A lock file is generated and long. Search it with Grep for the package you need.'
  : `This file is generated and long. Read ${ctx.home}/.orrery/index/ideas.idx instead: it has one line per idea.`
const big = (full, ctx) => {
  const n = ctx.sizeOf?.(full)
  return n > ctx.caps.readBytes ? `This file is ${Math.round(n / 1024)} KB. Read a range (offset, limit) or search it with Grep first.` : null
}

// What follows the leading flags. valued: the flags whose next word is their value
const after = (args, valued) => { let i = 0; while (args[i]?.startsWith('-')) i += valued.test(args[i]) ? 2 : 1; return args.slice(i) }
const PNPM_VALUED = /^(--filter|-F|-C|--dir)$/, GIT_VALUED = /^(-C|-c|--git-dir|--work-tree|--namespace)$/
const bare = args => args.filter(a => !a.startsWith('-'))

/** A command that is refused whatever it touches, or null. */
function refused({ verb, args }, ctx) {
  const v = verb.toLowerCase(), all = args.join(' ')
  if (/^(npm|npx|yarn)$/.test(v)) return v === 'npm' && /^(view|publish)$/.test(bare(args)[0] ?? '') ? null : PNPM
  if (/^(pkill|killall)$/.test(v) || (v === 'taskkill' && /(^|\s)(\/{1,2}|-)im\b|imagename/i.test(all))
    || (v === 'stop-process' && (!args.length || args.some(a => /^-(n\w*|processn\w*)$/i.test(a))))) return BY_NAME
  if (/^(cargo.*|vitest|jest|pytest)$/.test(v) || (v === 'playwright' && args.includes('test')) || (v === 'node' && args.some(a => /^--test(-|=|$)/.test(a)))) return bench(ctx)
  if (v === 'pnpm') {
    let p = after(args, PNPM_VALUED)
    if (/^(run|run-script|exec|dlx)$/.test(p[0] ?? '')) p = after(p.slice(1), PNPM_VALUED)
    return /(^|:)(test|e2e)(:|$)|^t$/.test(p[0] ?? '') ? bench(ctx) : p.length ? refused({ verb: p[0], args: p.slice(1) }, ctx) : null
  }
  if (v === 'git') {
    const [sub, ...rest] = after(args, GIT_VALUED)
    if (/^(push|commit|merge|rebase|reset|switch|clean|pull|cherry-pick|revert|am)$/.test(sub ?? '') || (sub === 'checkout' && !rest.includes('--'))
      || (sub === 'stash' && !/^(list|show)$/.test(rest[0] ?? '')) || (sub === 'worktree' && rest[0] !== 'list')
      || (sub === 'branch' && rest.some(a => /^(-[dDmMcCf]|--(delete|move|copy|force))$/.test(a)))) return COMMITS
  }
  return null
}

// Changed paths that writes() does not see
function missed({ verb, args }) {
  if (verb === 'find') return args[0]?.startsWith('-') && args.some(a => /^-(delete|fprint.*|fls)$/.test(a)) ? ['.'] : []
  if (verb !== 'git') return []
  const [sub, ...rest] = after(args, GIT_VALUED), at = args.indexOf('-C'), out = rest.findIndex(a => /^--output(=|$)/.test(a))
  const files = [...(/^(checkout|restore|rm|mv)$/.test(sub ?? '') ? bare(rest) : sub === 'apply' && !rest.some(a => /^--(check|stat|numstat)$/.test(a)) ? ['.'] : []),
    ...(out >= 0 ? [rest[out].split('=')[1] ?? rest[out + 1] ?? '.'] : [])]
  return files.map(f => at >= 0 && at < args.length - rest.length && !/^([a-z]:)?[\\/]/i.test(f) ? `${args[at + 1]}/${f}` : f)
}
// Words that writes() takes for files: the script of sed -i and perl -pi, the mode of chmod
function notFiles({ verb, args }) {
  if (/^(chmod|chown)$/.test(verb)) return bare(args).slice(0, 1)
  if (!/^(sed|perl)$/.test(verb)) return []
  const given = args.flatMap((a, i) => /^-([a-zE]*[ef]|-expression|-file)$/.test(a) ? [args[i + 1]] : [])
  return given.length ? given : bare(args).slice(0, 1)
}
// Commands given to another program as its arguments
function nested({ verb, args }) {
  const c = /^cmd$/i.test(verb) ? args.findIndex(a => /^\/{1,2}[ck]$/i.test(a)) : -1
  if (c >= 0) return [args.slice(c + 1).join(' ')]
  const at = verb === 'find' ? args.findIndex(a => /^-(exec|ok)(dir)?$/.test(a)) : -1
  if (at < 0) return []
  const root = args[0].startsWith('-') ? '.' : args[0], end = args.findIndex((a, i) => i > at && /^[;+]$/.test(a))
  return [args.slice(at + 1, end < 0 ? undefined : end).map(a => `'${a.replaceAll('{}', root).replaceAll("'", '')}'`).join(' ')]
}
const WRITES = /writeFile|writeText|appendFile|copyFile|createWriteStream|write_text|write_bytes|(?<!std(out|err))\.write\(|rename|unlink|rmSync|rmtree|os\.remove\(|shutil\.|open\([^)]*,\s*(mode\s*=\s*)?['"][rbt]*[wax+]/

// The files a command prints: { files, whole }. whole: all of it, however long
function prints({ verb, args }) {
  if (/^(cat|bat|less|more|nl|tac|get-content)$/i.test(verb)) return { files: bare(args), whole: true }
  if (/^(head|tail)$/.test(verb) && !args.some(a => /^-(n|c|\d)|^--(lines|bytes)/.test(a))) return { files: bare(args), whole: false }
  if (verb === 'sed') {
    const scripts = notFiles({ verb, args })
    if (!args.some(a => /^-[a-zE]*n|^--(quiet|silent)$/.test(a)) || !scripts.some(s => /[\d/]/.test(s ?? '')) || scripts.includes('1,$p')) return { files: bare(args).filter(a => !scripts.includes(a)), whole: true }
  }
  return { files: [], whole: false }
}

function shell(text, cwd, ctx) {
  // The parser takes rtk off, not rtk's own word for "run this"
  text = text.replace(/\brtk\s+(proxy|err|summary|test)\s+/g, '')
  const all = commands(text), skip = all.flatMap(notFiles)
  let here = cwd
  for (const c of all) {
    let why = refused(c, ctx) ?? (WRITES.test(c.code) ? ctx.writes === false ? READ_ONLY : BY_TOOL : null)
    // git rm and git mv are how a session deletes or moves a file: allowed where Edit and Write are
    const moves = c.verb === 'git' && /^(rm|mv)$/.test(after(c.args, GIT_VALUED)[0] ?? '') && ctx.writes !== false
    for (const p of missed(c)) why ??= moves ? locked(abs(expand(p, here, ctx), here), ctx) : shellWrite(p, here, ctx)
    if (moves) skip.push(...c.args)    // judged here: writes() would send them to Edit and Write
    const { files, whole } = prints(c)
    for (const f of files) { const full = abs(expand(f, here, ctx), here); why ??= raw(full, ctx) ?? (whole ? big(full, ctx) : null) }
    for (const t of nested(c)) why ??= shell(t, here, ctx)
    if (why) return why
    if (c.verb === 'cd') here = abs(expand(bare(c.args)[0] ?? '~', here, ctx), here)
  }
  for (const { path: p } of writes(text)) if (!skip.includes(p)) { const why = shellWrite(p, cwd, ctx); if (why) return why }
  return null
}

/** Refuse a tool call, or null. input: the hook's JSON. ctx: { stage, runDir, home, caps, sizeOf(path), webCalls, writes } */
export function decide(input, ctx) {
  const tool = input.tool_name, t = input.tool_input ?? {}, cwd = input.cwd || ctx.runDir || '/', file = t.file_path ?? t.notebook_path
  let why = null
  if (tool === 'PowerShell') why = 'Use Bash here.'
  else if (tool === 'Bash') why = shell(t.command ?? '', cwd, ctx)
  else if (/^(Edit|Write|NotebookEdit)$/.test(tool)) why = file ? locked(abs(file, cwd), ctx) : null
  else if (tool === 'Read' && file) {
    const full = abs(file, cwd)
    // An image or a PDF is not read as text: its bytes say nothing about its length
    why = raw(full, ctx) ?? (t.offset === undefined && t.limit === undefined && !/\.(png|jpe?g|gif|webp|pdf)$/i.test(full) ? big(full, ctx) : null)
  } else if (/^Web(Fetch|Search)$/.test(tool) && ctx.webCalls >= ctx.caps.webCalls)
    why = `This session used its ${ctx.caps.webCalls} web calls. Answer with what you have, and say what you could not check.`
  return why ? { deny: why } : null
}

const size = f => { try { const s = fs.statSync(f); return s.isFile() ? s.size : undefined } catch { return undefined } }

async function main() {
  const input = JSON.parse(fs.readFileSync(0, 'utf8')), env = process.env
  const { conf, home } = await import('./conf.mjs')
  const web = /^Web(Fetch|Search)$/.test(input.tool_name), count = path.join(os.tmpdir(), `orrery-loop-web-${String(input.session_id).replace(/[^\w-]/g, '')}`)
  const no = decide(input, { stage: env.ORRERY_STAGE, runDir: env.ORRERY_RUN_DIR || input.cwd, home: env.ORRERY_LOOP_HOME || home, caps: conf.caps,
    sizeOf: size, webCalls: web ? size(count) ?? 0 : 0, writes: conf.stages[env.ORRERY_STAGE]?.writes ?? false })
  if (no) console.log(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', permissionDecision: 'deny', permissionDecisionReason: no.deny } }))
  else if (web) fs.appendFileSync(count, '.')    // one byte per call: two calls at once both count
}

const real = f => { try { return fs.realpathSync(f).toLowerCase() } catch { return '' } }
if (process.argv[1] && real(process.argv[1]) === real(import.meta.filename))
  await main().catch(e => console.error('The guard failed, so this call was not checked: ' + e.message))
