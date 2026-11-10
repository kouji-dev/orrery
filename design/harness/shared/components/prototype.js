// <hx-prototype> — The harness TUI: the canvas prototype as one element.
// Its markup (holes, <sc-for>, <sc-if> and all) and its DCLogic class are the board's own, unchanged, run by
// ../design-system/dc-proto.js the way the canvas runtime ran them.
// Edit the markup in `template` and the behaviour in `class Component`, as on the board.
(self.DCProto = self.DCProto || []).push(function (proto, ds) {
const DCLogic = proto.DCLogic;

class Component extends DCLogic {
  constructor(props) {
    super(props);
    this.state = {
      items: [{ k: 'update', id: 'u0' }], input: '', caret: 0, phase: 'idle', queue: [], mode: 'default', model: 'claude-opus-4.1', provider: 'anthropic',
      ctx: 12, tin: 0, tout: 0, turns: [], ov: '', ovSel: 0, ovSel2: 1, slashSel: 0, ask: null, askSel: 0, allowBash: false, allowWrite: false,
      t0: 0, w0: 0, tick: 0, history: [], hIdx: -1, theme: 'graphite', mono: false, themePrev: null, armed: 0, quit: false, scroll: 0,
      pin: null, startedAt: Date.now(), tools: 0, mcpOpen: false, steer: '',
      todo: null, todoOpen: true, agents: [], agentsOpen: false, bgOpen: false, retry: null, q: null, plan: null, ea: null, toast: null, flash: null, escAt: 0
    };
    this.timers = []; this.cols = 120; this.rowsN = 46;
  }
  componentDidMount() {
    setTimeout(() => this.focus(), 60);
    // exported HTML loads ../harness/shared/tui-sheet.js (window.TUI) and the fonts after the first render: wait for both, then draw and measure again
    const wait = (n) => { if (window.TUI) { this.measure(); this.forceUpdate(); return; } if (n < 400) this.tuiT = setTimeout(() => wait(n + 1), 50); };
    if (!window.TUI) wait(0);
    try { if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => { this.measure(); this.forceUpdate(); }); } catch (e) {}
    this.spinT = setInterval(() => { const s = this.state; if (s.phase !== 'idle' || s.retry || (s.pin && s.pin.st !== 'idle' && !s.pin.fixed)) this.setState({ tick: s.tick + 1 }); }, 140);
  }
  componentWillUnmount() { this.clearTimers(); clearInterval(this.spinT); clearTimeout(this.tuiT); if (this._ro) this._ro.disconnect(); }
  focus() { if (this.kbd) { try { this.kbd.focus({ preventScroll: true }); } catch (e) {} } }
  // ---------- the terminal's size, in cells ----------
  measure() {
    const el = this.termEl, m = this.measureEl; if (!el || !m) return;
    const cw = m.getBoundingClientRect().width / 100 || 8;
    const cs = getComputedStyle(el);
    const w = el.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
    const h = el.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom);
    const cols = Math.max(40, Math.floor(w / cw)), rows = Math.max(16, Math.floor(h / 16));
    if (cols !== this.cols || rows !== this.rowsN) { this.cols = cols; this.rowsN = rows; this.forceUpdate(); }
  }
  setTerm(el) {
    if (!el || el === this.termEl) return; this.termEl = el;
    let p = el.parentElement, h = '';
    while (p && p !== document.body) { const m = /(?:^|;)\s*height:\s*(\d+(?:\.\d+)?)px/.exec(p.getAttribute('style') || ''); if (m) { h = m[1] + 'px'; break; } p = p.parentElement; }
    if (h !== (this._fillH || '')) { this._fillH = h; setTimeout(() => this.forceUpdate(), 0); }
    try { this._ro = new ResizeObserver(() => this.measure()); this._ro.observe(el); } catch (e) {}
    setTimeout(() => this.measure(), 0); setTimeout(() => this.measure(), 600);
  }
  // ---------- timing and state helpers ----------
  later(ms, fn) { const t = setTimeout(() => { this.timers = this.timers.filter((x) => x !== t); fn(); }, ms); this.timers.push(t); }
  clearTimers() { this.timers.forEach((t) => clearTimeout(t)); this.timers = []; }
  uid() { return Math.random().toString(36).slice(2); }
  push(it) { const id = it.id || this.uid(); this.setState((s) => ({ items: s.items.concat([Object.assign({ id: id }, it)]), scroll: 0 })); return id; }
  patchId(id, p) { this.setState((s) => ({ items: s.items.map((x) => (x.id === id ? Object.assign({}, x, typeof p === 'function' ? p(x) : p) : x)) })); }
  pinSet(st, title, det) { this.setState({ pin: { st: st, title: title, det: det, t0: Date.now() } }); }
  spend(tin, tout) { this.setState((s) => { const turns = s.turns.map((t, i) => (i === s.turns.length - 1 ? Object.assign({}, t, { tok: t.tok + tin + tout, cost: t.cost + tin * 0.000015 + tout * 0.000075 }) : t)); return { tin: s.tin + tin, tout: s.tout + tout, ctx: Math.min(94, s.ctx + Math.round((tin + tout) / 700)), turns: turns }; }); }
  toast(text, k) { clearTimeout(this.toastT); this.setState({ toast: { t: text, k: k || 'ok' } }); this.toastT = setTimeout(() => this.setState({ toast: null }), 2600); }
  stream(id, text, cps, done) {
    let i = 0; const step = () => {
      i = Math.min(text.length, i + Math.max(1, Math.round(cps / 20)));
      this.patchId(id, { text: text.slice(0, i), live: i < text.length });
      if (i < text.length) this.later(50, step); else if (done) this.later(200, done);
    };
    step();
  }
  fmt(n) { return n >= 1000 ? (n / 1000).toFixed(1) + 'k' : String(Math.round(n)); }
  money(n) { return '$' + n.toFixed(2); }
  secs(ms) { const s = Math.max(0, Math.round(ms / 1000)); return s < 60 ? s + 's' : Math.floor(s / 60) + 'm ' + (s % 60) + 's'; }
  out(lines) { this.push({ k: 'out', lines: lines }); }
  ok(text) { this.out([[['✓ ', 'ok'], [text, 'd']]]); }
  // ---------- commands: the host's builtins, the agents and theme extensions, the client's /theme and /cost.
  // The fourth field marks a command the design sheet specifies that the harness does not ship yet. ----------
  cmds() {
    return [
      ['/agents', '', 'The agents this harness has: name, command, where, tools, what each does.'],
      ['/agents create', '<what it is for>', 'Create a new agent: an agent-creator writes its whole file from what the person wants'],
      ['/agents run', '<name> <task>', 'Run any agent by name'],
      ['/compact', '', 'summarise the history to free context', 1],
      ['/context', '', 'what fills the context window', 1],
      ['/cost', '', 'tokens and cost, per turn'],
      ['/help', '', 'what you can type'],
      ['/mcp', '[add | remove <name>]', 'the MCP servers, and adding or removing one'],
      ['/model', '[provider]', 'switch the model, across every provider you set up'],
      ['/new', '', 'start a fresh conversation: same model, no history'],
      ['/providers', '[name]', 'set a provider up, change its key, endpoint or models, or remove it'],
      ['/quit', '', 'leave'],
      ['/resume', '', 'pick up an earlier session', 1],
      ['/reviewer', '<task>', 'Reviews the diff on this branch. Never edits.'],
      ['/rewind', '', 'go back to a checkpoint: code, chat or both', 1],
      ['/skills', '[add]', 'the skills the model is given, and adding one'],
      ['/theme', '', 'pick a theme · previews as you move'],
      ['/theme toggle', '', "Switch the person's theme between light and dark"]
    ];
  }
  mentionQ() { const m = /(^|\s)@(\S*)$/.exec(this.state.input.slice(0, this.state.caret)); return m ? m[2] : null; }
  mentionItems() { return ['src/webhooks/stripe.ts', 'src/lib/stripe-client.ts', 'stripeSignature']; }
  slashItems() {
    const q = this.state.input; if (!(q[0] === '/' || q[0] === '!') || /\n/.test(q)) return null;
    if (q[0] === '!') return { shell: true, items: [] };
    const items = this.cmds().filter((c) => c[0].startsWith(q));
    if (/\s/.test(q) && !items.length) return null;
    return { shell: false, items: items };
  }
  command(line) {
    const t = line.trim(); const s = this.state;
    this.setState({ input: '', caret: 0, history: [t].concat(s.history).slice(0, 30), hIdx: -1, slashSel: 0 });
    const parts = t.split(/\s+/); const name = parts[0]; const rest = parts.slice(1);
    const two = rest[0] ? name + ' ' + rest[0] : '';
    if (two === '/agents create') return this.agentsCreate(rest.slice(1).join(' '));
    if (two === '/agents run') return this.agentsRun(rest[1], rest.slice(2).join(' '));
    if (two === '/theme toggle') { const th = s.theme === 'paper' ? 'graphite' : 'paper'; this.setState({ theme: th, mono: false }); this.push({ k: 'echo', text: t }); this.ok('theme ' + th + ' (' + (th === 'paper' ? 'light' : 'dark') + ') · saved to [ui] theme'); return; }
    switch (name) {
      case '/help': case '/?': this.push({ k: 'echo', text: t }); this.push({ k: 'help' }); return;
      case '/cost': this.setState({ ov: 'cost', ovSel: Math.max(0, s.turns.length - 1) }); return;
      case '/context': this.setState({ ov: 'context', ovSel: 0 }); return;
      case '/resume': this.setState({ ov: 'resume', ovSel: 0 }); return;
      case '/rewind': this.setState({ ov: 'rewind', ovSel: 1 }); return;
      case '/compact': this.push({ k: 'echo', text: t }); this.push({ k: 'compact' }); this.setState({ ctx: 6 }); this.toast('history summarized · context 6%'); return;
      case '/model': case '/models': this.setState({ ov: 'models', ovSel: Math.max(0, this.modelList().findIndex((m) => m.id === s.model)), ovSel2: 1 }); return;
      case '/mcp': this.setState({ ov: 'mcp', ovSel: 0, mcpOpen: false }); return;
      case '/skills': case '/skill': this.setState({ ov: 'skills', ovSel: 0 }); return;
      case '/theme': { const cur = s.mono ? 'mono' : s.theme; this.setState({ ov: 'theme', ovSel: Math.max(0, this.themes().map((x) => x[0]).indexOf(cur)), themePrev: { theme: s.theme, mono: s.mono } }); return; }
      case '/providers': this.setState({ ov: 'providers', ovSel: 0 }); return;
      case '/new': case '/clear': this.clearTimers(); this.setState({ items: [], queue: [], phase: 'idle', ask: null, ea: null, q: null, plan: null, retry: null, pin: null, ctx: 4, turns: [], tin: 0, tout: 0, todo: null, agents: [], agentsOpen: false }); this.ok('new conversation · ' + s.model + ' · no history'); return;
      case '/quit': case '/exit': this.quit(); return;
      case '/agents': this.push({ k: 'echo', text: t }); this.push({ k: 'agents' }); return;
      case '/reviewer': this.agentsRun('reviewer', rest.join(' ') || 'review the diff on this branch'); return;
      default: this.push({ k: 'echo', text: t }); this.out([[['✗ ', 'er'], ['unknown command ' + name + ' · /help lists what you can type', 'er']]]);
    }
  }
  modelList() { return [{ id: 'claude-opus-4.1', prov: 'anthropic' }, { id: 'claude-sonnet-4.5', prov: 'anthropic' }, { id: 'gpt-5-codex', prov: 'openai' }, { id: 'gpt-5-mini', prov: 'openai' }]; }
  themes() { return [['graphite', 'dark · the default'], ['paper', 'light'], ['ansi-16', "your terminal's 16 colours"], ['mono', 'no colour · shape and words carry state']]; }
  quit() {
    this.clearTimers();
    const s = this.state; const files = {}; s.items.forEach((x) => { if (x.k === 'tool' && (x.name === 'Write' || x.name === 'Update') && x.st === 'ok') files[x.arg] = 1; });
    this.setState({ quit: true, phase: 'idle', ask: null, ov: '', armed: 0, exit: { ms: Date.now() - s.startedAt, cost: s.turns.reduce((a, t) => a + t.cost, 0), tok: s.tin + s.tout, files: Object.keys(files).length, turns: s.turns.length } });
  }
  newTurn(prompt) { const s = this.state; return s.turns.concat([{ n: s.turns.length + 1, prompt: prompt, model: s.model, tok: 0, cost: 0 }]); }
  // ---------- a turn, scripted the way the default harness runs one ----------
  send(text) {
    const t = (text || '').trim(); if (!t) return;
    const s = this.state;
    if (s.phase !== 'idle') { this.setState({ queue: s.queue.concat([{ text: t }]), input: '', caret: 0 }); return; }
    if (t[0] === '/') { this.command(t); return; }
    if (t[0] === '!') { this.shell(t.slice(1).trim()); return; }
    this.setState({ input: '', caret: 0, history: [t].concat(s.history).slice(0, 30), hIdx: -1, phase: 'think', t0: Date.now(), steer: '', tools: 0, turns: this.newTurn(t), todo: null, todoOpen: true, agents: [], agentsOpen: false });
    this.push({ k: 'user', text: t });
    this.pinSet('thinking', 'Thinking', 'planning the change');
    const question = /\?\s*$/.test(t) || /^(why|what|how|where|explain|which|who)\b/i.test(t);
    const fid = this.push({ k: 'fold', text: '', live: true, open: false, secs: 0 });
    const reason = question
      ? 'The question is about how webhooks flow. Map src/webhooks first, then read the handler, then answer with the path an event takes and where it can fail.'
      : 'PAY-412: handler returns 500 on any throw and Stripe retries hourly, so a blip loses minutes. Retry locally: 5 attempts, base 200 ms, full jitter; keep the 500 as the last resort. Check git history first: someone may have tried this.';
    this.stream(fid, reason, 280, () => {
      this.patchId(fid, { live: false, secs: Math.max(1, Math.round((Date.now() - this.state.t0) / 1000)) });
      this.spend(1200, 340);
      if (question) this.questionTurn(); else if (this.state.mode === 'plan') this.planTurn(); else this.changeTurn();
    });
  }
  say(text, then) { this.setState({ phase: 'say' }); this.pinSet('thinking', 'Writing', 'answering in the thread'); const id = this.push({ k: 'prose', text: '', live: true }); this.stream(id, text, 340, () => { this.spend(200, 180); then(); }); }
  tool(name, arg, ms, outs, then, o) {
    o = o || {};
    this.setState((s) => ({ phase: 'tool', tools: s.tools + 1 }));
    if (!o.quiet) this.pinSet('executing', 'Running ' + (o.label || name), o.det || name + ' · ' + arg);
    const id = this.push({ k: 'tool', name: name, arg: arg, st: 'run', outs: [], t0: Date.now(), dur: '' });
    const lines = [].concat(outs); const per = Math.max(1, Math.floor(ms / Math.max(1, lines.length)));
    if (o.progressive) lines.forEach((ln, i) => this.later(per * (i + 1) - 80, () => this.patchId(id, (x) => ({ outs: x.outs.concat([ln]) }))));
    this.later(ms, () => { this.patchId(id, (x) => ({ st: o.fail ? 'err' : 'ok', outs: o.progressive ? x.outs : lines, dur: (ms / 1000).toFixed(1) + 's' })); this.spend(380, 60); if (then) this.later(220, then); });
    return id;
  }
  takeSteer() { const st = this.state.steer; if (!st) return ''; this.setState((s) => ({ steer: '', items: s.items.map((x) => (x.k === 'steer' ? Object.assign({}, x, { applied: true }) : x)) })); return st; }
  setTodo(s) { this.setState({ todo: s }); }
  questionTurn() {
    this.tool('Glob', 'src/webhooks/**', 400, ['4 files'], () => {
      this.push({ k: 'comp', id2: 'tree' });
      this.tool('Read', 'src/webhooks/stripe.ts', 500, ['Read 142 lines'], () => {
        this.say('An event enters handleStripe(), which verifies the signature, then calls dispatchEvent(). Any throw becomes a 500, and Stripe retries on its own schedule, minutes apart. The ledger call inside dispatch is the one that fails under load.', () => this.finish());
      });
    });
  }
  planTurn() {
    this.say('Plan mode: nothing runs until you approve. Here is what I would do.', () => {
      this.setState({ phase: 'ask', plan: { s: 0 }, w0: Date.now() });
      this.pinSet('waiting', 'Waiting for you', 'approve, edit or reject the plan');
    });
  }
  changeTurn() {
    this.setTodo('apppp');
    this.say("I'll read the issue and the handler, check whether anyone tried this before, then wrap dispatch in a retry.", () =>
      this.tool('linear.get_issue', 'PAY-412', 700, ['"Stripe webhooks drop events on handler 5xx" · In Progress · assigned to you'], () =>
        this.subAgents(() =>
          this.tool('Read', 'src/webhooks/stripe.ts', 500, ['Read 142 lines'], () => {
            this.setTodo('dappp');
            const write = () => this.tool('Write', 'src/webhooks/retry.ts', 700, ['Wrote 24 lines'], () => {
              this.setTodo('ddapp');
              const st = this.takeSteer();
              const go = () => this.updateStep(() => {
                this.setTodo('dddap');
                this.retryStep(() => this.ask('Bash', 'npm test -- webhooks', 'runs the webhook suite in ~/northwind/payments', 'npm test*', () =>
                  this.tool('Bash', 'npm test -- webhooks', 1900, ['✓ webhooks/signature.test.ts (6)', '✓ webhooks/stripe.test.ts (9)', '✓ webhooks/retry.test.ts (5)', 'Tests 20 passed (20)'], () => {
                    this.setTodo('dddda');
                    this.say('PAY-412 is fixed on fix/stripe-retry. withRetry() makes 5 attempts with full jitter, capped at 10 s; the handler still returns 500 when every attempt fails. 20/20 webhook tests pass.', () => {
                      this.push({ k: 'comp', id2: 'table' });
                      this.setTodo('ddddd');
                      this.question();
                    });
                  }, { progressive: true, label: 'npm test', det: 'Bash · the webhook suite' })));
              });
              if (st) this.say('Steered: "' + st + '". Taking that into the next step.', go); else go();
            });
            if (this.state.mode === 'default' && !this.state.allowWrite) this.ask('Write', 'src/webhooks/retry.ts', 'a new file, 24 lines · default mode asks before edits', './src/**', write); else write();
          })), { label: 'linear.get_issue', det: 'MCP · linear' }));
  }
  subAgents(then) {
    const now = Date.now();
    this.setState({ agents: [{ n: 'explore', st: 'finding callers of dispatchEvent', run: 1, t0: now, tok: 0 }, { n: 'history', st: 'reading git log for src/webhooks', run: 1, t0: now, tok: 0 }], agentsOpen: true, phase: 'tool' });
    this.setState((s) => ({ tools: s.tools + 2 }));
    this.pinSet('executing', 'Running 2 agents', 'explore · history · depth 1 of 2 · ctrl+a');
    const a = this.push({ k: 'tool', name: 'Task', arg: 'explore · find every caller of dispatchEvent', st: 'run', outs: [], t0: now, dur: '' });
    const b = this.push({ k: 'tool', name: 'Task', arg: 'history · was a retry tried before?', st: 'run', outs: [], t0: now, dur: '' });
    const ag = (i, p) => this.setState((s) => ({ agents: s.agents.map((x, j) => (j === i ? Object.assign({}, x, p) : x)) }));
    this.later(700, () => { ag(0, { st: 'reading src/jobs/replay.ts', tok: 1800 }); ag(1, { st: 'git log -S withRetry', tok: 900 }); });
    this.later(1500, () => { ag(1, { st: 'reading commit a3f9c1', tok: 1700 }); });
    this.later(1900, () => { ag(0, { st: 'done · 3 callers', run: 0, tok: 4200, dur: '1.9s' }); this.patchId(a, { st: 'ok', dur: '1.9s', outs: ['3 callers: stripe.ts:59 · jobs/replay.ts:22 · admin/resend.ts:41'] }); this.spend(900, 200); });
    this.later(2600, () => { ag(1, { st: 'done · 1 finding', run: 0, tok: 2600, dur: '2.6s' }); this.patchId(b, { st: 'ok', dur: '2.6s', outs: ['a3f9c1 added a retry without jitter; reverted in 7c21e0 (thundering herd)'] }); this.spend(700, 150); });
    this.later(2900, then);
  }
  updateStep(then) {
    const done = (outs) => { this.patchId(this.eaId, { st: 'ok', outs: outs, dur: '0.4s' }); this.push({ k: 'comp', id2: 'diff' }); this.spend(380, 60); this.later(250, then); };
    if (this.state.mode === 'default' && !this.state.allowWrite) {
      this.eaId = this.push({ k: 'tool', name: 'Update', arg: 'src/webhooks/stripe.ts', st: 'wait', outs: [], dur: '' });
      this.eaDone = done;
      this.setState({ phase: 'ask', ea: { s: 0, d: '○○' }, w0: Date.now() });
      this.pinSet('waiting', 'Waiting for you', 'review each hunk of the edit');
      return;
    }
    this.eaId = this.tool('Update', 'src/webhooks/stripe.ts', 450, [], null, { det: 'Update · 2 hunks' });
    this.later(470, () => done(['Updated with +3 −1']));
  }
  eaResolve(d) {
    const acc = [...d].filter((x) => x === '✓').length;
    this.setState({ ea: null, phase: 'tool' });
    if (!acc) { this.patchId(this.eaId, { st: 'deny', outs: ['both hunks rejected by you'] }); this.say('Left stripe.ts as it was. withRetry() exists but nothing calls it yet; say how you want dispatch wrapped.', () => this.finish()); return; }
    this.eaDone([d === '✓✓' ? 'Updated with +3 −1' : d[0] === '✓' ? 'Updated with +2 −1 · hunk 2 rejected' : 'Updated with +1 · hunk 1 rejected']);
  }
  retryStep(then) {
    const until = Date.now() + 4200;
    this.setState({ phase: 'retry', retry: { a: 2, until: until, t0: Date.now() } });
    this.pinSet('loading', 'Retrying', 'anthropic rate limit');
    this.retryGo = () => { clearTimeout(this.retryT); this.retryGo = null; this.setState({ retry: null, phase: 'tool' }); then(); };
    this.retryT = setTimeout(() => this.retryGo && this.retryGo(), 4200);
  }
  question() {
    this.setState({ phase: 'ask', q: { s: 0 }, w0: Date.now() });
    this.pinSet('waiting', 'Waiting for you', 'the agent asked a question');
  }
  qAnswer(i) {
    const C = ['Yes, push', 'No, keep it local', 'Open a draft PR'];
    this.setState({ q: null, phase: 'tool' });
    this.out([[['? ', 'b ac'], ['Push fix/stripe-retry to origin? ', 'd'], [C[i], 'i']]]);
    if (i === 0) this.tool('git.push', 'origin fix/stripe-retry', 900, ['To github.com:northwind/payments.git', '* [new branch] fix/stripe-retry -> fix/stripe-retry'], () => this.finish(), { label: 'git push', det: 'git · origin' });
    else if (i === 2) this.tool('github.create_pull_request', 'draft · fix/stripe-retry → main', 1300, ['draft PR #418 · fix(webhooks): retry Stripe dispatch with backoff', 'github.com/northwind/payments/pull/418'], () => this.finish(), { label: 'github', det: 'MCP · github · draft PR' });
    else { this.ok('kept local · nothing pushed'); this.finish(); }
  }
  shell(cmd) {
    const c = cmd || 'git status --short';
    this.setState({ input: '', caret: 0, history: ['!' + c].concat(this.state.history).slice(0, 30), hIdx: -1, phase: 'tool', t0: Date.now(), tools: 0 });
    this.push({ k: 'user', text: '!' + c });
    const out = /test/.test(c) ? ['Tests 20 passed (20)'] : /git/.test(c) ? [' M src/webhooks/stripe.ts', '?? src/webhooks/retry.ts'] : /ls/.test(c) ? ['package.json  src  test  tsconfig.json'] : /dev/.test(c) ? ['ready on http://localhost:3000 · moved to the background · ctrl+b'] : ['exit 0'];
    if (/dev/.test(c)) this.setState({ bgOpen: true });
    this.tool('Shell', c, 600, out, () => {
      this.out([[['  ', ''], ['its output goes with your next message', 'd']]]);
      this.setState({ phase: 'idle' }); this.pinSet('idle', 'Ready', 'type a prompt · / commands');
    }, { label: '!' + c.split(' ')[0], det: 'your shell · not the model' });
  }
  agentsCreate(what) {
    const w = what || 'a reviewer that reads the diff and never edits';
    const name = /review/i.test(w) ? 'reviewer' : ((w.split(/\s+/).find((x) => x.length > 3) || 'helper').toLowerCase().replace(/[^a-z-]/g, '') || 'helper');
    this.setState({ phase: 'think', t0: Date.now(), tools: 0, turns: this.newTurn('/agents create ' + w) });
    this.push({ k: 'user', text: '/agents create ' + w });
    this.pinSet('thinking', 'Creating an agent', 'the agent-creator writes its file');
    this.later(900, () => this.tool('agents.author', name, 1400, ['tools   git.*, lsp.*', 'edits   never · asks before any write', 'model   inherits ' + this.state.model], () => {
      this.out([[['  ', ''], ['saved ~/.orrery/agents/' + name + '.md — `' + name + '` is an agent from the next session: /' + name + ' <task>', 'd']]]);
      this.finish();
    }, { label: 'agent-creator', det: 'writing ~/.orrery/agents/' + name + '.md' }));
  }
  agentsRun(name, task) {
    const n = name || 'reviewer', t = task || 'review the diff on this branch';
    this.setState({ phase: 'tool', t0: Date.now(), tools: 0, turns: this.newTurn('/' + n + ' ' + t), agents: [{ n: n, st: 'reading the diff', run: 1, t0: Date.now(), tok: 0 }], agentsOpen: true });
    this.push({ k: 'user', text: '/agents run ' + n + ' ' + t });
    this.tool('Task', n + ' · ' + t, 2400, ['context: fresh · tools git.*, lsp.*', '2 comments on src/webhooks/retry.ts', 'retry.ts:18 cap the delay at 10 s · retry.ts:31 log each attempt'], () => {
      this.setState((s) => ({ agents: s.agents.map((x) => Object.assign({}, x, { run: 0, st: 'done · 2 comments', tok: 3100, dur: '2.4s' })) }));
      this.finish();
    }, { progressive: true, label: n, det: 'sub-agent · depth 1 of 2' });
  }
  ask(tool, cmd, why, always, then) {
    if ((tool === 'Bash' && this.state.allowBash) || (tool !== 'Bash' && this.state.allowWrite)) { then(); return; }
    const id = this.push({ k: 'tool', name: tool, arg: cmd, st: 'wait', outs: [], dur: '' });
    this.setState({ phase: 'ask', w0: Date.now(), askSel: 0, ask: { tool: tool, cmd: cmd, why: why, always: always, then: then, id: id } });
    this.pinSet('waiting', 'Waiting for you', 'allow ' + tool + '? answer below');
  }
  answer(key) {
    const a = this.state.ask; if (!a) return;
    if (key === 'e') { this.out([[['  ', ''], [a.tool + ' ' + a.cmd + ' matches no allow rule, and [permissions] asks for ' + (a.tool === 'Bash' ? 'bash(*)' : 'write(**)') + '. y runs it once · a adds ' + a.tool.toLowerCase() + '(' + a.always + ') to allow · n skips it · esc denies and stops the turn', 'd']]]); return; }
    if (key === 'n' || key === 'esc') {
      this.patchId(a.id, { st: 'deny', outs: ['denied by you'] });
      this.setState({ ask: null });
      if (key === 'esc') { this.stop('denied · ↑ edits your prompt'); return; }
      this.say('Skipped ' + a.tool + '. Tell me how you want it run, or allow it next time.', () => this.finish());
      return;
    }
    const extra = { ask: null, phase: 'tool' }; if (key === 'a') { if (a.tool === 'Bash') extra.allowBash = true; else extra.allowWrite = true; }
    this.setState((st) => Object.assign({ items: st.items.filter((x) => x.id !== a.id) }, extra));
    if (key === 'a') { this.ok('always allowed ' + a.tool.toLowerCase() + '(' + a.always + ') · written to .orrery/config.toml [permissions] allow'); this.toast('rule saved · [permissions] allow'); }
    a.then();
  }
  finish() {
    const s = this.state; const ms = Date.now() - s.t0; const t = s.turns[s.turns.length - 1] || { tok: 0, cost: 0 };
    this.push({ k: 'done', detail: this.secs(ms) + ' · ' + s.tools + (s.tools === 1 ? ' tool' : ' tools') + ' · ' + this.fmt(t.tok) + ' tok · ' + this.money(t.cost) });
    this.setState({ phase: 'idle', todoOpen: false, agentsOpen: false, todo: s.todo && s.todo.indexOf('p') < 0 && s.todo.indexOf('a') < 0 ? null : s.todo, pin: { st: 'done', title: 'Done', det: s.tools + ' tools · ' + this.fmt(t.tok) + ' tokens · ' + this.money(t.cost), t0: s.t0, fixed: this.secs(ms) } });
    this.later(2600, () => { if (this.state.phase === 'idle') this.setState({ pin: { st: 'idle', title: 'Ready', det: 'type a prompt · / commands', t0: Date.now(), fixed: 'just now' } }); });
    const q = this.state.queue; if (q.length) { this.setState({ queue: q.slice(1) }); this.later(500, () => this.send(q[0].text)); }
  }
  stop(why) {
    this.clearTimers(); clearTimeout(this.retryT); this.retryGo = null;
    const ms = Date.now() - this.state.t0;
    this.setState((s) => ({
      items: s.items.map((x) => (x.live ? Object.assign({}, x, { live: false, secs: x.secs || Math.max(1, Math.round(ms / 1000)) }) : (x.st === 'run' || x.st === 'wait' ? Object.assign({}, x, { st: 'err', outs: (x.outs || []).concat(['stopped']) }) : x))),
      phase: 'idle', ask: null, ea: null, q: null, plan: null, retry: null, agents: s.agents.map((a) => (a.run ? Object.assign({}, a, { run: 0, int: 1, st: 'stopped by you' }) : a))
    }));
    this.push({ k: 'int', detail: this.secs(ms) + ' · ' + (why || 'esc · ↑ edits your prompt') });
    this.setState({ pin: { st: 'idle', title: 'Stopped', det: 'the turn was interrupted · the queue waits for you', t0: Date.now(), fixed: this.secs(ms) } });
  }
  steer(text) { const t = (text || '').trim(); if (!t) return; this.setState({ steer: t, input: '', caret: 0 }); this.push({ k: 'steer', text: t }); }
  // ---------- keys (clients/ratatui app/keys.rs, and the design sheet's key list) ----------
  onKey(e) {
    const s = this.state; const k = e.key; const ctrl = e.ctrlKey || e.metaKey; const lk = k.toLowerCase();
    const stop = () => { e.preventDefault(); e.stopPropagation(); };
    if (s.quit) { stop(); if (k === 'Enter') this.setState({ quit: false, items: [], turns: [], tin: 0, tout: 0, ctx: 4, pin: null, queue: [], todo: null, agents: [], startedAt: Date.now() }); return; }
    if (ctrl && lk === 'c') {
      stop();
      if (s.phase !== 'idle') { this.stop('ctrl+c · ↑ edits your prompt'); return; }
      if (s.ov) { this.closeOv(); return; }
      if (s.input) { this.setState({ input: '', caret: 0 }); return; }
      if (s.armed && Date.now() - s.armed < 2000) { this.quit(); return; }
      this.setState({ armed: Date.now() }); this.later(2000, () => this.setState({ armed: 0 })); return;
    }
    if (s.armed) this.setState({ armed: 0 });
    if (ctrl && lk === 'd' && !s.input) { stop(); this.quit(); return; }
    if (k === 'Tab' && e.shiftKey) {
      stop(); const M = ['default', 'accept', 'plan']; const m = (M.indexOf(s.mode) + 1) % 3;
      this.setState({ mode: M[m], flash: { m: m } }); clearTimeout(this.flashT); this.flashT = setTimeout(() => this.setState({ flash: null }), 1800); return;
    }
    if (ctrl && lk === 'o') { stop(); this.setState((st) => { const items = st.items.slice(); for (let i = items.length - 1; i >= 0; i--) if (items[i].k === 'fold' || items[i].k === 'compact') { items[i] = Object.assign({}, items[i], { open: !items[i].open }); break; } return { items: items }; }); return; }
    if (ctrl && lk === 't') { stop(); if (s.todo) this.setState({ todoOpen: !s.todoOpen }); else this.toast('no todos yet · the agent writes them on a task', 'info'); return; }
    if (ctrl && lk === 'a') { stop(); if (s.agents.length) this.setState({ agentsOpen: !s.agentsOpen }); else this.toast('no agents ran yet · the agent starts them with Task', 'info'); return; }
    if (ctrl && lk === 'b') { stop(); this.setState({ bgOpen: !s.bgOpen }); return; }
    if (ctrl && lk === 'k' && !s.ov && s.phase !== 'ask') { stop(); this.setState({ ov: 'palette', ovSel: 0 }); return; }
    if (ctrl && lk === 'r' && !s.ov && s.phase !== 'ask') { stop(); this.setState({ ov: 'search', ovSel: 0 }); return; }
    if (k === 'PageUp') { stop(); this.setState({ scroll: s.scroll + Math.max(4, this.rowsN - 12) }); return; }
    if (k === 'PageDown') { stop(); this.setState({ scroll: Math.max(0, s.scroll - Math.max(4, this.rowsN - 12)) }); return; }
    if (k === 'End' && s.scroll) { stop(); this.setState({ scroll: 0 }); return; }
    if (s.retry && lk === 'r' && !s.input && !ctrl) { stop(); if (this.retryGo) this.retryGo(); return; }
    if (s.phase === 'ask') {
      if (k === 'Escape') { stop(); if (s.ask) this.answer('esc'); else { if (s.ea) this.patchId(this.eaId, { st: 'deny', outs: ['denied by you'] }); this.stop('denied · ↑ edits your prompt'); } return; }
      if (s.ea) return this.eaKey(e, stop, lk);
      if (s.q) return this.qKey(e, stop, k);
      if (s.plan) return this.planKey(e, stop, k, lk);
      if (s.ask) {
        if (['y', 'a', 'n', 'e'].indexOf(lk) >= 0 && !ctrl) { stop(); this.answer(lk); return; }
        if (k === 'ArrowRight' || k === 'ArrowDown' || k === 'Tab') { stop(); this.setState({ askSel: (s.askSel + 1) % 4 }); return; }
        if (k === 'ArrowLeft' || k === 'ArrowUp') { stop(); this.setState({ askSel: (s.askSel + 3) % 4 }); return; }
        if (k === 'Enter') { stop(); this.answer(['y', 'a', 'n', 'e'][s.askSel]); return; }
      }
      stop(); return;
    }
    if (s.ov) { this.ovKey(e, stop); return; }
    const mq = this.mentionQ();
    if (mq != null) {
      const n = this.mentionItems().length;
      if (k === 'ArrowDown') { stop(); this.setState({ slashSel: (s.slashSel + 1) % n }); return; }
      if (k === 'ArrowUp') { stop(); this.setState({ slashSel: (s.slashSel + n - 1) % n }); return; }
      if (k === 'Tab' || (k === 'Enter' && !e.shiftKey)) {
        stop(); const pick = this.mentionItems()[s.slashSel % n]; const before = s.input.slice(0, s.caret).replace(/@\S*$/, '@' + pick + ' ');
        const v = before + s.input.slice(s.caret); this.setState({ input: v, caret: before.length, slashSel: 0 }); return;
      }
      if (k === 'Escape') { stop(); const before = s.input.slice(0, s.caret).replace(/@\S*$/, ''); this.setState({ input: before + s.input.slice(s.caret), caret: before.length }); return; }
    }
    const sl = this.slashItems();
    if (sl && !sl.shell && sl.items.length) {
      const n = sl.items.length; const at = Math.min(s.slashSel, n - 1); const c = sl.items[at];
      if (k === 'ArrowDown') { stop(); this.setState({ slashSel: (at + 1) % n }); return; }
      if (k === 'ArrowUp') { stop(); this.setState({ slashSel: (at + n - 1) % n }); return; }
      if (k === 'Tab') { stop(); const v = c[0] + (c[1] ? ' ' : ''); this.setState({ input: v, caret: v.length, slashSel: 0 }); return; }
      if (k === 'Escape') { stop(); this.setState({ input: '', caret: 0 }); return; }
      if (k === 'Enter' && !e.shiftKey) {
        stop();
        if (/^</.test(c[1])) { const v = c[0] + ' '; this.setState({ input: v, caret: v.length, slashSel: 0 }); return; }
        if (s.phase !== 'idle') { this.send(c[0]); return; }
        this.command(c[0]); return;
      }
    }
    if (k === 'Escape') {
      stop();
      if (s.phase !== 'idle') { this.stop(); return; }
      if (s.scroll) { this.setState({ scroll: 0 }); return; }
      if (!s.input && s.escAt && Date.now() - s.escAt < 700) { this.setState({ ov: 'rewind', ovSel: 1, escAt: 0 }); return; }
      this.setState({ escAt: Date.now() }); return;
    }
    if (k === 'Enter' && !e.shiftKey) {
      stop();
      if (ctrl && s.phase !== 'idle') { this.steer(s.input); return; }
      this.send(s.input); return;
    }
    if (!s.input && /^[1-3]$/.test(k) && !s.items.some((x) => x.k === 'user')) {
      stop(); const S = ['Explain how webhooks are handled in src/webhooks', 'Finish PAY-412 on fix/stripe-retry', 'Why does test/retry.test.ts fail?'];
      const v = S[+k - 1]; this.setState({ input: v, caret: v.length }); return;
    }
    if (k === '?' && !s.input) { stop(); this.setState({ ov: 'help' }); return; }
    if (k === 'ArrowUp' && (!s.input || s.hIdx >= 0) && s.history.length) { stop(); const i = Math.min(s.history.length - 1, s.hIdx + 1); this.setState({ hIdx: i, input: s.history[i], caret: s.history[i].length }); return; }
    if (k === 'ArrowDown' && s.hIdx >= 0) { stop(); const i = s.hIdx - 1; const v = i >= 0 ? s.history[i] : ''; this.setState({ hIdx: i, input: v, caret: v.length }); return; }
  }
  eaKey(e, stop, lk) {
    stop(); const ea = this.state.ea;
    const setD = (i, c) => { const d = [...ea.d]; d[i] = c; const nd = d.join(''); if (nd.indexOf('○') < 0) { this.setState({ ea: Object.assign({}, ea, { d: nd }) }); this.later(350, () => this.eaResolve(nd)); } else this.setState({ ea: { s: nd.indexOf('○'), d: nd } }); };
    if (lk === 'j' || e.key === 'ArrowDown') this.setState({ ea: Object.assign({}, ea, { s: (ea.s + 1) % 2 }) });
    else if (lk === 'k' || e.key === 'ArrowUp') this.setState({ ea: Object.assign({}, ea, { s: (ea.s + 1) % 2 }) });
    else if (lk === 'y' || e.key === 'Enter' || e.key === ' ') setD(ea.s, '✓');
    else if (lk === 'n') setD(ea.s, '✗');
    else if (lk === 'a') { this.setState({ ea: Object.assign({}, ea, { d: '✓✓' }) }); this.later(300, () => this.eaResolve('✓✓')); }
    else if (lk === 'r') { this.setState({ ea: Object.assign({}, ea, { d: '✗✗' }) }); this.later(300, () => this.eaResolve('✗✗')); }
  }
  qKey(e, stop, k) {
    stop(); const q = this.state.q;
    if (/^[1-3]$/.test(k)) { this.qAnswer(+k - 1); return; }
    if (k === 'ArrowDown') this.setState({ q: { s: (q.s + 1) % 3 } });
    else if (k === 'ArrowUp') this.setState({ q: { s: (q.s + 2) % 3 } });
    else if (k === 'Enter') this.qAnswer(q.s);
  }
  planKey(e, stop, k, lk) {
    stop(); const p = this.state.plan;
    const pick = (i) => {
      this.setState({ plan: null });
      if (i === 0) { this.setState({ mode: 'accept', phase: 'tool' }); this.ok('plan approved · mode → accept edits'); this.changeTurn(); }
      else if (i === 1) { this.ok('editing the plan · change the prompt and send it'); this.setState({ input: 'Finish PAY-412, but cap the delay at 10 s', caret: 41 }); this.finish(); }
      else { this.out([[['✗ ', 'er'], ['plan rejected · nothing ran', 'd']]]); this.finish(); }
    };
    if (lk === 'a') pick(0); else if (lk === 'e') pick(1); else if (lk === 'r') pick(2);
    else if (k === 'ArrowRight' || k === 'Tab') this.setState({ plan: { s: (p.s + 1) % 3 } });
    else if (k === 'ArrowLeft') this.setState({ plan: { s: (p.s + 2) % 3 } });
    else if (k === 'Enter') pick(p.s);
  }
  closeOv() {
    const s = this.state;
    if (s.ov === 'theme' && s.themePrev) this.setState({ theme: s.themePrev.theme, mono: s.themePrev.mono });
    this.setState({ ov: '', themePrev: null }); setTimeout(() => this.focus(), 0);
  }
  ovKey(e, stop) {
    const s = this.state; const k = e.key;
    if (k === 'Escape') { stop(); this.closeOv(); return; }
    if (s.ov === 'help' || s.ov === 'context') { stop(); if (k === 'Enter' || k === '?') this.closeOv(); return; }
    const n = { cost: s.turns.length || 1, models: 4, mcp: 4, skills: 4, theme: 4, providers: 3, rewind: 4, resume: 3, palette: 1, search: 1 }[s.ov] || 1;
    if (k === 'ArrowDown' || k === 'ArrowUp') { stop(); const v = (s.ovSel + (k === 'ArrowDown' ? 1 : n - 1)) % n; this.setState({ ovSel: v }); if (s.ov === 'theme') this.previewTheme(v); return; }
    if (s.ov === 'models' && (k === 'ArrowLeft' || k === 'ArrowRight')) { stop(); this.setState({ ovSel2: Math.max(0, Math.min(2, s.ovSel2 + (k === 'ArrowRight' ? 1 : -1))) }); return; }
    if (k === 'Enter') {
      stop();
      const close = () => this.setState({ ov: '' });
      if (s.ov === 'models') { const m = this.modelList()[s.ovSel]; this.setState({ model: m.id, provider: m.prov, ov: '' }); this.ok('model ' + m.id + ' · effort ' + ['low', 'medium', 'high'][s.ovSel2] + ' · saved to [providers] default'); this.toast('model → ' + m.id); }
      else if (s.ov === 'theme') { this.setState({ ov: '', themePrev: null }); this.toast('theme ' + this.themes()[s.ovSel][0] + ' · saved to [ui] theme'); }
      else if (s.ov === 'mcp') { this.setState({ mcpOpen: !s.mcpOpen }); return; }
      else if (s.ov === 'providers') { close(); this.providerFlow(['gemini', 'anthropic', 'openai'][s.ovSel]); }
      else if (s.ov === 'palette') { this.setState({ ov: 'models', ovSel: 0, ovSel2: 1 }); return; }
      else if (s.ov === 'search') { close(); const v = 'add retries to the stripe webhook'; this.setState({ input: v, caret: v.length }); }
      else if (s.ov === 'rewind') { close(); const R = ['4 · run webhook tests', '3 · add withRetry()', '2 · read the handler', '1 · PAY-412: stripe webhooks…'][s.ovSel]; this.ok('rewound to ' + R + ' · code and chat restored · 2 files reverted'); this.toast('checkpoint restored'); }
      else if (s.ov === 'resume') { close(); const R = ['add retries to stripe webhook', 'migrate billing to v2 API', 'why is CI slow'][s.ovSel]; this.ok('resumed "' + R + '" · history loaded'); }
      else close();
      setTimeout(() => this.focus(), 0); return;
    }
    stop();
  }
  providerFlow(name) {
    this.push({ k: 'echo', text: '/providers ' + name });
    if (name !== 'gemini') { this.ok(name + ' is set up · /providers ' + name + ' changes its key, endpoint or models'); return; }
    this.setState({ phase: 'tool', t0: Date.now(), tools: 0 });
    this.pinSet('loading', 'Setting up Gemini', 'checking GEMINI_API_KEY and listing models');
    const id = this.push({ k: 'tool', name: 'providers', arg: 'gemini · key from $GEMINI_API_KEY', st: 'run', outs: [], t0: Date.now(), dur: '' });
    this.later(1300, () => {
      this.patchId(id, { st: 'ok', dur: '1.3s', outs: ['key ok · gemini-2.5-pro, gemini-2.5-flash', 'apiKey = "$GEMINI_API_KEY" written to ~/.orrery/config.toml [providers.gemini]'] });
      this.setState({ phase: 'idle', pin: { st: 'done', title: 'Gemini is set up', det: '/model lists its 2 models', t0: Date.now(), fixed: '1s' } });
    });
  }
  previewTheme(i) { this.setState({ theme: i === 1 ? 'paper' : 'graphite', mono: i === 3 }); }
  // ---------- drawing ----------
  threadLines(w, M) {
    const T = window.TUI; const s = this.state;
    const { sp, fit, para, user, prose, tool, res, outcome, wrap, table, pr } = T;
    const out = [];
    out.push(...T.r('banner', { name: 'payments-agent', ver: '0.9.2', path: '~/northwind/payments', br: 'fix/stripe-retry', trust: 1, model: s.model, prov: s.provider, st: s.phase === 'idle' ? 'idle' : 'thinking' }, w, M));
    out.push([]);
    if (!s.items.some((x) => x.k !== 'update')) { s.items.forEach((x) => x.k === 'update' && out.push(...T.r('update', {}, w, M), [])); out.push(...T.r('firstrun', {}, w, M)); }
    else s.items.forEach((it) => {
      if (it.k === 'update') out.push(...T.r('update', {}, w, M), []);
      else if (it.k === 'user' || it.k === 'echo') out.push(...user(it.text, w), []);
      else if (it.k === 'fold') {
        const run = it.live; const ic = M ? [run ? '[thinking]' : '[thought]', run ? 'b' : 'i'] : run ? T.spin('ac') : ['✻', 'd'];
        const secs = run ? Math.max(1, Math.round((Date.now() - s.t0) / 1000)) : it.secs;
        out.push([ic, [run ? ' Thinking… ' + secs + 's' : ' Thought for ' + secs + 's', 'it d'], [it.open ? ' ▾' : ' ▸ ctrl+o', 'd']]);
        if (it.open) wrap(it.text || ' ', w - 4).forEach((x, i, a) => out.push([['  │ ', 'dd'], [x, 'it d'], ...(run && i === a.length - 1 ? [[' ', 'cur']] : [])]));
        out.push([]);
      }
      else if (it.k === 'prose') out.push(...prose(it.text || '', w, { caret: it.live }), []);
      else if (it.k === 'tool') {
        const el = Date.now() - (it.t0 || Date.now());
        const dur = it.st === 'run' ? (el / 1000).toFixed(1) + 's' : it.dur;
        out.push(...tool(it.name, it.arg, w, M, { st: it.st, dur: dur }));
        (it.outs || []).forEach((o, i) => out.push(...res(o, w, it.st === 'deny' ? 'dd' : /^stopped$/.test(o) ? 'er' : /^✓|passed/.test(o) ? 'd2' : 'd', i === 0)));
        out.push([]);
      }
      else if (it.k === 'comp') { out.push(...T.r(it.id2, {}, w, M).map((l) => (Array.isArray(l) && it.id2 !== 'table' ? [sp(2), ...l] : l)), []); }
      else if (it.k === 'compact') { out.push(...T.r('compact', it.open ? { v: 'open' } : {}, w, M), []); }
      else if (it.k === 'steer') out.push(fit([['↳ ', 'ac'], ['steer: ', 'd'], [it.text, 'i'], [it.applied ? '  · taken' : '  · at the next tool boundary', 'd']], w), []);
      else if (it.k === 'out') { it.lines.forEach((l) => out.push(l)); out.push([]); }
      else if (it.k === 'help') {
        out.push([['Type a message to talk to the model, or:', 'i']]);
        [['/new', 'start a fresh conversation: same model, no history'], ['/model [provider]', 'switch the model, across every provider you set up'], ['/providers [name]', 'set a provider up, change its key, endpoint or models, or remove it'], ['/mcp [add | remove <name>]', 'the MCP servers, and adding or removing one'], ['/compact [N] [prompt]', 'summarize history, keep what you say (not built, plan 49)'], ['/context', "what fills the model's window (not built, plan 49)"], ['/skills [add]', 'the skills the model is given, and adding one'], ['!<command>', 'run a shell command; its output goes with your next message'], ['/help', 'what you can type'], ['/quit', 'leave']]
          .forEach((c) => out.push(...para([['- ', 'dd'], [c[0], 'b'], [' — ', 'dd']], c[1], w, 'd')));
        out.push(...para([['- ', 'dd'], ['Esc', 'b'], [' — ', 'dd']], 'close a question, or stop a turn · ^D — quit', w, 'd'));
        out.push(...para([], 'also: /agents · /cost · /theme · /<agent> <task> · @ files · ? keys', w, 'dd'), []);
      }
      else if (it.k === 'agents') {
        const C = [{ h: 'AGENT', w: 9 }, { h: 'COMMAND', w: 10 }, { h: 'FROM', w: 17, p: 2 }, { h: 'TOOLS', w: 14, p: 1 }, { h: '', w: 10, flex: 1, p: 3 }];
        out.push(...table(C, [['reviewer', '/reviewer', '~/.orrery/agents', 'git.*, lsp.*', ['Reviews the diff. Never edits.', 'd']], ['tests', '/tests', '.orrery/agents', 'fs.*, bash', ['Writes and runs tests for a change.', 'd']], ['docs', '/docs', '.orrery/agents', 'fs.*', ['Keeps docs/ in step with the code.', 'd']]], w, { lead: 0 }));
        out.push([], [['/agents create <what it is for> writes another · /agents run <name> <task>', 'd']], []);
      }
      else if (it.k === 'done') out.push(outcome('done', it.detail, w, M), []);
      else if (it.k === 'int') out.push(outcome('int', it.detail, w, M), []);
    });
    if (s.retry) {
      const left = Math.max(0, s.retry.until - Date.now()); const bw = Math.min(20, w - 10); const tot = s.retry.until - s.retry.t0;
      out.push(fit([T.g(M, '▲', 'rate limit', 'at'), [' anthropic rate limit · retry ' + s.retry.a + '/5 in ', 'at'], [pr(Math.ceil(left / 1000) + 's', 3), 'b']], w));
      out.push(fit([...T.bar(Math.round((1 - left / tot) * 10), 10, bw, M, 'at'), ['  r now · esc cancel', 'd']], w));
    } else if (s.pin) {
      const p = s.pin; const live = ['thinking', 'executing', 'loading'].indexOf(p.st) >= 0;
      const t = p.fixed || this.secs(Date.now() - (p.st === 'waiting' ? s.w0 : p.t0));
      out.push(...T.r('status', { st: p.st, title: p.title, t: t, det: p.det, tok: live ? '↑ ' + this.fmt(s.tin) + '  ↓ ' + this.fmt(s.tout) : '', spinner: live }, w, M));
    }
    s.queue.forEach((q) => out.push(fit([['⎿ ', 'dd'], ['queued: ', 'd'], [q.text, 'i']], w)));
    return out;
  }
  panelLines(W, M) {
    const T = window.TUI; const s = this.state; const out = [];
    if (s.agentsOpen && s.agents.length) {
      out.push(T.rule(W, [['Agents ', 'b'], [String(s.agents.length), 'd']], [['ctrl+a', 'd']], 'dd'));
      s.agents.forEach((a) => {
        const m = M ? [a.run ? '[running]' : a.int ? '[stopped]' : '[done]', 'b'] : a.run ? ['●', 'lv blink'] : a.int ? ['■', 'dd'] : ['✓', 'ok'];
        const t = a.dur || this.secs(Date.now() - a.t0);
        out.push(T.lr([T.sp(2), m, [' ' + T.ps(a.n, 9), 'i'], [a.st, 'd']], [[T.pr(this.fmt(a.tok), 5) + '  ' + T.pr(t, 4), 'd']], W, true));
      });
    }
    if (s.bgOpen) out.push(...T.r('bg', {}, W, M));
    if (s.todo) out.push(...T.r('todos', { s: s.todo, open: s.todoOpen ? 1 : 0 }, W, M));
    if (out.length) out.push([]);
    return out;
  }
  dockLines(W, M) {
    const T = window.TUI; const s = this.state; const { sp, fit, box, sel, ps, lr, table } = T;
    const ov = (rows, t, r, c) => box(rows, W, { t: [[t, 'b' + (c ? ' ' + c : '')]], r: r ? [[r, 'd']] : null, c: M ? 'i' : c || 'ac', k: M ? 'h' : 'r' });
    const iw = W - 4;
    if (s.ov === 'cost') {
      if (!s.turns.length) return ov([[['no turns yet', 'd']], [['— tok · $ —', 'd']]], 'Cost', 'esc close');
      const C = [{ h: 'turn', w: 16, flex: 1 }, { h: 'model', w: 17, p: 2 }, { h: 'tokens', w: 7, a: 'r' }, { h: 'cost', w: 7, a: 'r' }];
      const rows = s.turns.map((t) => [t.n + '  ' + t.prompt, t.model, this.fmt(t.tok), this.money(t.cost)]);
      const byM = {}; s.turns.forEach((t) => { byM[t.model] = byM[t.model] || { tok: 0, cost: 0 }; byM[t.model].tok += t.tok; byM[t.model].cost += t.cost; });
      const tot = s.turns.reduce((a, t) => a + t.cost, 0);
      const inner = [...table(C, rows, iw, { sel: s.ovSel }), [], [['per model', 'd']],
        ...table(C, Object.keys(byM).map((m) => [['', ''], m, this.fmt(byM[m].tok), this.money(byM[m].cost)]), iw, { noHead: 1 }), [],
        lr([['session', 'b'], ['  ' + this.secs(Date.now() - s.startedAt) + ' · ' + s.turns.length + (s.turns.length === 1 ? ' turn' : ' turns') + ' · ' + this.fmt(s.tin + s.tout) + ' tok', 'd']], [['total ', 'd'], [this.money(tot), 'b']], iw, true)];
      return ov(inner, 'Cost', '↑↓ turn · esc close');
    }
    if (s.ov === 'context') return box(T.r('context', {}, iw, M), W, { r: [['/context · esc close', 'd']], c: M ? 'i' : 'ac', k: M ? 'h' : 'r' });
    if (s.ov === 'search') return T.r('search', { v: 'hist' }, W, M);
    if (s.ov === 'palette') return T.r('palette', { q: '' }, W, M);
    if (s.ov === 'rewind') return T.r('rewind', { s: s.ovSel }, W, M);
    if (s.ov === 'resume') return T.r('resume', { s: s.ovSel }, W, M);
    if (s.ov === 'models') return T.r('models', { s: s.ovSel, e: s.ovSel2 }, W, M);
    if (s.ov === 'mcp') return T.r('mcp', { s: s.ovSel, v: s.mcpOpen ? 'open' : undefined }, W, M);
    if (s.ov === 'skills') return T.r('skills', { s: s.ovSel }, W, M);
    if (s.ov === 'help') return T.r('help', {}, W, M);
    if (s.ov === 'theme') return ov(this.themes().map((t, i) => { const on = i === s.ovSel; const l = fit([[on ? '❯ ' : '  ', on ? 'ac' : ''], [ps(t[0], 10), on ? 'b' : 'i'], [t[1], 'd']], iw); return on ? sel(l) : l; }), 'Theme', '↑↓ preview · enter keep · esc restore');
    if (s.ov === 'providers') {
      const P = [['gemini', 'not set up · API key or Google sign-in'], ['anthropic', 'signed in · Claude Max'], ['openai', 'api key · 2 models']];
      return ov(P.map((p, i) => { const on = i === s.ovSel; const l = fit([[on ? '❯ ' : '  ', on ? 'ac' : ''], [ps(p[0], 11), on ? 'b' : 'i'], [p[1], i ? 'd' : 'at']], iw); return on ? sel(l) : l; }), 'Providers', 'enter set up · esc close');
    }
    if (s.phase === 'ask' && s.ea) return ov(T.r('editapprove', { s: s.ea.s, d: s.ea.d }, iw, M), 'Apply this edit?', 'y/n hunk · esc deny & stop', 'at');
    if (s.phase === 'ask' && s.q) return ov([...T.r('question', { s: s.q.s }, iw, M), [], [['1-3 pick · ↑↓ move · enter answer', 'd']]], 'The agent asks', 'esc stop');
    if (s.phase === 'ask' && s.plan) return T.r('plan', { s: s.plan.s }, W, M);
    if (s.phase === 'ask' && s.ask) {
      const a = s.ask; const wide = W >= 64;
      const t = M ? [['[permission]', 'b'], [' Allow ' + a.tool + '?', 'b']] : [['Allow ' + a.tool + '?', 'b at']];
      const ch = [['y', 'allow once'], ['a', 'always "' + a.always + '"'], ['n', 'deny'], ['e', 'explain']];
      const item = (k, l, i) => { const on = i === s.askSel; const x = [[k, 'b'], [' ' + l, 'i']]; return on ? sel([['❯ ', 'ac'], ...x]) : [sp(2), ...x]; };
      const body = [[[a.cmd, 'i']], [[a.why, 'd']], []];
      if (wide) { const l = []; ch.forEach((x, i) => { if (i) l.push(sp(2)); l.push(...item(x[0], x[1], i)); }); body.push(l); } else ch.forEach((x, i) => body.push(item(x[0], x[1], i)));
      return box(body, W, { t: t, r: wide ? [['esc deny & stop', 'd']] : null, c: M ? 'i' : 'at', k: M ? 'h' : 'r' });
    }
    const mq = this.mentionQ();
    if (mq != null) {
      const items = [['src/webhooks/stripe.ts', 'file'], ['src/lib/stripe-client.ts', 'file'], ['stripeSignature', 'ƒ retry.ts:4']]; const at = s.slashSel % items.length;
      return box(items.map((x, i) => { const on = i === at; const nm = x[0].toLowerCase().indexOf(mq.toLowerCase()); const name = nm >= 0 && mq ? [[x[0].slice(0, nm), 'i'], [x[0].slice(nm, nm + mq.length), M ? 'b u' : 'b ac'], [x[0].slice(nm + mq.length), 'i']] : [[x[0], 'i']]; const l = lr([[on ? '❯ ' : '  ', on ? 'ac' : ''], ...name], [[x[1], 'd']], iw, true); return on ? sel(l) : l; }), W, { t: [['@ files', 'd']], b: [['tab insert', 'd']] });
    }
    const sl = this.slashItems();
    if (sl) {
      const wide = W >= 60; const rows = [];
      if (sl.shell) rows.push([['!', 'b ac'], [s.input.slice(1) || '<command>', 'i']], [['runs in your shell · its output goes with your next message', 'd']]);
      else if (!sl.items.length) rows.push([[M ? '[none] ' : '✗ ', 'd'], ['no command matches ' + s.input, 'd']], [['/help lists what you can type · ! runs a shell command', 'd']]);
      else {
        const q = s.input; const at = Math.min(s.slashSel, sl.items.length - 1); const top = Math.max(0, Math.min(at - 3, sl.items.length - 8));
        sl.items.slice(top, top + 8).forEach((c, j) => {
          const on = top + j === at;
          const l = [[on ? '❯ ' : '  ', on ? 'ac' : ''], [c[0].slice(0, q.length), M ? 'b u' : 'b ac'], [c[0].slice(q.length), 'b'], ...(wide ? [[ps(c[1] ? ' ' + c[1] : '', Math.max(2, 37 - c[0].length)), 'd'], [c[2], 'd'], ...(c[3] ? [[' · designed', 'dd']] : [])] : [])];
          rows.push(on ? sel(fit(l, iw)) : fit(l, iw));
        });
        if (!wide) { const c = sl.items[at]; rows.push(fit([['  ' + (c[1] ? c[1] + ' · ' : '') + c[2], 'd']], iw)); }
      }
      return box(rows, W, { t: [['commands', 'd']], r: sl.items.length > 8 ? [[(Math.min(s.slashSel, sl.items.length - 1) + 1) + '/' + sl.items.length, 'd']] : null, b: [['tab complete', 'd']] });
    }
    return [];
  }
  transientLines(W, M) {
    const T = window.TUI; const s = this.state; const out = [];
    if (s.flash) { const D = [['default', 'asks before edits and commands', 'd2'], ['⏵⏵ accept edits', 'edits run, commands still ask', 'ac'], ['⏸ plan', 'read-only · proposes a plan first', 'at']]; const m = D[s.flash.m], nx = D[(s.flash.m + 1) % 3]; out.push(T.fit([['mode → ', 'd'], [m[0], 'b ' + m[2]], ['  ' + m[1], 'd'], ['  · shift+tab: ' + nx[0], 'dd']], W)); }
    if (s.toast) { const ic = { ok: ['✓ ', 'ok'], info: ['· ', 'ac'], warn: ['▲ ', 'at'] }[s.toast.k] || ['✓ ', 'ok']; out.push(T.lr([], [M ? ['[' + s.toast.k + '] ', 'b'] : ic, [s.toast.t, 'i']], W, true)); }
    return out;
  }
  inputLines(W, M) {
    const T = window.TUI; const s = this.state; const { box, sp, len } = T;
    const asking = s.phase === 'ask'; const running = s.phase !== 'idle' && !asking;
    const focus = !asking && !s.ov;
    const c = focus ? (M ? 'i' : 'ac') : 'dd';
    const pre = [['› ', asking ? 'dd' : focus ? 'ac' : 'd']];
    const iw = W - 4 - len(pre);
    let body;
    if (asking) body = [[...pre, ['answer the question above to continue', 'dd']]];
    else if (!s.input) body = [[...pre, ...(focus ? [[' ', 'cur']] : []), [running ? 'enter queues a message · ctrl+enter steers this turn' : 'Ask anything · / commands · @ files · ! shell', 'd']]];
    else {
      const txt = s.input; const caret = Math.min(s.caret, txt.length);
      const lines = []; let i = 0;
      txt.split('\n').forEach((p) => { const chunks = p.length ? p.match(new RegExp('[\\s\\S]{1,' + Math.max(8, iw - 1) + '}', 'g')) : ['']; chunks.forEach((ch, ci) => { lines.push({ t: ch, start: i, last: ci === chunks.length - 1 }); i += ch.length; }); i += 1; });
      const ci = Math.max(0, lines.findIndex((l) => caret >= l.start && (caret < l.start + l.t.length || (caret === l.start + l.t.length && l.last))));
      const from = Math.max(0, Math.min(ci - 5, lines.length - 6));
      const mention = (t) => { const o = []; t.split(/(@\S+)/).forEach((x) => { if (x) o.push([x, /^@\S+/.test(x) ? 'ac' : 'i']); }); return o; };
      body = lines.slice(from, from + 6).map((l, j) => {
        const segs = from + j === 0 ? [...pre] : [sp(len(pre))];
        if (from + j === ci && focus) { const k = caret - l.start; segs.push(...mention(l.t.slice(0, k)), [l.t.slice(k, k + 1) || ' ', 'cur'], ...mention(l.t.slice(k + 1))); }
        else segs.push(...mention(l.t));
        return segs;
      });
    }
    const n = s.input.split('\n').length;
    return box(body, W, { k: focus && M ? 'h' : 'r', c: c, r: n > 1 ? [[n + ' lines', 'd']] : null });
  }
  footLines(W, M) {
    const T = window.TUI; const s = this.state;
    const asking = s.phase === 'ask'; const running = s.phase !== 'idle' && !asking;
    const hasThought = s.items.some((x) => x.k === 'fold');
    const sl = this.slashItems();
    const hints = s.ea ? 'y accept hunk|n reject hunk|a all|r none|j next|esc deny & stop'
      : s.q ? '1-3 pick|enter answer|esc stop'
      : s.plan ? 'a approve|e edit|r reject|esc stop'
      : asking ? 'y allow|a always|n deny|e explain|esc deny & stop'
      : s.ov ? (s.ov === 'help' || s.ov === 'context' ? 'esc close' : s.ov === 'theme' ? '↑↓ preview|enter keep|esc restore' : '↑↓ move|enter choose|esc close')
      : s.retry ? 'r retry now|esc stop'
      : running ? 'enter queue|ctrl+enter steer|esc stop' + (s.todo ? '|ctrl+t todos' : '') + (s.agents.length ? '|ctrl+a agents' : '') + (hasThought ? '|ctrl+o thinking' : '')
      : s.scroll ? 'pgdn newer|end follow|esc input'
      : this.mentionQ() != null ? '↑↓ move|tab insert|esc close'
      : sl && !sl.shell ? '↑↓ move|tab complete|enter run|esc clear'
      : s.input ? 'enter send|shift+enter newline|ctrl+c clear'
      : '? keys|/ commands|@ files|shift+tab mode|ctrl+k palette|esc esc rewind';
    const cost = s.turns.reduce((a, t) => a + t.cost, 0);
    return T.foot({ mode: s.mode, hints: hints, tok: s.tin + s.tout ? this.fmt(s.tin + s.tout) : null, cost: this.money(cost), model: s.model, ctx: s.ctx, arm: !!(s.armed && Date.now() - s.armed < 2000) }, W, M);
  }
  screen() {
    const T = window.TUI; if (!T) return [[['loading the renderer…', 'd']]];
    const s = this.state; const M = s.mono; const W = this.cols; const H = this.rowsN;
    if (s.quit) {
      const e = s.exit || { ms: 0, cost: 0, tok: 0, files: 0, turns: 0 };
      const R = (k, v, c) => T.fit([T.sp(2), [T.ps(k, 10), 'd'], [v, c || 'i']], W);
      const out = [[], T.fit([['orrery', 'b'], [' · payments-agent · session ended', 'd']], W), [], R('duration', this.secs(e.ms)), R('turns', String(e.turns)), R('tokens', this.fmt(e.tok)), R('cost', this.money(e.cost)), R('files', e.files + ' changed'), R('resume', 'orrery --resume 7f3a2c', 'b'), [], [T.sp(2), ['this is a demo · press enter to start again', 'dd']]];
      while (out.length < H) out.push([]);
      return out;
    }
    const below = [...this.panelLines(W, M), ...this.dockLines(W, M), ...this.transientLines(W, M), ...this.inputLines(W, M), ...this.footLines(W, M)];
    const cw = W - 1; const th = Math.max(4, H - below.length);
    const src = [];
    this.threadLines(cw, M).forEach((l) => { if (l && l.blk) { src.push(l); for (let i = 1; i < (l.blk.h || 1); i++) src.push({ skip: 1 }); return; } T.flow(l, cw).forEach((x) => src.push(x)); });
    const maxScroll = Math.max(0, src.length - th);
    const sc = Math.min(s.scroll, maxScroll);
    let view, trk = null;
    if (sc > 0) {
      const top = src.length - th - sc; view = src.slice(top, top + th - 1);
      view.push(T.center([['── ', 'ac'], ['↓ newer below', 'b ac'], [' · end ──', 'ac']], cw));
      const tl = Math.max(2, Math.round(th * th / src.length)); trk = [Math.round((top / Math.max(1, maxScroll)) * (th - tl)), tl];
    } else if (src.length > th) view = src.slice(src.length - th);
    else { view = src.slice(); while (view.length < th) view.push([]); }
    for (let k = 0; k < view.length && view[k] && view[k].skip; k++) view[k] = [];
    const rows = view.map((l, i) => { if (l && (l.blk || l.skip)) return l; const t = trk ? (i >= trk[0] && i < trk[0] + trk[1] ? ['┃', M ? 'i' : 'ac'] : ['│', 'dd']) : [' ', '']; return [...T.pad(T.hfit(l || [], cw), cw), t]; });
    return [...rows, ...below];
  }
  // every character outside the font's own range (box drawing, arrows, marks) is held to exactly one cell,
  // so a fallback glyph that is a hair wider than 1ch can never push a border off its column
  cells(t, c, out) {
    const BX = { '─': 'h', '━': 'h hv', '═': 'h hv', '┄': 'h ds', '│': 'v', '┃': 'v hv', '║': 'v hv', '┆': 'v ds', '╭': 'tl rd', '╮': 'tr rd', '╰': 'bl rd', '╯': 'br rd',
      '┌': 'tl', '┐': 'tr', '└': 'bl', '┘': 'br', '┏': 'tl hv', '┓': 'tr hv', '┗': 'bl hv', '┛': 'br hv', '╔': 'tl hv', '╗': 'tr hv', '╚': 'bl hv', '╝': 'br hv' };
    const re = /([\u2000-\uffff])\1*|[^\u2000-\uffff]+/g; let m;
    while ((m = re.exec(t))) {
      const x = m[0]; const n = [...x].length; const ch = m[1];
      if (!ch) out.push({ txt: true, px: false, t: x, c: c, st: '' });
      else if (BX[ch] && (n === 1 || BX[ch][0] === 'h')) out.push({ txt: true, px: false, t: x, c: (c ? c + ' ' : '') + 'bx ' + BX[ch], st: 'width: ' + n + 'ch' });
      else if (BX[ch]) for (let i = 0; i < n; i++) out.push({ txt: true, px: false, t: ch, c: (c ? c + ' ' : '') + 'bx ' + BX[ch], st: 'width: 1ch' });
      else out.push({ txt: true, px: false, t: x, c: (c ? c + ' ' : '') + (n > 1 ? 'cl run' : 'cl'), st: 'width: ' + n + 'ch' });
    }
  }
  segs(line, W) {
    const T = window.TUI; const SP = '·✢✳∗✻✽'; const tick = this.state.tick; const out = [];
    if (!T) return (line || []).filter(Array.isArray).map((g) => ({ txt: true, px: false, t: String(g[0]), c: g[1] || '', st: '' }));
    T.hfit(line, W).forEach((g, i) => {
      if (Array.isArray(g)) { if (g[0]) this.cells(String(g[0]), g[1] || '', out); return; }
      if (g.spin) { out.push({ txt: true, px: false, t: SP[(tick + i) % 6], c: g.spin + ' cl', st: 'width: 1ch' }); return; }
      if (g.px) { out.push({ txt: false, px: true, t: '', c: '', st: '' }); return; }
      out.push({ txt: true, px: false, t: ' '.repeat(g.w || 0), c: '', st: '' });
    });
    return out;
  }
  renderVals() {
    const s = this.state; const W = this.cols;
    let lines = [];
    try { lines = this.screen(); } catch (e) { lines = [[['render error: ' + e.message, 'er']]]; }
    const rows = [];
    lines.forEach((l) => {
      if (l && l.skip) return;
      if (l && l.blk) { const b = l.blk; const h = b.h || (l.lines || []).length; rows.push({ isLine: false, isBlk: true, bw: b.w + 'ch', bh: h * 16 + 'px', mark: Math.min(160, h * 20), lines: (l.lines || []).map((x) => ({ s: this.segs(x, W - b.w) })) }); return; }
      rows.push({ isLine: true, isBlk: false, s: this.segs(l || [], W) });
    });
    return {
      rows: rows, theme: s.theme, termCls: 'term' + (s.mono ? ' mono' : ''),
      rootH: this._fillH || '100vh', rootMinH: this._fillH ? '0px' : '420px',
      setTerm: (el) => this.setTerm(el),
      setMeasure: (el) => { if (el && el !== this.measureEl) { this.measureEl = el; setTimeout(() => this.measure(), 0); } },
      setKbd: (el) => { this.kbd = el; },
      refocus: (e) => { if (e && e.target && e.target.tagName !== 'TEXTAREA') e.preventDefault(); this.focus(); },
      onWheel: (e) => { const d = e.deltaY > 0 ? -3 : 3; this.setState({ scroll: Math.max(0, this.state.scroll + d) }); },
      input: s.input,
      onInput: (e) => { if (this.state.phase === 'ask' || this.state.quit) return; const v = e.target.value; this.setState({ input: v, caret: e.target.selectionStart == null ? v.length : e.target.selectionStart, slashSel: 0, hIdx: -1 }); },
      onCaret: (e) => { const c = e.target.selectionStart; if (c != null && c !== this.state.caret) this.setState({ caret: c }); },
      onKey: (e) => this.onKey(e)
    };
  }
}

