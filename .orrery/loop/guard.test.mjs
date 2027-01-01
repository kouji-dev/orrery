import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { spawnSync } from 'node:child_process'
import { decide } from './guard.mjs'

const runDir = 'C:/work/loop runs/run7', home = 'C:/work/orrery', tmp = os.tmpdir().replaceAll('\\', '/')
const ctx = { stage: 'build', runDir, home, caps: { readBytes: 40000, webCalls: 30 }, webCalls: 0, writes: true,
  sizeOf: p => p.endsWith('/big.rs') ? 90000 : p.endsWith('/small.rs') ? 900 : undefined }
const call = (tool_name, tool_input, more) => decide({ tool_name, tool_input, cwd: runDir }, { ...ctx, ...more })?.deny
const sh = (command, more) => call('Bash', { command }, more)

// rule, what the refusal says, refused commands, allowed commands
const SHELL = [
  ['npm', /pnpm add/, ['npm install x', 'npx tsc', 'yarn add x', 'ls && npm ci'], ['npm view x', 'npm publish', 'pnpm add x', 'pnpm exec tsc', 'rg "npm install" docs']],
  ['stop by name', /by its id/, ['taskkill /F /IM orrery.exe', 'taskkill //IM node.exe', 'pkill node', 'killall node', 'pwsh -Command "Stop-Process -Name orrery"'],
    ['taskkill /PID 412', 'kill 412', 'pwsh -Command "Stop-Process -Id 412"']],
  ['cargo and tests', /only on the bench.*C:\/work\/orrery\/\.orrery\/loop\.mjs" check/,
    ['cargo build', 'cd harness && cargo build', 'rtk cargo test', 'rtk proxy cargo test', 'RUST_LOG=x cargo nextest run', 'C:\\Users\\me\\.cargo\\bin\\cargo.exe check', 'cmd /c "cargo build"',
      'playwright test a.spec.ts', 'vitest run src', 'node --test x.test.mjs', 'pnpm test', 'pnpm --filter ui test', 'pnpm run test:e2e', 'pnpm exec vitest', 'bash -c "cargo test"', 'find . -name x -exec cargo test \\;'],
    [`node "${home}/.orrery/loop.mjs" check`, 'rg "cargo test" docs', 'pnpm exec tsc --noEmit', 'node --check a.mjs', 'ls cargo']],
  ['git history', /script commits/, ['git push', 'git commit -m "x"', 'git -C . commit -m x', 'git merge main', 'git rebase main', 'git reset --hard', 'git checkout main', 'git switch main', 'git stash', 'git worktree add ../x', 'git branch -D x', 'git clean -fd'],
    ['git status', 'git diff HEAD', 'git log --oneline -5', 'git show HEAD:a.rs', 'git stash list', 'git worktree list', 'git branch --show-current', 'git log --grep commit']],
  ['shell writes', /Edit or Write/,
    ['echo x > src/a.rs', 'echo x >> "my docs/a.md"', 'echo x | tee src/a.rs', "sed -i 's/a/b/' src/a.rs", "perl -pi -e 's/a/b/' src/a.rs", 'cp /tmp/a src/a.rs', 'mv src/a.rs /tmp/a', 'rm src/a.rs',
      "cat > src/a.rs <<'E'\nfn a() {}\nE", `node -e "fs.writeFileSync('a','b')"`, `python - <<'E'\nopen('a.txt', 'w')\nE`, 'git checkout -- src/a.rs', 'git -C sub restore a.rs', 'git diff --output=a.patch',
      'find -name "*.bak" -delete', 'echo x > src\\a.rs', `echo x > "${runDir}/a b.rs"`],
    ['echo x > /tmp/a', `echo x > "${tmp}/a b"`, 'echo x > $TMPDIR/a', "sed -i 's/a/b/' /tmp/a", 'rm -rf /tmp/a', 'cd /tmp && rm a', 'ls 2>/dev/null', 'ls 2>&1', 'echo x > "$OUT"',
      `python -c "print(open('apps/x').read())"`, `node -e "process.stdout.write('x')"`, "perl -ne 'print' small.rs"]],
  ['shell writes elsewhere', /outside your run/, ['echo x > ../other/a', 'rm -rf ~/.orrery', 'echo x > C:\\other\\a', `cp a ${home}/src/a`], ['cat ../other/a']],
  ['the loop\'s own files', /script/, ['echo x > .orrery/config.json', 'echo {} >> product/bucket.jsonl', `rm ${home}/.claude/settings.json`], ['ls .orrery', 'cat .orrery/config.json']],
  ['generated files', /ideas\.idx|lock file/, ['cat product/bucket.jsonl', 'cat product/*.jsonl', 'head product/ideas.md', 'cat Cargo.lock', "sed 's/a/b/' pnpm-lock.yaml", 'cd ui && cat pnpm-lock.yaml'],
    ['head -n 5 Cargo.lock', "sed -n '1,20p' Cargo.lock", 'rg serde Cargo.lock', 'wc -l product/bucket.jsonl', `cat ${home}/.orrery/index/ideas.idx`]],
  ['long files', /88 KB/, ['cat src/big.rs', 'cd src && cat big.rs'], ['cat src/small.rs', "sed -n '10,40p' src/big.rs", 'head -50 src/big.rs', 'grep x src/big.rs']],
]
for (const [rule, says, refused, allowed] of SHELL) test(`shell: ${rule}`, () => {
  for (const c of refused) assert.match(sh(c) ?? 'allowed', says, c)
  for (const c of allowed) assert.equal(sh(c), undefined, c)
})

