// .orrery/loop/git.mjs: the git calls of the loop, each in a folder named by the caller
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { execFileSync } from 'node:child_process'

/** git in `dir`. Throws with git's own message. Never asks for a password. */
export const git = (dir, ...args) => execFileSync('git', args, { cwd: dir, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 300000,
  maxBuffer: 2 ** 28, env: { ...process.env, GIT_TERMINAL_PROMPT: '0' } }).replace(/\r/g, '').trimEnd()
export const quiet = f => { try { return f() } catch { } }
export const exists = (dir, ref) => !!quiet(() => git(dir, 'rev-parse', '-q', '--verify', ref + '^{commit}'))

/** What differs from HEAD in a worktree, untracked files included: [{ path, status }] with status A, M, D or R. */
export function changed(dir) {
  return git(dir, '-c', 'core.quotePath=false', 'status', '--porcelain', '--untracked-files=all').split('\n').filter(Boolean).map(l => {
    const code = l.slice(0, 2), p = l.slice(3).split(' -> ').at(-1).replace(/^"|"$/g, '')
    return { path: p, status: code.includes('?') || code.includes('A') ? 'A' : code.includes('D') ? 'D' : code.includes('R') ? 'R' : 'M' }
  })
}

// A worktree's state as a tree, without touching its index: a throwaway index beside it.
function treeOf(dir) {
  const index = path.join(os.tmpdir(), `orrery-loop-${process.pid}-${Date.now()}.idx`)
  const env = { ...process.env, GIT_INDEX_FILE: index, GIT_TERMINAL_PROMPT: '0' }, run = (...a) => execFileSync('git', a, { cwd: dir, env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 2 ** 28 }).trim()
  try { run('read-tree', 'HEAD'); run('add', '-A'); return run('write-tree') } finally { fs.rmSync(index, { force: true }) }
}
/** The worktree's state as a commit that no branch points to. The bench checks it out; the run's branch does not move. */
export function snapshot(dir) {
  const tree = treeOf(dir)
  return tree === git(dir, 'rev-parse', 'HEAD^{tree}') ? git(dir, 'rev-parse', 'HEAD')
    : execFileSync('git', ['commit-tree', tree, '-p', 'HEAD', '-m', 'loop: the state of a run, for the bench'], { cwd: dir, encoding: 'utf8',
      env: { ...process.env, GIT_AUTHOR_NAME: 'orrery-loop', GIT_AUTHOR_EMAIL: 'loop@orrery.invalid', GIT_COMMITTER_NAME: 'orrery-loop', GIT_COMMITTER_EMAIL: 'loop@orrery.invalid' } }).trim()
}

/** The lines a run added, as a unified diff with no context, for the paths given (all when none). Untracked files count. */
export function addedDiff(dir, files = []) {
  const from = git(dir, 'rev-parse', 'HEAD'), to = snapshot(dir)
  return from === to ? '' : git(dir, '-c', 'core.quotePath=false', 'diff', '--unified=0', '--no-color', from, to, '--', ...files)
}
/** Lines added and removed per file: [{ path, added, removed }]. */
export function stat(dir) {
  const from = git(dir, 'rev-parse', 'HEAD'), to = snapshot(dir)
  return from === to ? [] : git(dir, '-c', 'core.quotePath=false', 'diff', '--numstat', from, to).split('\n').filter(Boolean).map(l => {
    const [a, r, p] = l.split('\t'); return { path: p, added: Number(a) || 0, removed: Number(r) || 0 }
  })
}
