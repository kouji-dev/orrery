// .orrery/card.mjs: an idea as a person reads it, designed in product/designs/idea-card.html. It is Markdown with fixed parts and tight limits.
// bucket.mjs refuses a card that breaks them, and the ideas page draws it. It runs in the browser too, so it imports nothing.
export const PARTS = ['The problem', 'With it', 'Who it touches', 'Can a prompt do it?', 'What it costs']
/** Between With it and Who it touches, for every kind of idea, and only when a screen changes */
export const SCREENS = 'What changes on screen'
const count = t => t.split(/\s+/).filter(w => /\w/.test(w)).length

/** The two lines on top, and the Markdown of each part by its name */
export function split(card) {
  const [top, ...parts] = card.trim().split(/^## /m)
  return { top: top.replace(/\s+/g, ' ').trim(), parts: parts.map(p => { const [name, ...rest] = p.split('\n'); return [name.trim(), rest.join('\n').trim()] }) }
}
/** What a part is made of: { screen, source }, { graph }, { head, rows }, { list } or { text } */
export const blocks = text => [...text.matchAll(/^### (.+)\n```html\n([\s\S]*?)\n```$|```mermaid\n([\s\S]*?)```|((?:^\|.*\n?)+)|((?:^- .*\n?)+)|(^.+$)/gm)].map(([, screen, source, graph, rows, list, words]) => {
  if (screen) return { screen: screen.trim(), source }
  if (graph) return { graph }
  if (list) return { list: list.trim().split('\n').map(l => l.slice(2)) }
  if (!rows) return { text: words }
  const [head, , ...body] = rows.trim().split('\n').map(r => r.trim().slice(1, -1).split('|').map(c => c.trim()))
  return { head, rows: body }
})
/** A Mermaid flowchart, the part of it an idea needs: ["a box"], (["a person"]), -->, -->|"words"|, :::bad and :::new. Anything else throws. */
export function flowchart(source) {
  const nodes = new Map(), edges = []
  const reach = (a, b, seen = new Set()) => a === b || (!seen.has(a) && !!seen.add(a) && edges.some(e => !e.back && e.from === a && reach(e.to, b, seen)))
  const node = t => {
    const m = t.match(/^(\w+)(?:(\(?)\["([^"]+)"\]\)?)?(?::::(bad|new))?$/)
    if (!m) throw Error(`"${t}" is no box. Use name["words"], or (["words"]) for a person, with :::bad or :::new after it`)
    // Mermaid itself refuses its own words as names, so GitHub would show no graph
    if (/^(call|click|class|classDef|default|end|flowchart|graph|href|style|subgraph)$/.test(m[1])) throw Error(`"${m[1]}" is a word of Mermaid. Give the box another name`)
    const n = nodes.get(m[1]) ?? { id: m[1], at: 0 }
    if (m[3]) Object.assign(n, { text: m[3], person: !!m[2] })
    n.mark ??= m[4]; nodes.set(n.id, n)
    return n.id
  }
  const [head, ...lines] = source.trim().split('\n').map(l => l.trim()).filter(Boolean)
  if (head !== 'flowchart LR') throw Error('Start it with: flowchart LR')
  for (const line of lines) {
    const bits = line.split(/\s*-->(?:\|"([^"]*)"\|)?\s*/)
    for (let k = 0, from; k < bits.length; k += 2) { const to = node(bits[k]); if (k) edges.push({ from, to, back: reach(to, from), label: bits[k - 1] }); from = to }
  }
  for (const n of nodes.values()) if (!n.text) throw Error(`The box "${n.id}" has no words`)
  for (let n = 0; n < nodes.size; n++) for (const e of edges) if (!e.back) nodes.get(e.to).at = Math.max(nodes.get(e.to).at, nodes.get(e.from).at + 1)
  return { nodes: [...nodes.values()], edges }
}

const TAGS = /^(div|section|span|p|b|small|ul|ol|li|h[1-4]|hr|label|button|input|code|kbd|pre|table|thead|tbody|tr|th|td)$/
const NAMES = /^(class|style|title|type|value|placeholder|checked|disabled|data-(new|old|active|icon|s|status|focus|split)|aria-(label|selected|checked|current|pressed|disabled))$/
/** One screen, { today, then }, out of one piece of HTML: data-new stands only in `then`, data-old only in `today`. Null: the screen is not there.
 *  An idea can come from anyone, and the page also shows private things. So this reads less than a browser does, throws on all it does not know, and writes both sides anew
 *  from what it understood. `known`: the classes and variables of the design system, to refuse others by name. */
export function screen(html, known) {
  const top = { kids: [] }, open = [top], no = m => { throw Error(m) }
  let marks = 0
  for (const [all, close, tag, attrs, words] of html.trim().matchAll(/<(\/?)([a-z][a-z0-9]*)((?:\s+[a-z-]+(?:="[^"<>]*")?)*)\s*\/?>|([^<]+)|</g)) {
    if (words) { open.at(-1).kids.push(words); continue }
    if (!tag) no('a "<" that starts no element. Write &lt; for the sign, and attributes as name="value"')
    if (!TAGS.test(tag)) no(`<${tag}> is not allowed`)
    if (close) { if (open.length < 2 || open.pop().tag !== tag || attrs) no(`${all} closes another element`); continue }
    if (tag === 'button' && open.some(o => o.tag === 'button')) no('a button in a button: browsers take them apart. Make the outer one a span')
    const e = { tag, attrs, kids: [] }
    for (const [, name, value = ''] of attrs.matchAll(/([a-z-]+)(?:="([^"]*)")?/g)) {
      if (!NAMES.test(name)) no(`the attribute ${name} is not allowed`)
      if (name === 'data-new' || name === 'data-old') { e[name] = true; marks++ }
      if (name === 'data-icon' && (tag !== 'span' || !/^[a-z0-9-]+$/.test(value) || (known && !known.has('icon:' + value)))) no(`there is no icon ${value}. Write <span class="o-icon" data-icon="name"></span>, with a name from ui/angular/src/lib/icon/icons.ts`)
      if (name === 'class') for (const c of value.split(/\s+/)) if (c && known && !known.has(c)) no(`the class ${c} is not in ui/styles or window.css`)
      if (name === 'style') {
        if (/url|image|[\\@#&]|\/\*|rgb|hsl|oklch|fixed|sticky/i.test(value)) no('a style holds sizes and var(--name) only: ' + value)
        for (const [v] of value.matchAll(/--[\w-]+/g)) if (known && !known.has(v)) no(`${v} is not in ui/styles`)
        for (const [, prop, v] of value.matchAll(/([\w-]+)\s*:([^;]*)/g)) if (/color|background|border|outline|shadow|fill/.test(prop))
          for (const w of v.replace(/var\([^)]*\)/g, ' ').split(/\s+/)) if (w && !/^(none|transparent|currentcolor|inherit|solid|dashed|dotted|auto|[\d.]+(px|%|em)?)$/i.test(w)) no(`a colour is a var(--name): ${prop}:${v}`)
      }
    }
    open.at(-1).kids.push(e)
    if (tag !== 'hr' && tag !== 'input') open.push(e)
  }
  if (open.length > 1) no(`<${open.at(-1).tag}> is not closed`)
  const lead = e => e.kids?.find(k => k.tag || k.trim()), menus = e => e.kids?.forEach(k => { if (/"[^"]*\bo-menu__item\b/.test(k.attrs) && !/data-icon=/.test(lead(k)?.attrs)) no('every entry of a menu starts with its icon: <span class="o-icon" data-icon="name"></span>'); menus(k) })
  menus(top)
  const all = top.kids.filter(k => k.tag || k.trim()), root = all[0]
  if (all.length !== 1 || !root.tag) no('one element holds the whole screen')
  if (!marks) no('nothing changes. Mark what comes with data-new and what goes with data-old')
  const write = (e, other) => typeof e === 'string' ? e : e[other] ? '' : `<${e.tag}${e.attrs}${/button|input/.test(e.tag) ? ' tabindex="-1"' : ''}>${/hr|input/.test(e.tag) ? '' : e.kids.map(k => write(k, other)).join('') + `</${e.tag}>`}`
  return { today: write(root, 'data-new') || null, then: write(root, 'data-old') || null }
}

/** What is wrong with a card, with the fix. `whole`: a feature or a big idea says more than a bug or a small one. `known`: see screen(). */
export function problems(card, whole, known) {
  const { top, parts: every } = split(card), at = every.findIndex(([n]) => n === SCREENS), parts = every.filter((_, k) => k !== at), names = parts.map(([n]) => n), out = []
  const need = whole || names.length > 3 ? PARTS : PARTS.slice(0, 3)
  if (!top || count(top) > 35) out.push(`The top has ${count(top)} words. Say the problem and what the person gets in 35 at most, before the first ##`)
  if (names.join() !== need.join()) return [...out, `The parts must be, in this order: ${need.map(n => '## ' + n).join(', ')}`]
  // The screens do not count for the length, and one may show the name of a file
  const shown = at < 0 ? '' : every[at][1], rest = card.replace(shown, '')
  if (at >= 0) {
    const all = blocks(shown), bad = m => out.push(`${SCREENS}: ${m}`)
    if (every[at - 1]?.[0] !== 'With it') bad('it stands between With it and Who it touches')
    if (!all.length || all.some(b => !b.screen)) bad('only screens, each one "### its name" and a ```html block under it. When no screen changes, leave the part out')
    if (/\bF[a-z0-9]{9,}\b/.test(shown)) bad('no ids')
    for (const b of all) if (b.screen) try { screen(b.source, known); const n = b.source.length; if (n > 14000) bad(`"${b.screen}" has ${n} characters, 14000 at most`) } catch (e) { bad(`"${b.screen}": ${e.message}`) }
  }
  if (rest.length > 2400) out.push(`${rest.length} characters: 2400 at most. Leave out what only the builder needs`)
  if (/\bF[a-z0-9]{9,}\b|\bnear \d+|\w\.(rs|tsx?|mjs|jsx?)\b/.test(rest)) out.push('No ids, files or line numbers: those stay in the detail. Name another idea by what it does')
  for (const [name, text] of parts) {
    const all = blocks(text), bad = m => out.push(`${name}: ${m}`), items = all.flatMap(b => b.list ?? []), graphs = all.filter(b => b.graph), tables = all.filter(b => b.head)
    if (!all.length) bad('it is empty')
    const most = name === 'What it costs' ? 2 : 3
    if (items.length > most) bad(`${items.length} bullets, ${most} at most`)
    if (items.some(t => count(t) > 20)) bad('a bullet has more than 20 words')
    if (graphs.length > 1) bad('one graph at most')
    for (const { graph } of graphs) try {
      const { nodes } = flowchart(graph)
      if (nodes.length > 8) bad(`the graph has ${nodes.length} boxes, 8 at most`)
      if (nodes.some(n => n.text.length > 60)) bad('a box has more than 60 characters')
    } catch (e) { bad(e.message) }
    for (const t of tables) {
      if (t.rows.length > 4 || !t.rows.length) bad(`the table has ${t.rows.length} rows, 1 to 4`)
      if (t.rows.some(r => r.length !== t.head.length)) bad('a row of the table has another number of cells than its head')
    }
    if (name === 'Who it touches' && (all.length !== 1 || tables[0]?.head.join() !== 'Who,Today,With it')) bad('one table and nothing else: | Who | Today | With it |')
    if (name === 'Can a prompt do it?' && !/^(No|Partly)\. \S/.test(text)) bad('start with "No." or "Partly.", then say why. When a prompt can do all of it, it is no feature: drop it')
  }
  return out
}
