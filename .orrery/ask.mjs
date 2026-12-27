// .orrery/ask.mjs: what the loops asked, what the user answered, and what was refused, so that nothing is asked twice.
//   "question"          shows the answers that may already settle it, and records the question if none does
//   answer ID "words"   the user's answer, in their words. The guard refuses it when the user is not here
//   list | repeats      everything | what happened again and again, and deserves a rule
import { fail, FILE, notes, logNote } from './lib.mjs'

const [cmd, id, words] = process.argv.slice(2)
const all = notes()
const answers = new Map(all.filter(n => n.kind === 'answer').map(n => [n.id, n]))
const questions = all.filter(n => n.kind === 'question')
const line = q => `${q.id} | asked ${q.at.slice(0, 16)} | ${q.text} | ` + (answers.has(q.id) ? `answered: "${answers.get(q.id).text}"` : 'no answer yet')

// Questions that share half of their longer words. The loop reads them and judges: a script cannot tell if two mean the same.
const bag = t => new Set(t.toLowerCase().match(/[\p{L}\d]{4,}/gu) ?? [])
const near = (a, b) => { const x = bag(a), y = bag(b); return [...x].filter(w => y.has(w)).length / Math.max(1, Math.min(x.size, y.size)) }

if (!cmd) fail('Use: "question", answer ID "words", list or repeats')
else if (cmd === 'list') console.log(questions.map(line).join('\n') || 'Nothing asked yet')
else if (cmd === 'answer') {
  if (!questions.some(q => q.id === id)) fail('No question ' + id)
  if (!words) fail("Give the user's answer in their own words")
  logNote({ kind: 'answer', id, text: words })
  console.log(`Saved. If it holds from now on, propose it as a rule: a file in ${FILE.proposals.split('/').slice(-2).join('/')}/`)
} else if (cmd === 'repeats') {
  // Each is told once. It counts from zero again after that, so it only comes back if nothing changed.
  const by = Object.entries(Object.groupBy(all.filter(n => ['block', 'denial', 'told'].includes(n.kind)), n => n.text))
    .map(([text, l]) => [text, l.slice(l.findLastIndex(n => n.kind === 'told') + 1)]).filter(([, l]) => l.length >= 5)
  for (const [text] of by) logNote({ kind: 'told', text })
  console.log(by.map(([text, l]) => `${l.length} times: ${text}\n  last: ${l.at(-1).what}`).join('\n') || 'Nothing')
} else {
  const known = questions.filter(q => near(q.text, cmd) >= 0.5).slice(-5)
  if (known.some(q => answers.has(q.id)))
    console.log('This may be answered already. If one of these settles it, do what it says and do not ask:\n' + known.map(line).join('\n')
      + '\nIf none does, ask with other words that say what is different.')
  else if (known.length) console.log('Already asked, and still open. Do not ask again, carry on without it:\n' + known.map(line).join('\n'))
  else {
    const q = 'Q' + Date.now().toString(36)
    logNote({ kind: 'question', id: q, text: cmd })
    console.log(`Recorded as ${q}. Tell the user once, in one line, and carry on. When they answer: node .orrery/ask.mjs answer ${q} "their words"`)
  }
}