test('a stage that only reads writes nothing from the shell, scratch included', () => {
  for (const c of ['echo x > /tmp/a', 'echo x > a', 'echo x > "$OUT"']) assert.match(sh(c, { writes: false }) ?? 'allowed', /only reads/, c)
  for (const c of ['git diff 2>/dev/null', "sed -n '1,5p' a.rs", 'ls']) assert.equal(sh(c, { writes: false }), undefined, c)
})

test('edits stay in the run, and out of the loop\'s own files', () => {
  const edit = (file_path, more) => call('Edit', { file_path }, more)
  for (const f of ['C:\\work\\loop runs\\run7\\src\\a.rs', `${runDir}/src/a.rs`, 'src/$id.tsx', `${tmp}/a`]) assert.equal(edit(f), undefined, f)
  for (const f of [`${home}/src/a.rs`, 'C:\\work\\loop runs\\run70\\a.rs', '../run8/a.rs']) assert.match(edit(f) ?? 'allowed', /outside your run/, f)
  for (const f of ['.orrery/config.json', `${home}/.claude/settings.json`]) assert.match(edit(f) ?? 'allowed', /own \.orrery/, f)
  for (const f of ['product/bucket-builder.jsonl', 'product/ideas.md', 'product/designs/run7.md']) assert.match(edit(f) ?? 'allowed', /script writes/, f)
  assert.match(call('NotebookEdit', { notebook_path: 'C:/x.ipynb' }), /outside your run/)
  assert.match(edit('src/a.rs', { writes: false }), /only reads/)
})

test('reads of long and generated files name the way to read them', () => {
  assert.match(call('Read', { file_path: 'src/big.rs' }), /88 KB.*offset, limit/)
  assert.equal(call('Read', { file_path: 'src/big.rs', offset: 10, limit: 40 }), undefined)
  assert.equal(call('Read', { file_path: 'src/small.rs' }), undefined)
  assert.match(call('Read', { file_path: `${runDir}\\product\\bucket.jsonl`, limit: 5 }), /ideas\.idx/)
  assert.match(call('Read', { file_path: 'Cargo.lock' }), /Grep/)
})

test('web calls have a cap, and PowerShell is refused', () => {
  assert.equal(call('WebFetch', { url: 'x' }, { webCalls: 29 }), undefined)
  assert.match(call('WebSearch', { query: 'x' }, { webCalls: 30 }), /30 web calls/)
  assert.match(call('PowerShell', { command: 'ls' }), /Use Bash/)
  assert.equal(sh('ls'), undefined)
})

const hook = input => spawnSync(process.execPath, [path.join(import.meta.dirname, 'guard.mjs')],
  { input, encoding: 'utf8', env: { ...process.env, ORRERY_STAGE: 'build', ORRERY_RUN_DIR: runDir, ORRERY_LOOP_HOME: home } })

test('as a hook: a refusal is JSON, the rest is silent, and a broken input never blocks', () => {
  const no = hook(JSON.stringify({ tool_name: 'Bash', tool_input: { command: 'cargo build' }, cwd: runDir, session_id: 's' }))
  assert.equal(no.status, 0)
  assert.equal(JSON.parse(no.stdout).hookSpecificOutput.permissionDecision, 'deny')
  for (const input of [JSON.stringify({ tool_name: 'Bash', tool_input: { command: 'ls' }, cwd: runDir }), 'not json', '{"tool_name":"Bash","tool_input":{"command":5}}']) {
    const r = hook(input)
    assert.equal(r.status, 0, input)
    assert.equal(r.stdout, '', input)
  }
})

test('each allowed web call of a session is counted', t => {
  const session_id = `test-${process.pid}-${Date.now()}`, file = path.join(os.tmpdir(), `orrery-loop-web-${session_id}`)
  t.after(() => fs.rmSync(file, { force: true }))
  for (let i = 0; i < 2; i++) hook(JSON.stringify({ tool_name: 'WebFetch', tool_input: { url: 'x' }, session_id }))
  assert.equal(fs.statSync(file).size, 2)
})

test('shell: git rm and git mv delete and move inside a run that writes', () => {
  for (const c of ['git rm src/a.rs', 'git mv src/a.rs src/b.rs', 'git rm -r "old docs"']) assert.equal(sh(c), undefined, c)
  for (const c of ['git rm .orrery/config.json', 'git mv src/a.rs ../other/a.rs', 'git rm product/bucket.jsonl']) assert.ok(sh(c), c)
  assert.match(sh('git rm src/a.rs', { writes: false }), /only reads/)
})
