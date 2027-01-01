// .orrery/loop/stub-claude.mjs: stands in for claude in the tests. ORRERY_STUB_FILE holds { stage: [answer, ...] }, used in order.
// An answer's _write { path: text } is applied in the session's folder first. What was asked is kept in <file>.calls.json.
import fs from 'node:fs'
import path from 'node:path'
import { parseArgs } from 'node:util'

const file = process.env.ORRERY_STUB_FILE, stage = process.env.ORRERY_STAGE
const args = parseArgs({ strict: false, allowPositionals: true, options: { resume: { type: 'string' }, 'session-id': { type: 'string' } } }).values
const prompt = fs.readFileSync(0, 'utf8'), log = file + '.calls.json', calls = fs.existsSync(log) ? JSON.parse(fs.readFileSync(log, 'utf8')) : []
const answer = JSON.parse(fs.readFileSync(file, 'utf8'))[stage]?.[calls.filter(c => c.stage === stage).length]
fs.writeFileSync(log, JSON.stringify([...calls, { stage, prompt, resume: args.resume, argv: process.argv.slice(2), cwd: process.cwd() }]))
if (!answer) { console.error(`The stub has no more answers for "${stage}". Add one to ${file}`); process.exit(1) }
const { _write = {}, ...output } = answer
for (const [p, text] of Object.entries(_write)) { fs.mkdirSync(path.dirname(path.resolve(p)), { recursive: true }); fs.writeFileSync(p, text) }
console.log(JSON.stringify({ type: 'result', subtype: 'success', is_error: false, result: '', structured_output: output, session_id: args.resume ?? args['session-id'], num_turns: 1,
  total_cost_usd: 0.01, usage: { input_tokens: 10, output_tokens: 5, cache_read_input_tokens: 100, cache_creation_input_tokens: 20 }, permission_denials: [] }))
