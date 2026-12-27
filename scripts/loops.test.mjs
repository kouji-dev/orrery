// The builder and ideator loops (.orrery/): ideas travel through main, nothing else is pushed, a pause for review.
//   node --test scripts/loops.test.mjs
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const repo = join(dirname(fileURLToPath(import.meta.url)), '..');
const SCRIPTS = ['bucket.mjs', 'config.json', 'guard.mjs', 'lib.mjs', 'start.sh', 'step.mjs', 'sync.mjs', 'workflow.md', 'writes.mjs'];

/** A remote, a builder and an ideator worktree, as start.sh leaves them. */
function setup(t) {
  const top = mkdtempSync(join(tmpdir(), 'loops-'));
  t.after(() => rmSync(top, { recursive: true, force: true }));
  const builder = join(top, 'builder'), ideator = join(top, 'ideator'), remote = join(top, 'remote.git');
  const git = (cwd, ...a) => execFileSync('git', a, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  mkdirSync(join(builder, '.orrery'), { recursive: true });
  mkdirSync(join(builder, 'product'));
  for (const f of SCRIPTS) cpSync(join(repo, '.orrery', f), join(builder, '.orrery', f));
  // A limit of its own, so the real one can change.
  const config = join(builder, '.orrery', 'config.json');
  writeFileSync(config, JSON.stringify({ ...JSON.parse(readFileSync(config, 'utf8')), unreviewedRuns: 2 }));
  writeFileSync(join(builder, '.gitignore'), SCRIPTS.reduce((s, f) => `${s}!/.orrery/${f}\n`, '/.orrery/*\n'));
  writeFileSync(join(builder, 'product', 'vision.md'), '# Vision\n\n## Current\nx\n');
  writeFileSync(join(builder, 'product', 'bucket.jsonl'), '');
  git(top, 'init', '-q', '--bare', remote);
  git(builder, 'init', '-q', '-b', 'main');
  for (const [k, v] of [['user.name', 'Test'], ['user.email', 'test@example.com'], ['commit.gpgsign', 'false']]) git(builder, 'config', k, v);
  git(builder, 'add', '-A');
  git(builder, 'commit', '-qm', 'first');
  git(builder, 'remote', 'add', 'origin', remote);
  git(builder, 'push', '-q', 'origin', 'main');
  git(builder, 'switch', '-qc', 'builder-loop');
  git(builder, 'worktree', 'add', '-q', ideator, '-b', 'ideator-loop');
  const node = (cwd, script, ...a) => spawnSync(process.execPath, [join('.orrery', script), ...a], { cwd, encoding: 'utf8' });
  const ok = (...a) => { const r = node(...a); assert.equal(r.status, 0, r.stderr); return r.stdout; };
  for (const w of [builder, ideator]) ok(w, 'step.mjs', 'accept');
  const add = (cwd, title, ...more) => ok(cwd, 'bucket.mjs', 'add', title, '--product', 'desktop', '--source', 'test', '--kind', 'bug', ...more).trim().split(' ').at(-1);
  const at = (loop, cwd, step) => writeFileSync(join(cwd, '.orrery', `state-${loop}.json`), JSON.stringify({ at: step, fails: {}, on: true }));
  /** One whole run, from the bucket to its commit. */
  const run = (title) => {
    const id = add(builder, title);
    ok(builder, 'bucket.mjs', 'run', title, id);
    at('builder', builder, 'B11');
    appendFileSync(join(builder, 'code.txt'), title + '\n');
    ok(builder, 'step.mjs', 'builder', 'commit', `fix: ${title}`);
    ok(builder, 'step.mjs', 'builder', 'done', 'ready');
    at('builder', builder, 'I1');
    return id;
  };
  return { top, builder, ideator, remote, git, node, ok, add, at, run };
}

/** The ideator's round up to `step`, which it then finishes. */
const finish = (l, step) => { l.at('ideator', l.ideator, step); return l.ok(l.ideator, 'step.mjs', 'ideator', 'done', 'x'); };

test('ideas stay local until the round ends, then go to main, and the builder rebases onto them', (t) => {
  const l = setup(t), { builder, ideator, remote, git, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  const id = add(ideator, 'an idea', '--draft'), draft = add(ideator, 'not judged', '--draft');
  ok(ideator, 'bucket.mjs', 'set', id, 'new', 'validated');
  ok(ideator, 'bucket.mjs', 'add', 'a hole', '--product', 'desktop', '--source', 'test', '--kind', 'security');
  writeFileSync(join(ideator, 'stray.txt'), 'never sent');
  finish(l, 'D6');
  assert.equal(git(remote, 'rev-list', '--count', 'main'), '1', 'one idea does not go alone');

  assert.match(finish(l, 'D8'), /Sent to main: 1 validated/);
  assert.equal(git(remote, 'diff', '--name-only', 'main~1', 'main'), 'product/bucket-ideator.jsonl\nproduct/ideas.md');
  const sent = git(remote, 'show', 'main:product/bucket-ideator.jsonl') + git(remote, 'show', 'main:product/ideas.md');
  assert.match(sent, /an idea/);
  assert.doesNotMatch(sent, new RegExp(`a hole|${draft}`));
  finish(l, 'D8');
  assert.equal(git(remote, 'rev-list', '--count', 'main'), '2', 'nothing new, nothing sent');
  assert.match(ok(ideator, 'bucket.mjs', 'list', 'draft'), /not judged/);

  assert.doesNotMatch(ok(builder, 'bucket.mjs', 'next', '9'), /an idea/);
  assert.match(ok(builder, 'bucket.mjs', 'next', '9'), /a hole/, 'the same computer sees a security problem at once');
  at('builder', builder, 'I1');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /sits on the latest main\. 1 new idea/);
  assert.match(ok(builder, 'bucket.mjs', 'next', '9'), /an idea/);
});

test('five validated ideas, or one crash, do not wait for the end of the round', (t) => {
  const l = setup(t), { ideator, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  const judge = (title) => ok(ideator, 'bucket.mjs', 'set', add(ideator, title, '--draft'), 'new', 'validated');
  for (const n of [1, 2, 3, 4]) judge('idea ' + n);
  assert.doesNotMatch(finish(l, 'D6'), /Sent/);
  judge('idea 5');
  assert.match(finish(l, 'D6'), /Sent to main: 5/);
  const crash = ok(ideator, 'bucket.mjs', 'add', 'it stops', '--product', 'desktop', '--source', 'x', '--kind', 'crash', '--draft').trim().split(' ').at(-1);
  ok(ideator, 'bucket.mjs', 'set', crash, 'new', 'validated');
  assert.match(finish(l, 'D6'), /Sent to main: 1/);
});

test('ideas wait for the end of a harness release', (t) => {
  const l = setup(t), { builder, ideator, git, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  ok(ideator, 'bucket.mjs', 'set', add(ideator, 'idea', '--draft'), 'new', 'validated');
  git(builder, 'tag', '-a', 'harness-v9.0.0', '-m', 'x');
  assert.match(finish(l, 'D8'), /a release is running/);
  git(builder, 'push', '-q', 'origin', 'harness-v9.0.0', 'HEAD:refs/heads/release/harness-v9.0.0');
  assert.match(finish(l, 'D8'), /a release is running/);
  git(builder, 'push', '-q', 'origin', '--delete', 'release/harness-v9.0.0');
  assert.match(finish(l, 'D8'), /Sent to main: 1/);
});

test('ideas come in during a run only after it, and an idea the builder took is not changed under it', (t) => {
  const l = setup(t), { builder, ideator, git, ok, add, at } = l;
  at('ideator', ideator, 'D3');
  const id = add(ideator, 'first', '--draft');
  ok(ideator, 'bucket.mjs', 'set', id, 'new', 'validated');
  finish(l, 'D8');
  at('builder', builder, 'I1');
  ok(builder, 'step.mjs', 'builder', 'show');
  ok(builder, 'bucket.mjs', 'run', 's', id);
  at('ideator', ideator, 'D3');
  ok(ideator, 'bucket.mjs', 'set', id, 'later', 'changed my mind');
  ok(ideator, 'bucket.mjs', 'set', add(ideator, 'second', '--draft'), 'new', 'validated');
  finish(l, 'D8');
  at('builder', builder, 'B2');
  writeFileSync(join(builder, 'code.txt'), 'half done');
  const head = git(builder, 'rev-parse', 'HEAD');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /new ideas to main\. Finish this run first/);
  assert.equal(git(builder, 'rev-parse', 'HEAD'), head);
  at('builder', builder, 'B11');
  ok(builder, 'step.mjs', 'builder', 'commit', 'fix: first');
  at('builder', builder, 'I1');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /1 new idea/);
  assert.equal(git(builder, 'log', '--format=%s', '-2'), 'fix: first\nchore: the ideator adds 1 validated idea(s)');
  assert.match(ok(builder, 'bucket.mjs', 'list', 'built'), /first/);
});

test('a branch that cannot be rebased stays as it was, and the user hears it', (t) => {
  const { builder, git, ok, at, run } = setup(t);
  run('one');
  const head = git(builder, 'rev-parse', 'HEAD'), own = readFileSync(join(builder, 'product/bucket-builder.jsonl'), 'utf8');
  git(builder, 'checkout', '-q', '-b', 'user', 'origin/main');
  writeFileSync(join(builder, 'code.txt'), 'other\n');
  git(builder, 'add', 'code.txt'); git(builder, 'commit', '-qm', 'user'); git(builder, 'push', '-q', 'origin', 'HEAD:main');
  git(builder, 'switch', '-q', 'builder-loop');
  at('builder', builder, 'I1');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /changed the same lines/);
  assert.equal(git(builder, 'rev-parse', 'HEAD'), head);
  assert.equal(readFileSync(join(builder, 'product/bucket-builder.jsonl'), 'utf8'), own);
  assert.equal(git(builder, 'status', '--porcelain'), '');
});

