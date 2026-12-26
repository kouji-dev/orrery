#!/usr/bin/env node
// The factory's gate: a task is done when its own commands pass, not when someone says so (docs/factory/README.md).
//
//   pnpm factory                     every task: done, to do, waits, yours
//   pnpm factory next [stream]       the tasks that can start now, as JSON (the workflow reads it)
//   pnpm factory gate <id…>          run their acceptance commands, one at a time, and record the result
//   pnpm factory gate --stage <s>    every task of a stage that can run now
//   pnpm factory ship                exit 0 only when nothing that blocks a deployment is left
//
// Limits: one command at a time, on purpose (cargo and Playwright starve each other). A result holds for the content
// of the task's files: edit one and the task is to do again. A task that names no file is checked by its commands only.
// An owner's task is never marked done by an agent's word: its commands look at the live thing.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const TASKS = join(root, 'docs/factory/tasks.json');
const PROOF = join(root, 'docs/factory/proof.json');
const TIMEOUT_MS = 30 * 60_000;

/** What is wrong with the list itself: an unknown dependency, a circle, a task nothing can check. */
export function listProblems(tasks) {
  const by = new Map(tasks.map((t) => [t.id, t]));
  const bad = [];
  if (by.size !== tasks.length) bad.push('two tasks have the same id');
  for (const t of tasks) {
    if (!t.accept?.length) bad.push(`${t.id} has no acceptance command`);
    for (const d of t.dependsOn) if (!by.has(d)) bad.push(`${t.id} waits for ${d}, which is not in the list`);
  }
  const state = new Map();
  const walk = (id, path) => {
    if (state.get(id) === 2 || !by.has(id)) return;
    if (state.get(id) === 1) return void bad.push(`a circle: ${[...path, id].join(' -> ')}`);
    state.set(id, 1);
    for (const d of by.get(id).dependsOn) walk(d, [...path, id]);
    state.set(id, 2);
  };
  for (const t of tasks) walk(t.id, []);
  return bad;
}

/** Each task with its state. `hash(task)`: its files' content now. */
export function states(tasks, proof, hash) {
  const done = new Set(tasks.filter((t) => proof[t.id]?.ok && proof[t.id].hash === hash(t)).map((t) => t.id));
  return tasks.map((t) => {
    const waits = t.dependsOn.filter((d) => !done.has(d));
    const stale = proof[t.id]?.ok && !done.has(t.id);
    return { ...t, waits, stale, state: done.has(t.id) ? 'done' : waits.length ? 'waits' : t.who === 'owner' ? 'yours' : 'to do' };
  });
}

export function hashOf(task, dir = root) {
  const h = createHash('sha256').update(JSON.stringify(task.accept));
  if (task.files.length) {
    const r = spawnSync('git', ['ls-files', '-co', '--exclude-standard', '-z', '--', ...task.files], { cwd: dir, encoding: 'utf8', maxBuffer: 1 << 26 });
    if (r.status !== 0) throw new Error(`git ls-files failed for ${task.id}: ${r.stderr}`);
    for (const f of r.stdout.split('\0').filter(Boolean).sort()) if (existsSync(join(dir, f))) h.update(f).update(readFileSync(join(dir, f), 'utf8').replaceAll('\r\n', '\n'));
  }
  return h.digest('hex').slice(0, 16);
}

const read = (f, none) => (existsSync(f) ? JSON.parse(readFileSync(f, 'utf8')) : none);

/** Runs one command in bash, from the repository's root. */
function runOne(command) {
  // Windows: `python` is the Store's stub; `py` is the real one.
  const script = `if [ "$OS" = Windows_NT ] && command -v py >/dev/null; then python() { py "$@"; }; fi\n${command}`;
  const t = Date.now();
  const r = spawnSync('bash', ['-c', script], { cwd: root, encoding: 'utf8', timeout: TIMEOUT_MS, maxBuffer: 1 << 28 });
  const tail = `${r.stdout ?? ''}${r.stderr ?? ''}`.trimEnd().split('\n').slice(-25).join('\n');
  return { ok: r.status === 0, seconds: Math.round((Date.now() - t) / 1000), tail: r.error ? `${r.error.message}\n${tail}` : tail };
}

function gate(task) {
  const at = new Date().toISOString();
  for (const command of task.accept) {
    process.stdout.write(`${task.id}  ${command} … `);
    const r = runOne(command);
    console.log(`${r.ok ? 'ok' : 'FAILED'} (${r.seconds} s)`);
    if (!r.ok) {
      console.log(r.tail.replace(/^/gm, '    '));
      return { ok: false, at, hash: hashOf(task), failed: command };
    }
  }
  return { ok: true, at, hash: hashOf(task) };
}

function main([command = 'status', ...rest]) {
  const { tasks } = read(TASKS);
  const bad = listProblems(tasks);
  if (bad.length) throw new Error(`docs/factory/tasks.json:\n  ${bad.join('\n  ')}`);
  const proof = read(PROOF, {});
  const all = states(tasks, proof, hashOf);
  if (command === 'status') {
    for (const stage of [...new Set(all.map((t) => t.stage))]) {
      const of = all.filter((t) => t.stage === stage);
      console.log(`\n${stage}: ${of.filter((t) => t.state === 'done').length} of ${of.length} done`);
      for (const t of of) console.log(`  ${t.state.padEnd(6)} ${t.blocker ? '!' : ' '} ${t.id.padEnd(7)} ${t.title}${t.waits.length ? ` (waits for ${t.waits.join(', ')})` : ''}${t.stale ? ' (edited since it passed)' : ''}`);
    }
    return console.log('\n! blocks its stage. yours: needs an account, a payment, a choice or a phone.');
  }
  if (command === 'next') return console.log(JSON.stringify(all.filter((t) => t.state === 'to do' && (!rest[0] || t.stream === rest[0])).map(({ waits, stale, state, ...t }) => t), null, 1));
  if (command === 'ship') {
    const left = all.filter((t) => t.blocker && t.state !== 'done' && (!rest[0] || t.stage === rest[0]));
    for (const t of left) console.log(`${t.id}  ${t.who === 'owner' ? 'yours: ' : ''}${t.title}`);
    if (left.length) throw new Error(`${left.length} left before ${rest[0] ?? 'everything'} can ship`);
    return console.log('nothing is left: ship it');
  }
  if (command !== 'gate') throw new Error('usage: pnpm factory [status | next [stream] | gate <id…> | gate --stage <s> | ship [stage]]');
  const wanted = rest[0] === '--stage' ? all.filter((t) => t.stage === rest[1] && ['to do', 'yours'].includes(t.state)).map((t) => t.id) : rest;
  if (!wanted.length) throw new Error('name a task: pnpm factory gate <id>');
  let failed = 0;
  for (const id of wanted) {
    const task = tasks.find((t) => t.id === id);
    if (!task) throw new Error(`${id} is not in docs/factory/tasks.json`);
    proof[id] = gate(task);
    failed += !proof[id].ok;
    writeFileSync(PROOF, `${JSON.stringify(Object.fromEntries(Object.entries(proof).sort()), null, 1)}\n`);
  }
  if (failed) throw new Error(`${failed} of ${wanted.length} failed`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { main(process.argv.slice(2)); } catch (e) { console.error(e.message); process.exit(1); }
}
