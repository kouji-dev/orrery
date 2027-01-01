// How a stage session is started and how its answer is read.  node --test .orrery/loop/session.test.mjs
import assert from 'node:assert/strict'
import test from 'node:test'
import { stage } from './conf.mjs'
import { buildArgs, buildPrompt, launcher, parseResult } from './session.mjs'

const after = (args, name) => args[args.indexOf(name) + 1]

test('a session gets its stage\'s model, tools and schema, and nothing of the user\'s own setup', () => {
  const args = buildArgs({ stage: 'build', settingsFile: 's.json', mcpFile: 'm.json', schema: '{}', sessionId: 'u-1' })
  assert.equal(args[0], '-p')
  for (const [name, value] of [['--model', stage('build').model], ['--effort', stage('build').effort], ['--max-budget-usd', String(stage('build').budget)], ['--setting-sources', 'project'],
    ['--settings', 's.json'], ['--mcp-config', 'm.json'], ['--tools', stage('build').tools], ['--json-schema', '{}'], ['--output-format', 'json'], ['--permission-mode', 'acceptEdits'], ['--session-id', 'u-1']])
    assert.equal(after(args, name), value, name)
  for (const flag of ['--disable-slash-commands', '--strict-mcp-config']) assert.ok(args.includes(flag))
  for (const flag of ['--bare', '--resume']) assert.ok(!args.includes(flag))
})

test('a read-only stage may edit nothing, no tools stays an empty list, and a resumed session keeps its id', () => {
  const args = buildArgs({ stage: 'screen', settingsFile: 's', schema: '{}', resume: 'old', sessionId: 'new' })
  assert.equal(after(args, '--tools'), '')
  assert.equal(after(args, '--resume'), 'old')
  for (const flag of ['--permission-mode', '--mcp-config', '--session-id']) assert.ok(!args.includes(flag), flag)
})

test('a brief is filled in once, and a value it lacks is named', () => {
  const text = buildPrompt('review', { design: 'keep {{stat}} and $& as they are', stat: '- a.mjs +1 -0', left: 'Nowhere.' })
  assert.match(text, /keep \{\{stat\}\} and \$& as they are/)
  assert.match(text, /- a\.mjs \+1 -0/)
  assert.throws(() => buildPrompt('review', { design: 'x' }), /\{\{stat\}\}/)
  assert.throws(() => buildPrompt('nothing', {}), /no brief/)
})

test('the answer is read from one object or from a list of messages', () => {
  const result = { type: 'result', is_error: false, result: 'text', structured_output: { a: 1 }, session_id: 's', total_cost_usd: 0.5, num_turns: 3, permission_denials: [{ tool_name: 'Bash' }],
    usage: { input_tokens: 1, output_tokens: 2, cache_read_input_tokens: 3, cache_creation_input_tokens: 4 } }
  const want = { ok: true, output: { a: 1 }, text: 'text', sessionId: 's', costUsd: 0.5, turns: 3, denials: [{ tool_name: 'Bash' }], usage: { in: 1, out: 2, cacheRead: 3, cacheWrite: 4 }, error: undefined }
  assert.deepEqual(parseResult(JSON.stringify(result)), want)
  assert.deepEqual(parseResult(JSON.stringify([{ type: 'system' }, result])), want)
})

test('a failed session, a missing answer and broken output are not ok, and say why', () => {
  const failed = parseResult(JSON.stringify({ type: 'result', subtype: 'error_max_budget_usd', is_error: true, total_cost_usd: 6, session_id: 's' }))
  assert.equal(failed.ok, false); assert.equal(failed.costUsd, 6); assert.match(failed.error, /error_max_budget_usd/)
  const silent = parseResult(JSON.stringify({ type: 'result', is_error: false, result: 'done' }))
  assert.equal(silent.ok, false); assert.match(silent.error, /shape of its schema/)
  assert.match(parseResult('Please log in').error, /Please log in/)
  assert.equal(parseResult('[]').ok, false)
})

test('a script stands in for claude with this node', () => {
  assert.deepEqual(launcher('C:/x/stub.mjs'), [process.execPath, 'C:/x/stub.mjs'])
  assert.deepEqual(launcher('C:/x/claude.exe'), ['C:/x/claude.exe'])
})