test('ideas and security problems from before are taken over at the start', (t) => {
  const { builder, ideator, git, ok } = setup(t);
  const line = (id) => JSON.stringify({ id, time: '2026-12-26T10:00:00Z', title: id, product: 'sdk', source: 'x', kind: 'bug', priority: 3, status: 'new' }) + '\n';
  writeFileSync(join(ideator, 'product', 'bucket.jsonl'), line('Fold'));
  writeFileSync(join(ideator, '.orrery', 'security.jsonl'), line('Fsecret'));
  ok(ideator, 'step.mjs', 'ideator', 'start');
  assert.match(readFileSync(join(ideator, 'product/bucket-ideator.jsonl'), 'utf8'), /Fold/);
  assert.equal(git(ideator, 'status', '--porcelain'), '?? product/bucket-ideator.jsonl');
  assert.match(ok(builder, 'bucket.mjs', 'list'), /Fsecret/);
});

test('a big idea waits for the user, and a feature of the ideator needs a link', (t) => {
  const { builder, ideator, node, ok, at } = setup(t);
  at('ideator', ideator, 'D3');
  const feature = (...more) => node(ideator, 'bucket.mjs', 'add', 'teams', '--product', 'harness', '--source', 'x', '--kind', 'feature', ...more);
  assert.match(feature('--detail', 'I remember it').stderr, /not from memory/);
  assert.equal(feature('--detail', 'see https://example.com/new').status, 0);

  const add = (title, ...more) => ok(builder, 'bucket.mjs', 'add', title, '--product', 'harness', '--source', 'x', '--kind', 'feature', ...more).trim().split(' ').at(-1);
  const big = add('new core', '--size', 'big'), part = add('part', '--parent', big);
  assert.match(ok(builder, 'bucket.mjs', 'next', '9'), /Nothing to work on/);
  for (const id of [big, part]) assert.match(node(builder, 'bucket.mjs', 'run', 's', id).stderr, /waits for the user's yes/);
  at('builder', builder, 'I1');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /Big ideas wait.*\n.*new core/);
  ok(builder, 'bucket.mjs', 'approve', big);
  ok(builder, 'bucket.mjs', 'run', 's', part);
});

