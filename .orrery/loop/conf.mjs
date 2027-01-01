// .orrery/loop/conf.mjs: the loop's settings and paths, read once. Every other module of the loop imports from here.
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

const here = import.meta.dirname
/** The checkout that holds these scripts. Sessions run in other worktrees and reach the scripts by this path. */
export const home = path.resolve(here, '..', '..').replaceAll('\\', '/')
const file = JSON.parse(fs.readFileSync(`${home}/.orrery/config.json`, 'utf8')).loop ?? {}
const DEFAULTS = { base: 'main', worktrees: '../loop-runs', inbox: 40, unreviewed: 15, itemsPerRun: 5, fixesPerRun: 2, rounds: 3, ideasPerScout: 6,
  products: ['harness', 'desktop'], caps: { designLines: 150, briefLines: 40, commentShare: 0.1, readBytes: 40000, webCalls: 30, outputChars: 6000 },
  bench: { jobs: 10, testThreads: 6, e2e: false }, stages: {} }
export const conf = { ...DEFAULTS, ...file, caps: { ...DEFAULTS.caps, ...file.caps }, bench: { ...DEFAULTS.bench, ...file.bench } }

const worktrees = path.resolve(home, conf.worktrees).replaceAll('\\', '/')
export const paths = { home, runs: `${home}/.orrery/runs`, index: `${home}/.orrery/index`, stages: `${home}/.orrery/loop/stages`,
  worktrees, bench: `${worktrees}/bench`, guard: `${home}/.orrery/loop/guard.mjs`, cli: `${home}/.orrery/loop.mjs` }

/** One stage's row of the table in config.json. */
export function stage(name) {
  const s = conf.stages[name]
  if (!s) throw Error(`No stage "${name}" in .orrery/config.json (loop.stages). There are: ${Object.keys(conf.stages).join(', ')}`)
  return { name, tools: '', budget: 1, writes: false, ...s }
}

/** Serena's binary, or nothing: a stage then runs without it. uv installs it outside PATH. */
export function findSerena() {
  const exe = process.platform === 'win32' ? 'serena.exe' : 'serena'
  const dirs = [...(process.env.PATH ?? '').split(path.delimiter), path.join(os.homedir(), '.local', 'bin')]
  return dirs.map(d => path.join(d, exe)).find(f => fs.existsSync(f))?.replaceAll('\\', '/')
}

// Serena's tools a stage may call: reads by symbol. Its context file (serena-read.yml) hides every other one from the session.
// No symbol edits: Serena saves through the language server, and rust-analyzer then runs cargo check in the run's folder.
const SERENA = ['get_symbols_overview', 'find_symbol', 'find_referencing_symbols', 'find_implementations', 'find_declaration']
/** Does a stage read by symbol? Then runs get a warm copy of Serena's cache (runs.mjs). */
export const usesSerena = () => Object.values(conf.stages).some(s => s.mcp === 'serena') && !!findSerena()
// One tool per operation, never Serena's REPL: the REPL runs Python, which the guard cannot read.
/** The MCP servers of one stage, as the file --mcp-config reads. Empty when the stage has none or the server is not installed. */
export function mcpFor(stageName, cwd) {
  const s = stage(stageName), serena = s.mcp === 'serena' && findSerena()
  return { mcpServers: serena ? { serena: { command: serena, args: ['start-mcp-server', '--context', `${home}/.orrery/loop/serena-read.yml`,
    '--project', cwd, '--agent-interface', 'tools', '--enable-web-dashboard', 'False', '--open-web-dashboard', 'False'] } } : {} }
}

// Shell commands a session may run without asking. Everything else is refused: a headless session has nobody to ask.
const READS = ['git status', 'git diff', 'git log', 'git show', 'git ls-files', 'git grep', 'git blame', 'ls', 'rg', 'grep', 'wc', 'head', 'tail', 'sed -n', 'cat', 'find',
  'sort', 'uniq', 'cut', 'tr', 'echo', 'pwd', 'stat', 'du', 'diff', 'jq']
/** Said to every session, so it does not spend turns on commands the allow list refuses. */
export const SHELL_NOTE = 'Search with Grep and Glob, read with Read. The shell is for git status, git diff, git log, git show, rg, ls, wc and sed -n: one command per call, paths from the repository root, no cd. Any other command is refused.'
/** The settings of one stage's session: what --settings reads. No rules files, the guard before every tool call, a short allow list. */
export function settingsFor(stageName, cwd) {
  const s = stage(stageName), own = [`node ${paths.cli} check`, `node "${paths.cli}" check`, `node ${home}/.orrery/bucket.mjs list`]
  const serena = mcpFor(stageName, cwd).mcpServers.serena ? SERENA.map(t => `mcp__serena__${t}`) : []
  // How a session deletes or moves a file: the guard keeps both inside the run
  const moves = s.writes ? ['git rm', 'git mv'] : []
  return {
    claudeMdExcludes: ['**/CLAUDE.md', '**/CLAUDE.local.md', '**/.claude/rules/**'],
    permissions: { allow: ['Read', 'Grep', 'Glob', ...(s.writes ? ['Edit', 'Write'] : []), ...(/WebSearch/.test(s.tools) ? ['WebSearch', 'WebFetch'] : []),
      ...[...READS, ...moves, ...own].flatMap(c => [`Bash(${c})`, `Bash(${c} *)`]), ...serena], deny: ['Agent', 'Skill'] },
    hooks: { PreToolUse: [{ matcher: 'Bash|PowerShell|Read|Edit|Write|NotebookEdit|WebFetch|WebSearch', hooks: [{ type: 'command', command: `node "${paths.guard}"`, timeout: 15 }] }] },
  }
}

/** The environment of a session: no API key (a key wins over the login, and the run would be billed to it), no memory, and what the guard reads. */
export function envFor(stageName, run, cwd) {
  const env = { ...process.env, CLAUDE_CODE_DISABLE_AUTO_MEMORY: '1', ORRERY_LOOP_HOME: home, ORRERY_STAGE: stageName, ORRERY_RUN: run ?? '', ORRERY_RUN_DIR: cwd ?? '' }
  for (const k of ['ANTHROPIC_API_KEY', 'ANTHROPIC_AUTH_TOKEN', 'ORRERY_SESSION']) delete env[k]
  return env
}
