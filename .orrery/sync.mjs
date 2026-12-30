// .orrery/sync.mjs: how the loops meet. Each works on its own branch; main is where they exchange.
//   The ideator sends its judged ideas to main at the end of a round, once they are compared with the whole bucket. Only a crash goes at once.
//   Both take main in when they are between two pieces of work: the builder rebases before a run, the ideator before a round.
import fs from 'node:fs'
import { execFileSync } from 'node:child_process'
import { split } from './card.mjs'
import { dir, root, read, FILE, BUCKET, items, combine, stamped, parseLines, git, quiet, dirty, mergedRuns, fetchMain as fetch, adoptRules, unnamed } from './lib.mjs'

const say = m => console.log(m)
const IDEAS = 'product/ideas.md'
export const inMain = f => quiet(() => git('show', 'origin/main:' + f)) ?? ''
const jsonl = lines => lines.map(l => JSON.stringify(l) + '\n').join('')

// At the start: ideas an earlier version of the loops left uncommitted in the user's file go to this loop's own
export function adopt(loop) {
  const old = dir + '/security.jsonl', has = new Set(read(FILE.security).split('\n'))
  if (read(old)) {
    fs.mkdirSync(FILE.shared, { recursive: true })
    fs.appendFileSync(FILE.security, read(old).split('\n').filter(l => l && !has.has(l)).map(l => l + '\n').join(''))
    fs.renameSync(old, old + '.moved')
  }
  const head = quiet(() => git('show', 'HEAD:' + BUCKET.user))
  if (head === undefined) return
  const known = new Set(stamped(head).map(l => JSON.stringify(l)))
  const mine = stamped(read(`${root}/${BUCKET.user}`)).filter(l => !known.has(JSON.stringify(l)))
  if (mine.length) {
    fs.appendFileSync(`${root}/${BUCKET[loop]}`, jsonl(mine))
    git('checkout', 'HEAD', '--', BUCKET.user)
  }
  quiet(() => git('checkout', 'HEAD', '--', IDEAS))    // written by the script, never by hand
}

// The table of validated ideas, for people
export function table(all) {
  const cell = t => String(t ?? '').replace(/\s+/g, ' ').replaceAll('|', '/')
  return '# Validated ideas\n\nWritten by the loops. Do not edit.\n\n| Added | Priority | Product | Kind | Idea | Why it is worth it | Status | Run |\n|---|---|---|---|---|---|---|---|\n'
    + all.filter(i => i.valid && i.kind !== 'security').map(i =>
      `| ${i.time.slice(0, 10)} | ${i.priority} | ${cell(i.product)} | ${i.kind} | ${cell(i.title)} | ${cell(i.card ? split(i.card).top : i.detail)} | ${i.status}${i.size === 'big' && i.status === 'new' ? ', big' : ''} | ${cell(i.run && `${i.run}: ${i.subject}`)} |\n`).join('')
    + all.filter(i => i.valid && i.kind !== 'security' && i.status === 'new' && i.card).map(i => `\n## ${cell(i.title)}\n\n${i.card.replace(/^### (.+)\n```html\n[\s\S]*?\n```$/gm, '- $1').replace(/^## /gm, '### ')}\n`).join('')
}

// A harness release pushes its own commit to main, and one in between stops it (CLAUDE.md). It shows as a release/ branch,
// or before that as a tag of today that only this computer has.
function releasing() {
  const remote = git('ls-remote', 'origin', 'refs/heads/release/*', 'refs/tags/harness-v*')
  if (remote.includes('refs/heads/release/')) return true
  const day = Date.now() / 1000 - 86400
  return git('for-each-ref', '--format=%(creatordate:unix) %(refname)', 'refs/tags/harness-v*').split('\n').filter(Boolean)
    .map(l => l.split(' ')).some(([at, ref]) => at > day && !remote.split('\n').some(r => r.endsWith('\t' + ref)))
}

