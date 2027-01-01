// .orrery/loop/gates.mjs: the checks after each stage. Pure: facts in, { ok, reasons } out. A reason says what to change.
const slash = p => p.replaceAll('\\', '/').replace(/^\.\//, '')

/** What a path is. The order matters: a board's folder may hold tests, a loop script is never plain source. */
export function kindOf(file) {
  const p = '/' + slash(file)
  if (/^\/(\.orrery|\.claude)\//.test(p)) return 'loop'
  if (p.startsWith('/product/')) return 'product'
  if (p.startsWith('/docs-site/')) return 'docs'
  if (p.startsWith('/design/')) return 'mockup'
  if (/\/(tests?|e2e)\/|\.(test|spec)\.|[/_]tests?\.rs$|conpty/.test(p)) return 'test'
  if (p.includes('/decisions/')) return 'decision'
  if (p.includes('/plans/')) return 'plan'
  return /\.(rs|[jt]sx?|[mc]js|css|html)$/.test(p) ? 'source' : 'other'
}

const verdict = reasons => ({ ok: !reasons.length, reasons })
const isDocs = p => ['docs', 'mockup'].includes(kindOf(p))
const docsOnly = design => design.files.every(f => isDocs(f.path))
const closed = p => ['loop', 'product'].includes(kindOf(p))

/** After design. `park` means no other round can help: only the person can settle it. */
export function designGate(design, { caps, fileExists }) {
  if (design.blocked?.trim()) return { ok: false, park: true, reasons: [design.blocked.trim()] }
  // Nothing to build: the proof must at least point at code that is there
  if (design.built?.trim()) return verdict((design.built.match(/[\w./-]+\.\w+/g) ?? []).some(fileExists) ? []
    : ['"built" names no file that exists: give, for each item, the file and the lines that show it is in the code. If an item is only there in part, empty "built" and design the rest.'])
  const no = [], { files, tests, docs } = design, lines = design.design.trimEnd().split('\n').length
  // The loops build without asking: a conflict with a decision is written down as a proposed one, which the person accepts or not at review
  if (design.decision?.trim() && !files.some(f => f.new && kindOf(f.path) === 'decision'))
    no.push('The design conflicts with a decision and plans no new one: add to "files" a new file in the decisions folder, with the status proposed. The old decision stays as it is.')
  if (lines > caps.designLines) no.push(`The design has ${lines} lines, the limit is ${caps.designLines}: cut what the docs page already says.`)
  if (!files.length) no.push('The design names no file: list in "files" every file the build changes or adds.')
  for (const p of [...files.map(f => f.path), ...tests.map(t => t.path), ...docs])
    if (/^([a-z]:|[\\/])|(^|[\\/])\.\.([\\/]|$)/i.test(p)) no.push(`${p} is not inside the repository: write the path from the repository's root.`)
    else if (closed(p)) no.push(`${p} belongs to the loop or to product/, which a run never changes: remove it from the design.`)
  for (const f of files) {
    if (!f.new && !fileExists(f.path)) no.push(`${f.path} does not exist: correct the path, or set "new" to true.`)
    if (f.new && fileExists(f.path)) no.push(`${f.path} exists already: set "new" to false and name the lines to read, or choose another path.`)
  }
  if (!tests.length && !docsOnly(design)) no.push('The design names no test: list in "tests" the test that proves the change.')
  // Rust keeps unit tests beside the code, in the file's own tests module
  for (const t of tests) if (kindOf(t.path) !== 'test' && !t.path.endsWith('.rs')) no.push(`${t.path} is not a test file: put the test in tests/, e2e/, a *.test.* or *.spec.* file, or the tests module of a Rust file.`)
  if (design.behaviour && !docs.some(p => kindOf(p) === 'docs')) no.push('Behaviour changes and no docs page is named: add the docs-site/ page that explains it to "docs".')
  if (design.ui && !docs.some(p => kindOf(p) === 'mockup')) no.push('A screen changes and no mockup is named: add its board under design/ to "docs".')
  return verdict(no)
}

/** After build. `changed` is git.changed, `diff` is git.addedDiff. */
export function buildGate({ design, answer, changed, diff }, { caps }) {
  const no = [], all = new Set(changed.map(c => slash(c.path))), kept = changed.filter(c => c.status !== 'D').map(c => c.path)
  const named = new Set([...design.files, ...design.tests, ...answer.outside.filter(o => o.why.trim())].map(f => f.path).concat(design.docs).map(slash))
  // The rules of the repository ask for these in every change, so a build need not explain them
  const goesWith = p => ['docs', 'mockup'].includes(kindOf(p)) || /(^|\/)CHANGELOG\.md$/.test(p)
  const left = new Set((answer.unchanged ?? []).filter(o => o.why.trim()).map(o => slash(o.path)))
  if (!answer.done) no.push(answer.blocked?.trim() ? `The build stopped: ${answer.blocked.trim()}` : 'The build is not finished: write what is left of the design, tests included.')
  for (const p of all)
    if (closed(p)) no.push(`${p} belongs to the loop or to product/: undo the change, a run never touches it.`)
    else if (!named.has(p) && !goesWith(p)) no.push(`${p} changed and the design does not name it: undo it, or list it in "outside" with the reason.`)
  for (const f of design.files) if (!all.has(slash(f.path)) && !left.has(slash(f.path))) no.push(`${f.path} is in the design and did not change: make its change (${f.change}), or list it in "unchanged" with the reason.`)
  if (!docsOnly(design) && !kept.some(p => kindOf(p) === 'test') && !/^\+\s*#\[(\w+::)*test\b/m.test(diff)) no.push(`No test file changed: write the tests the design names (${design.tests.map(t => t.path).join(', ')}).`)
  if (design.behaviour && !kept.some(p => kindOf(p) === 'docs')) no.push('Behaviour changed and no docs-site/ page did: update the page the design names.')
  if (design.ui && !kept.some(p => kindOf(p) === 'mockup')) no.push('A screen changed and no design/ file did: update the board the design names.')
  const c = commentShare(diff)
  if (c.lines >= 40 && c.share > caps.commentShare) no.push(`${c.comment} of ${c.lines} added source lines are comments (${Math.round(c.share * 100)}%, the limit is ${Math.round(caps.commentShare * 100)}%): keep only those that say why.`)
  return verdict(no)
}

/** Comments among the added non-blank source lines of a unified diff. Doc comments are the reference, so they count on neither side. */
export function commentShare(diff) {
  let source = false, left = 0, inDoc = false, lines = 0, comment = 0
  for (const l of diff.split('\n')) {
    const hunk = !left && l.match(/^@@ -\S+ \+\d+(?:,(\d+))? @@/)
    if (hunk) { left = Number(hunk[1] ?? 1); inDoc = false; continue }
    // `left` tells a file header from an added line that itself starts with "++"
    if (!left) { if (l.startsWith('+++ ')) source = kindOf(l.slice(4).replace(/^"?b\//, '').replace(/"?\t?$/, '')) === 'source'; continue }
    if (l[0] === '+' || l[0] === ' ') left--
    const t = l.slice(1).trim()
    if (l[0] !== '+' || !source || !t) continue
    if (inDoc || /^\/\*[*!]/.test(t)) { inDoc = !t.includes('*/'); continue }
    if (/^\/\/[/!]/.test(t)) continue
    lines++
    // A lone star only: `*count += 1` is Rust, not a comment
    if (/^(\/\/|\/\*|\*\/|\*(\s|$))/.test(t)) comment++
  }
  return { lines, comment, share: lines ? comment / lines : 0 }
}

/** After review. Only an important finding sends the work back; nits go on the card. */
export function reviewGate(review) {
  return verdict(review.verdict !== 'change' ? [] : review.findings.filter(f => f.severity === 'important').map(f => `${f.file}:${f.line} ${f.what} Fix: ${f.fix}`))
}