test('two runs without a merge stop the builder, and a squash merge starts it again', (t) => {
  const { builder, remote, git, node, ok, add, run } = setup(t);
  run('one');
  assert.doesNotMatch(ok(builder, 'step.mjs', 'builder', 'show'), /Resting/);
  run('two');
  assert.match(ok(builder, 'step.mjs', 'builder', 'show'), /Resting: 2 runs wait .*run1 \(one\), run2 \(two\)/);
  const refused = node(builder, 'bucket.mjs', 'run', 'three', add(builder, 'three'));
  assert.equal(refused.status, 1);
  assert.match(refused.stderr, /wait for the user's review/);

  assert.match(git(builder, 'log', '-1', '--format=%B'), /^fix: two\n\nOrrery-Run: run2$/);
  assert.equal(git(remote, 'rev-list', '--count', 'main'), '1');

  // What a squash merge of the first run on GitHub makes
  const squash = git(builder, 'commit-tree', 'HEAD~1^{tree}', '-p', 'origin/main', '-m', 'squash\n\n* fix: one\n\nOrrery-Run: run1');
  git(builder, 'push', '-q', 'origin', `${squash}:refs/heads/main`);
  assert.doesNotMatch(ok(builder, 'step.mjs', 'builder', 'show'), /Resting/);
  assert.match(git(builder, 'log', '--format=%s', 'origin/main..HEAD'), /^fix: two$/, 'the squashed run is not applied twice');
});

test('a run is one commit: clean at the start, committed before it is done, never on main', (t) => {
  const { builder, git, node, ok, add, at } = setup(t);
  const id = add(builder, 'one');
  writeFileSync(join(builder, 'mine.txt'), 'x');
  assert.match(node(builder, 'bucket.mjs', 'run', 's', id).stderr, /clean folder[\s\S]*mine\.txt/);
  rmSync(join(builder, 'mine.txt'));
  ok(builder, 'bucket.mjs', 'run', 's', id);
  writeFileSync(join(builder, 'code.txt'), 'x');
  at('builder', builder, 'B2');
  assert.match(node(builder, 'step.mjs', 'builder', 'commit', 'early').stderr, /Only at B11/);
  at('builder', builder, 'B11');
  assert.match(node(builder, 'step.mjs', 'builder', 'done', 'x').stderr, /First commit the run/);
  git(builder, 'switch', '-q', 'main');
  assert.match(node(builder, 'step.mjs', 'builder', 'commit', 'x').stderr, /Not on main/);
  assert.match(node(builder, 'step.mjs', 'builder', 'start').stderr, /git worktree add/);
});

test('the ideator follows main by itself, but never takes new loop scripts alone', (t) => {
  const { builder, ideator, git, ok, at } = setup(t);
  const push = (file) => {
    appendFileSync(join(builder, file), '\n');
    git(builder, 'add', '-A'); git(builder, 'commit', '-qm', file); git(builder, 'push', '-q', 'origin', 'HEAD:main');
  };
  push('feature.txt');
  at('ideator', ideator, 'D1');
  assert.match(ok(ideator, 'step.mjs', 'ideator', 'show'), /sits on the latest main/);
  assert.ok(existsSync(join(ideator, 'feature.txt')));
  push('.orrery/guard.mjs');
  const before = git(ideator, 'rev-parse', 'HEAD');
  assert.match(ok(ideator, 'step.mjs', 'ideator', 'show'), /bash \.orrery\/start\.sh ideator/);
  assert.equal(git(ideator, 'rev-parse', 'HEAD'), before);
});

test('the guard refuses to send anything from a loop, and leaves other sessions alone', (t) => {
  const { builder } = setup(t);
  writeFileSync(join(builder, '.orrery', 'session-builder'), 'loop');
  const guard = (command, session_id = 'loop') => spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: builder, encoding: 'utf8',
    input: JSON.stringify({ session_id, hook_event_name: 'PreToolUse', tool_name: 'Bash', cwd: builder, tool_input: { command } }) }).status;
  for (const c of ['git push', 'git push --force origin main', 'git add -A && git push origin HEAD:main', 'git -C /x push', 'git -c a.b=c push', 'bash -c "git push"',
    'git commit -am x', 'git apply /tmp/p.patch', 'git checkout HEAD~3 -- .', 'git switch main', 'git merge origin/main', 'git reset --hard HEAD~1',
    'git remote set-url origin x', 'git fetch --upload-pack=/tmp/x origin && git push', 'gh release create v9', 'gh pr merge 3', 'gh workflow run x.yml',
    'gh api -X POST repos/a/b/issues', 'gh api repos/a/b/issues -f title=x', 'gh api graphql -f query=x', 'echo x >> .git/orrery-loops/security.jsonl', 'echo x >> product/bucket-ideator.jsonl', 'node .orrery/bucket.mjs approve F1'])
    assert.equal(guard(c), 2, c);
  for (const c of ['git status', 'git diff HEAD~1', 'git fetch origin main', 'git add -A', 'git stash -u -m "leftovers"', 'git checkout -- src/a.rs', 'grep -rn "git push" docs',
    'gh issue list --limit 50', 'gh pr view 3', 'gh api repos/a/b/issues', 'gh api -X GET search/issues -f q=x', 'cargo test -p orrery-proto', 'pnpm install',
    'node .orrery/step.mjs builder commit "fix: git push is explained"', 'node .orrery/bucket.mjs next 15'])
    assert.equal(guard(c), 0, c);
  assert.equal(guard('git push origin main', 'a chat'), 0);
});

