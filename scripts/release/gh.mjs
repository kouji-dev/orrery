// What the local release scripts share: the releases repository, the commands they run from the repository root, the
// typed confirmation, and the two `gh release view` reads.
//
// Limits: synchronous (local-harness keeps its own async, labelled runners); `tryOut` reads at most 64 MiB of output.
import { execFileSync, spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

export const REPO = 'kouji-dev/orrery-releases';
const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');

/** A command's trimmed output; throws when it fails. */
export function out(cmd, args) {
  return execFileSync(cmd, args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 64 << 20 }).trim();
}

/** `out`, or null when the command fails. */
export function tryOut(cmd, args) {
  try {
    return out(cmd, args);
  } catch {
    return null;
  }
}

/** A command with its output on the console and `env` added; throws naming it when it fails. */
export function run(cmd, args, env = {}) {
  const r = spawnSync(cmd, args, { cwd: root, stdio: 'inherit', env: { ...process.env, ...env } });
  if (r.error || r.status !== 0) throw new Error(`${cmd} ${args.slice(0, 4).join(' ')} failed (${r.error?.message ?? `exit ${r.status}`})`);
}

/** Asks `question`; throws unless the answer is `expected`. */
export async function confirm(question, expected) {
  const rl = createInterface({ input: process.stdin, output: process.stdout });
  const answer = await new Promise((ok) => rl.question(question, ok));
  rl.close();
  if (answer.trim() !== expected) throw new Error('not confirmed: nothing was published');
}

/** null: no release `tag` on REPO; true: a draft; false: published. */
export function draftState(tag) {
  const d = tryOut('gh', ['release', 'view', tag, '--repo', REPO, '--json', 'isDraft', '--jq', '.isDraft']);
  return d === null ? null : d === 'true';
}

/** The file names release `tag` holds; none when there is no release. */
export function assetNames(tag) {
  return (tryOut('gh', ['release', 'view', tag, '--repo', REPO, '--json', 'assets', '--jq', '.assets[].name']) ?? '').split(/\r?\n/).filter(Boolean);
}
