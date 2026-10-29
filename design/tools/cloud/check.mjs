// Render every start like the runtime would; report holes and conditions that do not resolve.
export function check(name, tpl, logic, starts) {
  const DCLogic = class { constructor(p) { this.props = p; this.state = null; } setState(s) { this.state = Object.assign({}, this.state || {}, s); } };
  const Component = new Function('DCLogic', logic + '\nreturn Component;')(DCLogic);
  const re = /<sc-for list="\{\{([^}]+)\}\}" as="(\w+)"[^>]*>|<\/sc-for>|<sc-if value="\{\{([^}]+)\}\}"[^>]*>|<\/sc-if>|\{\{\s*([^}]+?)\s*\}\}/g;
  const root = { kids: [] }; const stack = [root]; let m;
  while ((m = re.exec(tpl))) {
    const top = stack[stack.length - 1];
    if (m[1]) { const n = { t: 'for', list: m[1], as: m[2], kids: [] }; top.kids.push(n); stack.push(n); }
    else if (m[3]) { const n = { t: 'if', cond: m[3], kids: [] }; top.kids.push(n); stack.push(n); }
    else if (m[0] === '</sc-for>' || m[0] === '</sc-if>') stack.pop();
    else top.kids.push({ t: 'hole', path: m[4] });
  }
  if (stack.length !== 1) console.log(name, 'UNBALANCED sc tags', stack.length);
  const get = (o, p) => p.split('.').reduce((x, k) => (x == null ? undefined : x[k]), o);
  let problems = 0; const seen = new Set();
  const report = (s, msg) => { if (!seen.has(s + msg)) { seen.add(s + msg); console.log(name, s, msg); problems++; } };
  const walk = (node, env, s) => node.kids.forEach((k) => {
    if (k.t === 'hole') { if (/^(true|false|\d+)$/.test(k.path)) return; if (get(env, k.path) === undefined) report(s, 'missing ' + k.path); }
    else if (k.t === 'if') { const c = get(env, k.cond); if (c === undefined) report(s, 'missing cond ' + k.cond); if (c) walk(k, env, s); }
    else { const arr = get(env, k.list); if (!Array.isArray(arr)) { report(s, 'not a list ' + k.list); return; } arr.forEach((it) => walk(k, Object.assign({}, env, { [k.as]: it }), s)); }
  });
  for (const s of starts) {
    const c = new Component({ start: s, still: true });
    let v;
    try { if (c.componentDidMount) c.componentDidMount(); v = c.renderVals(); }
    catch (e) { console.log(name, s, 'THROWS', e.stack.split('\n').slice(0, 3).join(' | ')); problems++; continue; }
    walk(root, v, s);
  }
  console.log(`${name}: ${starts.length} starts, ${problems} problems`);
  return problems;
}
