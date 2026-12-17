// The desktop app's Mac build, started from this PC on a hosted Mac: Codemagic first, then Bitrise, then CircleCI.
// Each has a small free allowance, so the first one that accepts the build runs it; one that refuses (out of minutes,
// billing asked, a wrong token) is said and the next is tried.
//
//   pnpm release:desktop:mac start [--tag vX.Y.Z] [--only codemagic|bitrise|circleci]
//   pnpm release:desktop:mac status <provider> <id>     the id `start` printed
//   pnpm release:desktop:mac fetch <provider> <id>      Bitrise, CircleCI: the finished build into the release
//
// The tag defaults to `v` + harness/clients/desktop/Cargo.toml's version; it must be pushed. Each build runs the
// same steps (codemagic.yaml `desktop-mac`, bitrise.yml, .circleci/config.yml). Codemagic holds the signing key and
// uploads into the draft `vX.Y.Z` on kouji-dev/orrery-releases itself. Bitrise and CircleCI hold no secret: their
// build is unsigned and stays theirs until `fetch` downloads it here, signs the update archive with this PC's key
// (TAURI_SIGNING_PRIVATE_KEY in ~/.tauri/release.env) and uploads the three files into the release `vX.Y.Z`, a
// draft or a published one. Then `pnpm release:desktop:local publish`.
//
// Each provider's token and ids are in the environment, else ~/.tauri/release.env:
//   Codemagic  CODEMAGIC_API_TOKEN, CODEMAGIC_HARNESS_APP_ID
//   Bitrise    BITRISE_API_TOKEN, BITRISE_APP_SLUG
//   CircleCI   CIRCLECI_TOKEN, CIRCLECI_PROJECT_SLUG (circleci/<org id>/<project id>), CIRCLECI_DEFINITION_ID
// One with a name missing is skipped, saying which.
//
// Limits: the desktop app only (the harness's Mac build stays on Codemagic, `pnpm release:harness:local`); it starts
// a build and reports it, it does not wait for it; a provider that accepts and then fails the build is not retried
// on the next one (run again with --only); Bitrise builds with the bitrise.yml of this working tree, uploaded first;
// CircleCI builds with the tag's own .circleci/config.yml (a tag from before 0.30.18 has none) and its token needs
// Write access (a Read token answers 404 Pipeline not found); `fetch` trusts the provider's build as it is (it checks the
// file names against the version, not what is inside) and wants the release to exist (the Windows build opens it);
// free allowances at 2026-12: Codemagic 250 minutes a month, Bitrise 6 builds without a card, CircleCI 30,000
// credits a month (150 minutes on m4pro.medium).
import { execFileSync } from 'node:child_process';
import { createWriteStream, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { cargoVersion } from './bump-harness.mjs';
import { sign } from './desktop-package.mjs';
import { signingEnv } from './local-desktop.mjs';
import { parseEnvFile } from './local-harness.mjs';

const REPO = 'kouji-dev/orrery-releases';
const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const USAGE = 'say one of: start [--tag vX.Y.Z] [--only codemagic|bitrise|circleci], status <provider> <id>, fetch <provider> <id> [--tag vX.Y.Z]';
export const ORDER = ['codemagic', 'bitrise', 'circleci'];

/** Command line → options. Throws on anything it does not know, with the usage. */
export function parseArgs(argv) {
  const o = { verb: null, tag: null, only: null, provider: null, id: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (!o.verb && ['start', 'status', 'fetch'].includes(a)) o.verb = a;
    else if (a === '--tag' && argv[i + 1]) o.tag = argv[++i];
    else if (a === '--only' && argv[i + 1]) o.only = argv[++i];
    else if (o.verb && o.verb !== 'start' && !o.provider) o.provider = a;
    else if (o.verb && o.verb !== 'start' && !o.id) o.id = a;
    else throw new Error(`unknown argument "${a}": ${USAGE}`);
  }
  if (!o.verb) throw new Error(USAGE);
  if (o.only && !ORDER.includes(o.only)) throw new Error(`--only ${o.only}: use ${ORDER.join(', ')}`);
  if (o.tag && !/^v\d+\.\d+\.\d+$/.test(o.tag)) throw new Error(`--tag ${o.tag}: a desktop tag is vX.Y.Z`);
  if (o.verb !== 'start' && (!ORDER.includes(o.provider) || !o.id)) throw new Error(USAGE);
  if (o.verb === 'fetch' && o.provider === 'codemagic') throw new Error('Codemagic uploads its build into the draft itself: nothing to fetch');
  return o;
}

/**
 * The three providers: the names each needs, the request that starts the Mac build of `tag`, the id and page of
 * the build it answers with, the request that reads a build's state, and (the two that hold no secret) the files a
 * finished build kept, as `{ name, url, headers }`, read with `get(url, headers)` → JSON. `yml` is bitrise.yml's text.
 */
export const PROVIDERS = {
  codemagic: {
    needs: ['CODEMAGIC_API_TOKEN', 'CODEMAGIC_HARNESS_APP_ID'],
    start: (env, tag) => [{
      url: 'https://api.codemagic.io/builds',
      method: 'POST',
      headers: { 'x-auth-token': env.CODEMAGIC_API_TOKEN, 'Content-Type': 'application/json' },
      body: { appId: env.CODEMAGIC_HARNESS_APP_ID, workflowId: 'desktop-mac', tag },
    }],
    started: (env, json) => json.buildId && { id: json.buildId, page: `https://codemagic.io/app/${env.CODEMAGIC_HARNESS_APP_ID}/build/${json.buildId}` },
    status: (env, id) => ({ url: `https://api.codemagic.io/builds/${id}`, headers: { 'x-auth-token': env.CODEMAGIC_API_TOKEN } }),
    state: (json) => json.build?.status,
  },
  bitrise: {
    needs: ['BITRISE_API_TOKEN', 'BITRISE_APP_SLUG'],
    // Bitrise keeps the project's config itself: this working tree's bitrise.yml goes up first.
    start: (env, tag, yml) => [
      {
        url: `https://api.bitrise.io/v0.1/apps/${env.BITRISE_APP_SLUG}/bitrise.yml`,
        method: 'POST',
        headers: { Authorization: env.BITRISE_API_TOKEN, 'Content-Type': 'application/json' },
        body: { app_config_datastore_yaml: yml },
      },
      {
        url: `https://api.bitrise.io/v0.1/apps/${env.BITRISE_APP_SLUG}/builds`,
        method: 'POST',
        headers: { Authorization: env.BITRISE_API_TOKEN, 'Content-Type': 'application/json' },
        body: { hook_info: { type: 'bitrise' }, build_params: { tag, workflow_id: 'desktop-mac' } },
      },
    ],
    started: (_env, json) => json.build_slug && { id: json.build_slug, page: json.build_url },
    status: (env, id) => ({ url: `https://api.bitrise.io/v0.1/apps/${env.BITRISE_APP_SLUG}/builds/${id}`, headers: { Authorization: env.BITRISE_API_TOKEN } }),
    state: (json) => json.data?.status_text,
    artifacts: async (env, id, get) => {
      const at = `https://api.bitrise.io/v0.1/apps/${env.BITRISE_APP_SLUG}/builds/${id}/artifacts`;
      const headers = { Authorization: env.BITRISE_API_TOKEN };
      const list = (await get(at, headers)).data ?? [];
      // Each file's address is asked for one by one; it carries its own short-lived key.
      return Promise.all(list.map(async (a) => ({ name: a.title, url: (await get(`${at}/${a.slug}`, headers)).data.expiring_download_url, headers: {} })));
    },
  },
  circleci: {
    needs: ['CIRCLECI_TOKEN', 'CIRCLECI_PROJECT_SLUG', 'CIRCLECI_DEFINITION_ID'],
    // The tag's config and code: CircleCI refuses a config from another ref of the same repository.
    start: (env, tag) => [{
      url: `https://circleci.com/api/v2/project/${env.CIRCLECI_PROJECT_SLUG}/pipeline/run`,
      method: 'POST',
      headers: { 'Circle-Token': env.CIRCLECI_TOKEN, 'Content-Type': 'application/json' },
      body: { definition_id: env.CIRCLECI_DEFINITION_ID, config: { tag }, checkout: { tag }, parameters: { tag } },
    }],
    started: (env, json) => json.id && { id: json.id, page: `https://app.circleci.com/pipelines/${env.CIRCLECI_PROJECT_SLUG}/${json.number ?? ''}` },
    status: (env, id) => ({ url: `https://circleci.com/api/v2/pipeline/${id}/workflow`, headers: { 'Circle-Token': env.CIRCLECI_TOKEN } }),
    state: (json) => json.items?.map((w) => `${w.name}: ${w.status}`).join(', ') || 'no workflow yet',
    artifacts: async (env, id, get) => {
      const headers = { 'Circle-Token': env.CIRCLECI_TOKEN };
      const api = 'https://circleci.com/api/v2';
      const out = [];
      for (const w of (await get(`${api}/pipeline/${id}/workflow`, headers)).items ?? []) {
        for (const j of (await get(`${api}/workflow/${w.id}/job`, headers)).items ?? []) {
          if (j.job_number == null) continue;
          const kept = (await get(`${api}/project/${env.CIRCLECI_PROJECT_SLUG}/${j.job_number}/artifacts`, headers)).items ?? [];
          out.push(...kept.map((a) => ({ name: a.path.split('/').pop(), url: a.url, headers })));
        }
      }
      return out;
    },
  },
};

/** The names `provider` needs that `env` does not hold. */
export function missing(provider, env) {
  return PROVIDERS[provider].needs.filter((k) => !env[k]);
}

/** What a refusal says, in one line: the status and the provider's own words, cut short. Never the request. */
export function refusal(status, text) {
  let said = text;
  try {
    const j = JSON.parse(text);
    said = j.message ?? j.error_msg ?? j.error ?? text;
  } catch {
    // Not JSON: its text as it is.
  }
  return `${status} ${String(said).replace(/\s+/g, ' ').slice(0, 200)}`;
}

/**
 * Starts the Mac build of `tag` on the first of `order` that takes it. `send(request)` answers
 * `{ ok, status, text }`; `say(line)` reports. Answers `{ provider, id, page }`, or throws naming every refusal.
 */
export async function startFirst(order, env, tag, yml, send, say) {
  const why = [];
  for (const name of order) {
    const lack = missing(name, env);
    if (lack.length) {
      why.push(`${name}: not set up (add ${lack.join(', ')} to ~/.tauri/release.env)`);
      say(`  ${why.at(-1)}`);
      continue;
    }
    const p = PROVIDERS[name];
    let last = null;
    let refused = null;
    for (const request of p.start(env, tag, yml)) {
      last = await send(request);
      if (!last.ok) {
        refused = refusal(last.status, last.text);
        break;
      }
    }
    let build = null;
    if (!refused) {
      try {
        build = p.started(env, JSON.parse(last.text));
      } catch {
        // Falls through to "no build id".
      }
      if (!build) refused = `${last.status} answered no build id`;
    }
    if (refused) {
      why.push(`${name}: ${refused}`);
      say(`  ${why.at(-1)}`);
      continue;
    }
    return { provider: name, ...build };
  }
  throw new Error(`no provider took the Mac build of ${tag}:\n  ${why.join('\n  ')}\nBuild it on a Mac instead: pnpm release:desktop:local build`);
}

/** The two files of version `v` among a build's `kept`, or a refusal naming what it kept instead. */
export function macFiles(kept, v) {
  const want = [`Orrery_${v}_aarch64.dmg`, 'Orrery.app.tar.gz'];
  const found = want.map((n) => kept.find((a) => a.name === n));
  if (found.some((a) => !a)) {
    throw new Error(`the build kept ${kept.map((a) => a.name).join(', ') || 'nothing'}, not ${want.join(' and ')}: is it a finished build of v${v}?`);
  }
  return found;
}

async function getJson(url, headers) {
  const r = await fetch(url, { headers });
  if (!r.ok) throw new Error(refusal(r.status, await r.text()));
  return r.json();
}

/** A finished Bitrise or CircleCI build into the release: downloaded, the update archive signed here, uploaded. */
async function fetchBuild(o, env, tag) {
  const gh = (args) => execFileSync('gh', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  let draft;
  try {
    draft = gh(['release', 'view', tag, '--repo', REPO, '--json', 'isDraft', '--jq', '.isDraft']);
  } catch {
    throw new Error(`${tag} has no release on ${REPO} yet: pnpm release:desktop:local build on Windows opens it`);
  }
  Object.assign(process.env, signingEnv());
  const files = macFiles(await PROVIDERS[o.provider].artifacts(env, o.id, getJson), tag.slice(1));
  const dir = mkdtempSync(join(tmpdir(), 'orrery-mac-fetch-'));
  try {
    for (const f of files) {
      console.log(`  download ${f.name}`);
      const r = await fetch(f.url, { headers: f.headers });
      if (!r.ok) throw new Error(`${f.name}: ${refusal(r.status, await r.text())}`);
      await pipeline(Readable.fromWeb(r.body), createWriteStream(join(dir, f.name)));
    }
    const archive = join(dir, 'Orrery.app.tar.gz');
    sign(archive);
    console.log(`  upload into ${tag} (${draft === 'true' ? 'a draft' : 'published: the Mac joins it'})`);
    gh(['release', 'upload', tag, ...files.map((f) => join(dir, f.name)), `${archive}.sig`, '--repo', REPO, '--clobber']);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  console.log('  next: pnpm release:desktop:local publish');
}

function secrets() {
  const file = join(homedir(), '.tauri', 'release.env');
  const fromFile = existsSync(file) ? parseEnvFile(readFileSync(file, 'utf8')) : {};
  const out = {};
  for (const k of ORDER.flatMap((n) => PROVIDERS[n].needs)) {
    const v = process.env[k] ?? fromFile[k] ?? fromFile[`export ${k}`];
    if (v) out[k] = v.trim().replace(/^"(.*)"$/, '$1');
  }
  return out;
}

async function send(request) {
  const r = await fetch(request.url, { method: request.method ?? 'GET', headers: request.headers, body: request.body ? JSON.stringify(request.body) : undefined });
  return { ok: r.ok, status: r.status, text: await r.text() };
}

async function main() {
  const o = parseArgs(process.argv.slice(2));
  const env = secrets();
  if (o.verb === 'status') {
    const lack = missing(o.provider, env);
    if (lack.length) throw new Error(`${o.provider} is not set up: add ${lack.join(', ')} to ~/.tauri/release.env`);
    const p = PROVIDERS[o.provider];
    const r = await send(p.status(env, o.id));
    if (!r.ok) throw new Error(`${o.provider}: ${refusal(r.status, r.text)}`);
    console.log(`${o.provider} ${o.id}: ${p.state(JSON.parse(r.text)) ?? 'unknown'}`);
    return;
  }
  const tag = o.tag ?? `v${cargoVersion(readFileSync(join(root, 'harness', 'clients', 'desktop', 'Cargo.toml'), 'utf8'))}`;
  if (o.verb === 'fetch') {
    const lack = missing(o.provider, env);
    if (lack.length) throw new Error(`${o.provider} is not set up: add ${lack.join(', ')} to ~/.tauri/release.env`);
    console.log(`=== the Mac build of ${tag} from ${o.provider} ${o.id}`);
    return fetchBuild(o, env, tag);
  }
  console.log(`=== the Mac build of ${tag}`);
  const yml = readFileSync(join(root, 'bitrise.yml'), 'utf8');
  const got = await startFirst(o.only ? [o.only] : ORDER, env, tag, yml, send, (l) => console.log(l));
  console.log(`  ${got.provider} is building: ${got.page}`);
  console.log(`  next: pnpm release:desktop:mac status ${got.provider} ${got.id}`);
  if (got.provider !== 'codemagic') console.log(`  when it has finished: pnpm release:desktop:mac fetch ${got.provider} ${got.id}`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  main().catch((e) => {
    console.error(`release:desktop:mac: ${e.message}`);
    process.exit(1);
  });
}