// Send the judged ideas to main. The commit is made from main itself plus the ideator's file and the table,
// so it can hold nothing else, whatever is in this folder.
export function share(step) {
  if (!['D6', 'D8'].includes(step)) return
  const drafts = new Set(items().filter(i => i.status === 'draft').map(i => i.id))
  // A line that main has already stays there, also when its idea is a draft again: a finalist that was parked before
  const there = new Set(inMain(BUCKET.ideator).split('\n'))
  const mine = parseLines(unnamed(read(`${root}/${BUCKET.ideator}`))).filter(l => !drafts.has(l.id) || there.has(JSON.stringify(l)))
  const fresh = mine.filter(l => !there.has(JSON.stringify(l))), valid = new Set(fresh.filter(l => l.valid).map(l => l.id))
  const crash = items().some(i => valid.has(i.id) && i.kind === 'crash')
  if (!fresh.length || (step === 'D6' && !crash)) return
  const later = why => say(`The ideas stay here for now: ${why}. The script tries again after the next verdicts.`)
  const index = FILE.gitDir + '/orrery-share-index'
  const env = { ...process.env, GIT_INDEX_FILE: index, GIT_TERMINAL_PROMPT: '0' }
  for (const k in env) if (/^GIT_CONFIG_(COUNT|KEY_|VALUE_)/.test(k)) delete env[k]    // start.sh turns pushing off; this one push is allowed
  const run = (a, input = '') => execFileSync('git', a, { cwd: root, env, input, encoding: 'utf8', timeout: 120000, stdio: ['pipe', 'pipe', 'pipe'] }).trim()
  try {
    if (releasing()) return later('a release is running')
    for (let n = 0; n < 3; n++) {
      if (!fetch()) return later('main cannot be reached')
      const base = git('rev-parse', 'origin/main'), text = jsonl(mine)
      const all = combine({ user: inMain(BUCKET.user), builder: inMain(BUCKET.builder), ideator: text })
      run(['read-tree', base])
      for (const [file, content] of [[BUCKET.ideator, text], [IDEAS, table(all)]])
        run(['update-index', '--add', '--cacheinfo', `100644,${run(['hash-object', '-w', '--stdin'], content)},${file}`])
      const sha = run(['commit-tree', run(['write-tree']), '-p', base], `chore: the ideator adds ${valid.size} validated idea(s)\n`)
      try { run(['push', '-q', 'origin', `${sha}:refs/heads/main`]) }
      catch (e) { if (n < 2 && /rejected|non-fast-forward|fetch first/.test(e.stderr)) continue; return later('the push was refused: ' + String(e.stderr).trim().split('\n').at(-1)) }
      fetch()
      return say(`Sent to main: ${valid.size} validated idea(s). The builder takes them in before its next run.`)
    }
  } catch (e) { later(String(e.stderr || e.message).trim().split('\n').at(-1)) } finally { fs.rmSync(index, { force: true }) }
}

// Bring this branch onto the latest main. Called only between two runs or two rounds. True when the rules of the loops changed with it:
// only the user merges into main, and the ideator's own commits there hold nothing but its two files (share), so those rules are theirs.
export function follow(loop) {
  if (!fetch() || git('rev-list', '--count', 'HEAD..origin/main') === '0') return
  if (loop === 'builder' && items().some(i => i.status === 'doing')) return
  const again = 'git rebase --autostash origin/main, then bash .orrery/start.sh ' + loop
  // By content, not by history: a change that both sides already have is no news
  const touched = git('diff', '--name-only', 'HEAD...origin/main', '--', '.orrery', '.claude', 'product/vision.md').split('\n').filter(Boolean)
  const rules = touched.length && git('diff', '--name-only', 'HEAD', 'origin/main', '--', ...touched)
  if (dirty()) return say('This folder has changes, so it was not brought up to main. Tell the user:\n' + dirty())
  const own = `${root}/${BUCKET[loop]}`, text = read(own), before = new Set(ready())
  try {
    if (text) git('ls-files', BUCKET[loop]) ? git('checkout', 'HEAD', '--', BUCKET[loop]) : fs.rmSync(own)
    // Runs the user squashed into main are there already: leave their commits out
    const merged = mergedRuns()
    let from = 'origin/main'
    for (const c of git('rev-list', '--reverse', 'origin/main..HEAD').split('\n').filter(Boolean)) {
      if (!merged.has(git('log', '-1', '--format=%B', c).match(/Orrery-Run: (\w+)/)?.[1])) break
      from = c
    }
    git('rebase', '-q', '--onto', 'origin/main', from)
  } catch {
    quiet(() => git('rebase', '--abort'))
    return say(`This branch and main changed the same lines, so it stays as it was. Tell the user to run in this folder: ${again}`)
  } finally { if (text) fs.writeFileSync(own, text) }
  const more = ready().filter(id => !before.has(id)).length
  say(`This branch now sits on the latest main.${more ? ` ${more} new idea(s) came with it.` : ''}`)
  if (rules) adoptRules()
  return !!rules
}
const ready = () => items().filter(i => i.status === 'new').map(i => i.id)

// In the middle of a run: say once that ideas wait, and carry on
export function news() {
  const last = FILE.gitDir + '/orrery-news', age = quiet(() => Date.now() - fs.statSync(last).mtimeMs) ?? Infinity
  if (age < 10 * 60000) return
  const seen = read(last)
  fetch()
  const now = quiet(() => git('rev-parse', 'origin/main:' + BUCKET.ideator)) ?? ''
  fs.writeFileSync(last, now)
  if (now && now !== seen && now !== quiet(() => git('rev-parse', 'HEAD:' + BUCKET.ideator)))
    say('The ideator sent new ideas to main. Finish this run first: they come in by themselves right after it.')
}
