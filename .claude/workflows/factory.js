export const meta = {
  name: 'factory',
  description: 'Build the open tasks of docs/factory/tasks.json: one builder per stream, then a skeptic on its diff',
  whenToUse: 'To move Orrery towards a deployment: args = { streams: { <stream>: { tasks: [ids], owns: [paths], notes } } }. Run `pnpm factory gate <ids>` afterwards.',
  phases: [{ title: 'Build', detail: 'one agent per stream, on files of its own' }, { title: 'Review', detail: 'a skeptic reads the diff and fixes what it proves' }],
}
const RULES = `Repo: current directory, a shared working tree. Other agents edit other files at the same time.
- Tasks: docs/factory/tasks.json, by id. Read why, fix, files, accept. The code wins over the task's text: check the claim first; if it is false, change nothing for it and say so.
- Edit ONLY files you own (below) and new files beside them. Need another file? Report the exact change instead.
- NO git writes (commit, stash, checkout, reset, add). NO publish, deploy, push, real API call. NO docker. Never stop a process.
- Write the tests; do NOT run them. Compile only: \`cargo check -j 6 -p <crate> --tests\` (the target folder is shared: wait for the lock, never delete it), \`pnpm exec tsc --noEmit\`, \`node --check\`, \`bash -n\`.
- Do not edit docs/factory/*. A wrong acceptance command: report the right one.
- Changed behaviour a person or operator sees: its docs page in the same change (docs-site/ or cloud/README.md), limits included. Error messages say the fix.
- Smallest change that fully works. No invented features. Comments say why, in one line. No personal names or secrets.`
const REPORT = { type: 'object', required: ['tasks', 'needs', 'risks'], properties: {
  tasks: { type: 'array', items: { type: 'object', required: ['id', 'state', 'what'], properties: { id: { type: 'string' }, state: { type: 'string', enum: ['built', 'partly', 'not needed', 'blocked'] }, what: { type: 'string' }, accept: { type: 'array', items: { type: 'string' }, description: 'only when the task\'s own commands are wrong: the right ones' } } } },
  needs: { type: 'array', items: { type: 'string' }, description: 'exact changes needed in files this agent does not own, choices for the owner' },
  risks: { type: 'array', items: { type: 'string' } } } }
const streams = Object.entries(args.streams)
return Object.fromEntries((await pipeline(streams,
  ([name, s]) => agent(`${RULES}\n\nStream: ${name}\nTasks, in order: ${s.tasks.join(', ')}\nYou own: ${s.owns.join(', ')}\n${s.notes || ''}`, { label: `build:${name}`, phase: 'Build', schema: REPORT, model: 'opus', effort: 'medium' }),
  (built, [name, s]) => built && agent(`${RULES}\n\nYou review stream ${name}, built by someone else. Try to prove it wrong: read \`git diff\` and new files under ${s.owns.join(', ')}, their callers and tests.
Look for: a task claimed built whose problem still happens; data loss; money charged or a machine destroyed wrongly; one account reaching another's data; a secret in a log or argument; a race; a test that passes without testing; an older client or database that breaks; an error with no fix named.
Fix what you can prove, in the owned files, smallest change, with its test. Leave style alone. Their report: ${JSON.stringify(built)}
Return the same report shape for the final state, with what you fixed in \`what\`.`, { label: `review:${name}`, phase: 'Review', schema: REPORT, model: 'opus', effort: 'medium' }).then(r => ({ built, reviewed: r }), e => ({ built, error: e.message })),
)).map((r, i) => [streams[i][0], r]))
