// .orrery/writes.mjs: what a command does, as far as its text says. guard.mjs decides with it, so that reading never needs a question.
// Limits: it reads the command, not the scripts a command runs. start.sh and the approved copies are behind it.
import path from 'node:path'

const KEYWORDS = /^(do|then|else|elif|if|while|until|time|!|\{|\}|done|fi)$/
// Programs that run the command after them: how many of their own words to skip
const WRAPPERS = { sudo: 0, rtk: 0, env: 0, command: 0, nohup: 0, exec: 0, nice: 0, xargs: 0, timeout: 1, watch: 0 }
const SHELLS = /^(ba|z|da)?sh$|^(pwsh|powershell)$/i
const CODE = /^(node|deno|bun|python[\d.]*|ruby|perl|php)$/i

// Split into words, on every separator outside quotes. A redirect becomes { to }.
function split(text) {
  const out = []; let words = [], redirects = [], w = null, quote = '', next = false
  const word = () => { if (w !== null) { next ? redirects.push(w) : words.push(w); next = false } w = null }
  const end = () => { word(); if (words.length || redirects.length) out.push({ words, redirects }); words = []; redirects = []; next = false }
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (quote) {
      if (c === quote) quote = ''
      else if (c === '\\' && quote === '"' && /["\\$`]/.test(text[i + 1] ?? '')) w += text[++i]
      else w += c
    } else if (c === '"' || c === "'") { quote = c; w ??= '' }
    else if (c === '\\' && text[i + 1] === '\n') i++
    else if (c === '\\' && /[\s"'\\$`;&|<>()]/.test(text[i + 1] ?? '')) w = (w ?? '') + text[++i]
    else if (c === '>') {
      if (/^\d$/.test(w ?? '')) w = null
      word()
      if (text[i + 1] === '>') i++
      if (text[i + 1] === '|') i++
      if (text[i + 1] === '&') { i++; while (/[\d-]/.test(text[i + 1] ?? '')) i++ } else next = true
    } else if (c === '&' && text[i + 1] === '>') word()
    else if (/[;&|\n()`]/.test(c)) end()
    else if (c === '#' && w === null) while (i + 1 < text.length && text[i + 1] !== '\n') i++
    else if (/\s/.test(c)) word()
    else w = (w ?? '') + c
  }
  end()
  return out
}
// What $(...) and `...` run, also inside double quotes. Single quotes run nothing.
function inner(text) {
  const t = text.replace(/'[^']*'/g, "''"), out = [...t.matchAll(/`([^`]*)`/g)].map(m => m[1])
  for (let at = t.indexOf('$('); at >= 0; at = t.indexOf('$(', at + 2)) {
    let depth = 0, i = at + 1
    do { depth += t[i] === '(' ? 1 : t[i] === ')' ? -1 : 0; i++ } while (depth && i < t.length)
    out.push(t.slice(at + 2, i - 1))
  }
  return out
}

// Every command in the text: { verb, args, redirects, code }. code is a program given in the command itself.
export function commands(text, depth = 0) {
  if (depth > 4) return [{ verb: '?', args: [], redirects: [], code: text }]
  const docs = []
  text = text.replace(/<<-?\s*(['"]?)(\w+)\1([^\n]*)\n([\s\S]*?)(\n\s*\2(?=\s*(\n|\)|$))|$)/g, (_, q, name, rest, body) => {
    docs.push({ body, runs: !q }); return ` <<${docs.length - 1}${rest}\n` })
  const out = [], loops = {}
  for (const s of split(text)) {
    let words = s.words, doc
    words = words.filter(x => { const m = x.match(/^<<(\d+)$/); if (m) doc = docs[m[1]]; return !m && x !== '<' })
    while (words.length && (KEYWORDS.test(words[0]) || /^\w+=/.test(words[0]))) words = words.slice(1)
    if (words[0] === 'for') { loops[words[1]] = words.slice(3); continue }
    let piped = false
    while (words[0] in WRAPPERS) {
      const skip = WRAPPERS[words[0]]; piped ||= words[0] === 'xargs'; words = words.slice(1)
      while (/^-|^\w+=/.test(words[0] ?? '')) words = words.slice(/^-[nPLIsud]$/.test(words[0]) ? 2 : 1)
      words = words.slice(skip)
    }
    // for f in a b; do rm $f: the loop's words stand in for $f
    const fill = w => { const v = w.match(/\$\{?(\w+)\}?/)?.[1]; return loops[v] ? loops[v].map(x => w.replace(/\$\{?\w+\}?/, () => x)) : [w] }
    words = words.flatMap(fill)
    if (piped) words = [...words, ...(out.at(-1)?.args ?? [])]
    const verb = (words[0] ?? '').replaceAll('\\', '/').split('/').at(-1).replace(/\.exe$/i, ''), args = words.slice(1)
    const c = { verb, args, redirects: s.redirects.flatMap(fill), code: '' }
    const flag = args.findIndex(a => /^(-[a-z]*[ce]|-p|-pe|--eval|--print|-command|eval)$/i.test(a))
    if (SHELLS.test(verb) && (flag >= 0 || doc)) out.push(...commands(flag >= 0 ? args[flag + 1] ?? '' : doc.body, depth + 1))
    else if (verb === 'eval') out.push(...commands(args.join(' '), depth + 1))
    // What features.mjs reads is ideas, not a program. A $(...) in it still runs, unless the heredoc is quoted
    else if (CODE.test(verb) && args[0] !== '.orrery/features.mjs') c.code =(flag >= 0 ? args[flag + 1] ?? '' : '') + (doc?.body ?? '')
    else if (doc?.runs) for (const t of inner(doc.body)) out.push(...commands(t, depth + 1))
    out.push(c)
  }
  for (const t of inner(text)) out.push(...commands(t, depth + 1))
  return out
}

const EACH = /^(rm|rmdir|mv|unlink|shred|truncate|touch|chmod|chown|tee|patch|del|ri|remove-item|move-item|rename-item|set-content|add-content|clear-content|out-file|new-item)$/i
const LAST = /^(cp|ln|install|rsync|scp|copy-item)$/i
const plainArgs = a => a.filter(x => !/^-/.test(x))

// The paths a command changes: { path, whole }. whole: everything inside goes with it.
export function writes(text) {
  const out = []; let cwd = ''
  for (const { verb, args, redirects } of commands(text)) {
    const at = (p, whole = false) => out.push({ path: cwd && !/^([\\/~$]|[a-z]:)/i.test(p) ? cwd + '/' + p : p, whole })
    redirects.forEach(r => at(r))
    const files = plainArgs(args)
    if (verb === 'cd') cwd = /^([\\/~$]|[a-z]:)/i.test(files[0] ?? '~') ? files[0] ?? '~' : path.posix.join(cwd, files[0])
    else if (EACH.test(verb)) files.forEach(f => at(f, /^(rm|mv|del|ri|remove-item|move-item|rename-item)$/i.test(verb)))
    else if (LAST.test(verb) && files.length > 1) {
      const to = files.at(-1); at(to)
      for (const f of files.slice(0, -1)) at(to.replace(/\/$/, '') + '/' + f.replaceAll('\\', '/').split('/').at(-1))
    } else if (/^(sed|perl)$/.test(verb) && args.some(a => /^-[a-zE]*i/.test(a) || a.startsWith('--in-place'))) files.forEach(f => at(f))
    else if (verb === 'find' && args.some(a => /^-(delete|exec|execdir|ok)$/.test(a)) && (args.includes('-delete') || /\b(rm|mv|tee|sed -i|truncate)\b/.test(args.join(' '))))
      args.slice(0, args.findIndex(a => a.startsWith('-'))).forEach(f => at(f, true))
    else if (verb === 'git') {
      const sub = files.findIndex(f => /^(checkout|restore|rm|mv)$/.test(f))
      if (sub === 0) files.slice(1).forEach(f => at(f, /^(rm|mv)$/.test(files[0])))
    } else if (/^(curl|wget|sort)$/.test(verb)) args.forEach((a, i) => /^(-o|-O|--output)$/.test(a) && args[i + 1] && at(args[i + 1]))
    else if (verb === 'dd') args.filter(a => a.startsWith('of=')).forEach(a => at(a.slice(3)))
    else if (args.some(a => /^--(write|fix)$/.test(a))) files.forEach(f => at(f))
  }
  return out
}

// Commands that change nothing by themselves. What they write through a redirect, writes() finds.
const READS = /^(|cat|head|tail|ls|wc|grep|rg|diff|cmp|stat|cut|echo|printf|cd|pwd|uniq|tr|jq|test|\[|\[\[|true|false|nl|od|file|basename|dirname|realpath|tree|md5sum|sha256sum|date|sleep|get-content|get-childitem|select-string|select-object|test-path|measure-object)$/i
const GIT_READS = /^(status|log|diff|show|blame|ls-files|ls-tree|rev-parse|rev-list|merge-base|check-ignore|fetch|add|grep|cat-file|worktree list|branch --show-current)\b/
const LOOP_SCRIPT = /^\.orrery\/(step\.mjs (builder|ideator) (start|show|yes|no|done|commit)|bucket\.mjs (add|set|edit|merge|group|alone|compare|run|next|list|scanned)|features\.mjs (add|sort|sorted|pairs|won|finals|grown|invented|taste)|ask\.mjs)\b/
export const onlyReads = text => commands(text).every(({ verb, args, code }) => {
  const all = args.join(' ')
  if (/^--(output|pre|upload-pack|exec)\b/m.test(args.join('\n'))) return false
  if (verb === 'node') return !code && (args[0] === '--check' || LOOP_SCRIPT.test(all) || /^~\/\.claude\/scripts\/cargo-shared-target\.mjs$/.test(args[0] ?? ''))
  if (verb === 'git') return GIT_READS.test(all)
  if (verb === 'sed') return args[0] === '-n' && /^(\/[^/]*\/|\d+|\$)(,(\/[^/]*\/|\+?\d+|\$))?p$/.test(args[1] ?? '') && !args.slice(2).some(a => /^-/.test(a))
  if (verb === 'sort') return !args.some(a => /^-o|^--output/.test(a))
  if (verb === 'find') return !args.some(a => /^-(delete|exec|execdir|ok|okdir|fprint.*|fls)$/.test(a))
  if (verb === 'awk') return !/>|\||system|inplace|-f/.test(all)
  return READS.test(verb)
})

// Sends work away, or changes history or files behind the guard's back
const GIT = /^(-(C|c)\s+\S+\s+|-\S+\s+)*(push|send-pack|commit|merge|rebase|pull|cherry-pick|revert|am|apply|switch|checkout(?!\s+--\s)|config|remote\s+(add|set-url|rename)|reset\s+--(hard|merge|keep))(\s|$)/
const GH_READS = /^((issue|pr|release|repo|run|workflow|label)\s+(view|list|status|diff|checks)\b|search\b|status\b|auth\s+status\b|help\b|--)/
export const sends = text => commands(text).some(({ verb, args, code }) => {
  const all = args.join(' ')
  if (code) return /\bgit\b[\s"',[\]]+(push|commit|merge|rebase|apply)\b|\bgh\b[\s"',[\]]+(pr|release|issue|api|repo|workflow)\b/.test(code)
  if (verb === 'git') return GIT.test(all)
  if (verb !== 'gh' || !all) return false
  if (args[0] !== 'api') return !GH_READS.test(all)
  return (/(^|\s)(-X|--method|-f|-F|--field|--raw-field|--input)/.test(all) || /\bgraphql\b/.test(all)) && !/(-X|--method)[\s=]*GET\b/i.test(all)
})