test('in a chat the guard asks only when a protected file changes', (t) => {
  const { builder } = setup(t);
  const asks = (tool_input) => { const r = spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: builder, encoding: 'utf8',
    input: JSON.stringify({ session_id: 'a chat', hook_event_name: 'PreToolUse', cwd: builder, tool_input }) }); assert.equal(r.status, 0, r.stderr); return /"ask"/.test(r.stdout); };
  for (const command of ['cp .orrery/guard.mjs /tmp/g', 'for f in .orrery/*.mjs; do node --check $f; done', 'cat .orrery/workflow.md > /tmp/w', 'awk 1 product/vision.md',
    'jq . .claude/settings.json', 'git diff -- .orrery/guard.mjs > /tmp/d', 'ls ~/.claude/skills > /tmp/l', 'find .claude -name "*.md" | xargs wc -l', 'cargo test 2>&1 | tail -5',
    'git commit -m "docs: write > .orrery/guard.mjs"', 'echo "rm -rf .orrery"', 'grep -n "x" product/vision.md 2>/dev/null', 'git push origin main', 'rm -rf target/debug',
    'echo x > .orrery/step.mjs', 'node .orrery/step.mjs builder show', 'cat > notes.txt <<EOF\nsee .orrery/guard.mjs > x\nEOF', 'node -e "console.log(require(\'fs\').readFileSync(\'product/vision.md\'))"',
    'echo x > ~/.claude/projects/a/memory/b.md', 'git switch main', 'git checkout -- src'])
    assert.equal(asks({ command }), false, command);
  for (const command of ['echo x > .orrery/guard.mjs', 'echo x >> product/vision.md', 'cd .orrery && echo x > workflow.md', 'sed -i s/a/b/ .orrery/workflow.md', 'cp /tmp/guard.mjs .orrery/',
    'rm -rf .orrery', 'mv product old', 'rm .orr*/gu*.mjs', 'bash -c "echo x > product/vision.md"', 'echo $(rm product/vision.md)', 'find .orrery -name "*.mjs" | xargs rm',
    'for f in product/vision.md; do rm $f; done', 'python3 - <<E\nopen("product/vision.md","w").write("x")\nE', 'node -e "fs.writeFileSync(\'.claude/settings.json\', \'\')"',
    'tee ~/.claude/settings.json < x', 'git checkout HEAD~1 -- .orrery/guard.mjs', 'timeout 5 rm product/vision.md', 'echo x>product/vision.md', 'node .orrery/step.mjs accept', 'node .orrery/bucket.mjs approve F1'])
    assert.equal(asks({ command }), true, command);
  assert.equal(asks({ file_path: join(builder, 'product/vision.md') }), true);
  assert.equal(asks({ file_path: join(builder, '.orrery/step.mjs') }), false);
});