const template = `

<div class="{{termCls}}" data-theme="{{theme}}" data-fill-root="harness" ref="{{setTerm}}" onMouseDown="{{refocus}}" onWheel="{{onWheel}}" style="width: 100%; height: {{rootH}}; min-height: {{rootMinH}}" role="application" aria-label="Orrery harness, a demo terminal. Type a request and press enter.">
  <span class="measure" ref="{{setMeasure}}" aria-hidden="true">MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM</span>
  <textarea class="kbd" ref="{{setKbd}}" aria-label="Terminal input" value="{{input}}" onChange="{{onInput}}" onKeyDown="{{onKey}}" onSelect="{{onCaret}}" onKeyUp="{{onCaret}}" autoComplete="off" spellCheck="false"></textarea>
  <div class="grid">
    <sc-for list="{{rows}}" as="r" hint-placeholder-count="30">
      <sc-if value="{{r.isLine}}" hint-placeholder-val="{{ true }}"><div class="ln"><sc-for list="{{r.s}}" as="g" hint-placeholder-count="4"><sc-if value="{{g.txt}}" hint-placeholder-val="{{ true }}"><span class="{{g.c}}" style="{{g.st}}">{{g.t}}</span></sc-if><sc-if value="{{g.px}}" hint-placeholder-val="{{ false }}"><span class="px"><ds-logo size="16"></ds-logo></span></sc-if></sc-for></div></sc-if>
      <sc-if value="{{r.isBlk}}" hint-placeholder-val="{{ false }}"><div class="lnb"><div class="mk" style="flex: none; width: {{r.bw}}; height: {{r.bh}}"><ds-logo type="pixel" grid="40" size="{{r.mark}}" style="margin:-16px"></ds-logo></div><div style="min-width: 0; flex: 1"><sc-for list="{{r.lines}}" as="l" hint-placeholder-count="8"><div class="ln"><sc-for list="{{l.s}}" as="g" hint-placeholder-count="3"><span class="{{g.c}}" style="{{g.st}}">{{g.t}}</span></sc-for></div></sc-for></div></div></sc-if>
    </sc-for>
  </div>
</div>
`;

ds.define('hx-prototype', proto.element({
  template,
  Logic: Component,
  props: {},
  css: ['shared/components/prototype.css'],
}));
});
