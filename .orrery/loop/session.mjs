// .orrery/loop/session.mjs: starts one stage session of Claude Code and reads its answer
import fs from 'node:fs'
import path from 'node:path'
import { randomUUID } from 'node:crypto'
import { spawn } from 'node:child_process'
import { conf, paths, stage as row, settingsFor, mcpFor, envFor, SHELL_NOTE } from './conf.mjs'

/** The Claude Code binary. On Windows `claude` on PATH is a shell shim, which node cannot start without a shell: take the exe behind it. */
export function findClaude() {
  if (process.env.ORRERY_LOOP_CLAUDE) return process.env.ORRERY_LOOP_CLAUDE
  if (process.platform === 'win32') for (const d of (process.env.PATH ?? process.env.Path ?? '').split(path.delimiter).filter(Boolean))
    for (const f of [path.join(d, 'claude.exe'), path.join(d, 'node_modules', '@anthropic-ai', 'claude-code', 'bin', 'claude.exe')]) if (fs.existsSync(f)) return f.replaceAll('\\', '/')
  return 'claude'
}
/** What to start: [bin, ...args before the session's own]. A script runs with this node. */
export const launcher = (claude = findClaude()) => /\.m?js$/.test(claude) ? [process.execPath, claude] : [claude]

export function buildArgs({ stage, settingsFile, mcpFile, schema, resume, sessionId }) {
  const s = row(stage)
  return ['-p', '--model', s.model, '--effort', s.effort, '--max-budget-usd', String(s.budget), '--setting-sources', 'project', '--settings', settingsFile,
    '--disable-slash-commands', '--strict-mcp-config', ...(mcpFile ? ['--mcp-config', mcpFile] : []), '--tools', s.tools, ...(/Bash/.test(s.tools) ? ['--append-system-prompt', SHELL_NOTE] : []), '--json-schema', schema, '--output-format', 'json',
    ...(s.writes ? ['--permission-mode', 'acceptEdits'] : []), ...(resume ? ['--resume', resume] : ['--session-id', sessionId])]
}

/** A stage's brief with its {{names}} filled in, once: a {{name}} inside a value stays as it is. */
export function buildPrompt(stage, vars) {
  const file = `${paths.stages}/${stage}.md`
  if (!fs.existsSync(file)) throw Error(`The stage "${stage}" has no brief. Write ${file}`)
  return fs.readFileSync(file, 'utf8').replace(/\r/g, '').replace(/\{\{\s*([\w-]+)\s*\}\}/g, (_, name) => {
    if (!Object.hasOwn(vars, name) || vars[name] === undefined) throw Error(`The brief of "${stage}" asks for {{${name}}}, and the script gives no such value. Pass it, or take it out of ${file}`)
    return String(vars[name])
  })
}

/** What claude printed, as the result of runStage without its time. One object, or an array that holds one of type "result". */
export function parseResult(stdout) {
  const none = { ok: false, output: null, text: '', sessionId: undefined, costUsd: 0, usage: { in: 0, out: 0, cacheRead: 0, cacheWrite: 0 }, denials: [], turns: 0 }
  let r
  try { r = JSON.parse(stdout) } catch { return { ...none, error: `Claude printed no JSON: ${stdout.trim().slice(-500) || 'nothing'}` } }
  if (Array.isArray(r)) r = r.findLast(x => x?.type === 'result')
  if (!r || typeof r !== 'object') return { ...none, error: 'Claude printed no result. Try the same stage by hand with claude -p' }
  const u = r.usage ?? {}, output = r.structured_output && typeof r.structured_output === 'object' ? r.structured_output : null, text = typeof r.result === 'string' ? r.result : ''
  return { ok: !r.is_error && !!output, output, text, sessionId: r.session_id, costUsd: r.total_cost_usd ?? 0, denials: r.permission_denials ?? [], turns: r.num_turns ?? 0,
    usage: { in: u.input_tokens ?? 0, out: u.output_tokens ?? 0, cacheRead: u.cache_read_input_tokens ?? 0, cacheWrite: u.cache_creation_input_tokens ?? 0 },
    error: r.is_error ? `The session ended with an error: ${[r.subtype, text, ...(r.errors ?? [])].filter(Boolean).join(': ').slice(0, 500)}`
      : output ? undefined : 'The session gave no answer in the shape of its schema. Give the answer now.' }
}

/** One session of a stage. `run` is the run's id. Never throws for what the session did: see ok and error. */
export async function runStage({ stage, cwd, prompt, run, resume }) {
  const dir = `${paths.runs}/${run || '_'}`, settingsFile = `${dir}/settings.${stage}.json`, mcpFile = `${dir}/mcp.${stage}.json`, mcp = mcpFor(stage, cwd)
  const schema = JSON.stringify(JSON.parse(fs.readFileSync(`${paths.stages}/${stage}.schema.json`, 'utf8')))
  fs.mkdirSync(dir, { recursive: true })
  fs.writeFileSync(settingsFile, JSON.stringify(settingsFor(stage, cwd), null, 1))
  fs.writeFileSync(mcpFile, JSON.stringify(mcp, null, 1))
  const sessionId = resume ?? randomUUID(), start = Date.now(), minutes = conf.stageMinutes ?? 60
  const [bin, ...pre] = launcher()
  const args = buildArgs({ stage, settingsFile, mcpFile: Object.keys(mcp.mcpServers).length ? mcpFile : undefined, schema, resume, sessionId })
  const r = await new Promise(done => {
    const child = spawn(bin, [...pre, ...args], { cwd, env: envFor(stage, run, cwd), stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true })
    let out = '', err = ''
    // The answer does not wait for 'close': a process the session left behind could hold the pipes open
    const timer = setTimeout(() => { child.kill('SIGKILL'); done({ ...parseResult(''), timedOut: true, error: `The session ran longer than ${minutes} minutes and was stopped. Finish with what you have, or raise loop.stageMinutes` }) }, minutes * 60000)
    child.stdout.setEncoding('utf8').on('data', d => out += d)
    child.stderr.setEncoding('utf8').on('data', d => err = (err + d).slice(-2000))
    child.stdin.on('error', () => { })    // it ended before it read its prompt: 'close' says why
    child.on('error', e => { clearTimeout(timer); done({ ...parseResult(''), error: `Claude does not start (${e.message}). Install Claude Code, or set ORRERY_LOOP_CLAUDE to its path` }) })
    child.on('close', code => { clearTimeout(timer); const p = parseResult(out); done(out.trim() ? p : { ...p, error: `Claude ended with code ${code} and no answer: ${err.trim() || 'it said nothing'}` }) })
    child.stdin.end(prompt)
  })
  return { ...r, sessionId: r.sessionId ?? sessionId, ms: Date.now() - start }
}