test('alone, a loop reads its own files freely and changes none of them', (t) => {
  const { builder } = setup(t);
  writeFileSync(join(builder, '.orrery', 'session-builder'), 'loop');
  const run = (tool_input) => spawnSync(process.execPath, ['.orrery/guard.mjs'], { cwd: builder, encoding: 'utf8',
    input: JSON.stringify({ session_id: 'loop', hook_event_name: 'PreToolUse', cwd: builder, tool_input }) }).status;
  for (const command of ['cat .orrery/workflow.md | head -5 > /tmp/w', 'for f in .orrery/*.mjs; do node --check $f; done', 'cp product/vision.md /tmp/v', 'jq . .claude/settings.json',
    'cargo test -p orrery-proto', 'mkdir -p product/designs && echo x > product/designs/run1.md', 'rm -rf target/x', 'sed -i s/a/b/ harness/x.rs'])
    assert.equal(run({ command }), 0, command);
  for (const command of ['echo x > .orrery/step.mjs', 'echo x > .orr*/gu*.mjs', 'python3 fix.py .orrery/guard.mjs', 'rm -rf .orrery', 'echo x > product/ideas.md', 'cd .orrery; echo x > lib.mjs',
    'python3 -c "import os; os.system(\'git push\')"', 'echo "$(git push)"', 'node .orrery/step.mjs accept'])
    assert.equal(run({ command }), 2, command);
  assert.equal(run({ file_path: join(builder, '.orrery/config.json') }), 2);
  assert.equal(run({ file_path: join(builder, 'harness/x.rs') }), 0);
});

test('start.sh makes git itself refuse to push, so a script cannot either', (t) => {
  const { builder, git } = setup(t);
  const lines = readFileSync(join(repo, '.orrery', 'start.sh'), 'utf8').match(/^n=\$\{GIT_CONFIG_COUNT[\s\S]*?^export GIT_CONFIG_COUNT=\$n$/m)[0];
  for (const url of ['https://github.com/a/b.git', 'git@github.com:a/b.git', 'ssh://git@github.com/a/b.git']) {
    git(builder, 'remote', 'set-url', 'origin', url);
    const r = spawnSync('bash', ['-c', `${lines}\ngit remote get-url --push origin; git remote get-url origin`], { cwd: builder, encoding: 'utf8' });
    const [push, fetch] = r.stdout.trim().split('\n');
    assert.match(push, /^https:\/\/the-loops-never-push\.invalid\//);
    assert.doesNotMatch(fetch, /never-push/);
  }
});
