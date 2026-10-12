class Component extends DCLogic {
  // ---------- state ----------
  base() {
    const s = this.props.start || 'machines';
    const b = {
      view: 'machines', sel: null, sid: 'api-refactor', consent: 'pending', run: -1, consent2: 'pending', pushed: false,
      open: {}, sent: {}, draft: '', palette: false, query: '', newOpen: false,
      newRepo: 'kouji-dev/orrery', newWhere: 'narut-desktop', newAgent: 'main', newPrompt: '', created: [],
      tab: 'extensions', extMachine: 'cloud-orrery-1', ext: { git: true, 'web-search': false, agents: true, 'client-ink': false },
      saved: { git: true, 'web-search': false, agents: true, 'client-ink': false },
      perms: { shell: 'ask', network: 'ask', commit: 'allow', push: 'ask' },
      provEdit: '', provKey: '', provSaved: { anthropic: 'cloud', gemini: 'cloud', openai: '', ollama: 'machine' },
      code: 'KQ7M-4TXP', pair: 'idle', size: 'cx22', region: 'fsn1', instName: 'cloud-orrery-2', prov: -1,
      toast: '', notif: { needs: true, done: true, failed: true, digest: false },
    };
    const m = {
      machine: { sel: 'cloud-orrery-1' },
      session: { view: 'session' },
      details: { view: 'session', open: { reason: true, tools: true, edits: true } },
      pushconsent: { view: 'session', consent: 'allowed', run: 2 },
      answered: { view: 'session', consent: 'allowed', run: 2, consent2: 'allowed', pushed: true },
      extensions: { view: 'extensions', ext: { git: true, 'web-search': true, agents: true, 'client-ink': false } },
      agents: { view: 'extensions', tab: 'agents' },
      providers: { view: 'extensions', tab: 'providers', provEdit: 'openai' },
      permissions: { view: 'extensions', tab: 'permissions' },
      add: { view: 'add' },
      provisioning: { view: 'add', prov: 2 },
      settings: { view: 'settings' },
      palette: { palette: true, query: 'orrery' },
      newsession: { newOpen: true, newPrompt: 'Add rate limiting to the public API routes.' },
    }[s] || {};
    return Object.assign(b, m);
  }
  via() { return 'from the web'; }
  st() { return Object.assign(this.base(), this.state || {}); }
  set(p) { this.setState(Object.assign({}, this.st(), p)); }
  componentWillUnmount() { (this.timers || []).forEach(clearTimeout); }
  later(ms, fn) { if (this.props.still) return; this.timers = this.timers || []; this.timers.push(setTimeout(fn, ms)); }
  flash(t) { this.set({ toast: t }); this.later(2600, () => this.set({ toast: '' })); }

  // <shared>
  sizes() {
    return [
      { id: 'cx22', label: 'Small', spec: '2 vCPU · 4 GB · 40 GB', vps: '€4.35', fee: '€4.00', price: '$9/mo', fits: 'up to 2 agents at once' },
      { id: 'cx32', label: 'Medium', spec: '4 vCPU · 8 GB · 80 GB', vps: '€8.09', fee: '€6.00', price: '$15/mo', fits: 'up to 5 agents at once' },
      { id: 'cx42', label: 'Large', spec: '8 vCPU · 16 GB · 160 GB', vps: '€16.19', fee: '€9.00', price: '$27/mo', fits: 'up to 10 agents at once' },
    ];
  }
  machines(st) {
    const list = [
      { id: 'narut-desktop', kind: 'computer', os: 'Windows 11', where: 'your PC', presence: 'online', sessions: 2, providers: 'anthropic · gemini', repos: ['kouji-dev/orrery', 'kouji-dev/kouji-ui'], up: '5d 2h', latency: '18 ms', node: '0.25.0', size: '16 cores · 64 GB', price: '', priceDetail: 'yours' },
      { id: 'cloud-orrery-1', kind: 'instance', os: 'Ubuntu 24.04', where: 'Hetzner · fsn1', presence: st.consent === 'pending' || (st.run >= 2 && st.consent2 === 'pending' && st.consent !== 'denied') ? 'needs' : 'online', sessions: 1, providers: 'anthropic · gemini (synced)', repos: ['kouji-dev/orrery'], up: '3h 12m', latency: '41 ms', node: '0.25.0', size: 'Small · 2 vCPU · 4 GB', price: '$9/mo', priceDetail: 'Hetzner CX22 €4.35 + service €4.00' },
      { id: 'build-box', kind: 'computer', os: 'macOS 15', where: 'office', presence: 'offline', sessions: 0, providers: 'ollama', repos: ['kouji-dev/orrery'], up: 'last seen 2h ago', latency: '—', node: '0.24.9', size: 'M2 · 16 GB', price: '', priceDetail: 'yours' },
    ];
    if (st.pair === 'done') list.push({ id: 'studio-pc', kind: 'computer', os: 'Windows 11', where: 'just paired', presence: 'online', sessions: 0, providers: 'none yet', repos: [], up: '1m', latency: '22 ms', node: '0.25.0', size: '8 cores · 32 GB', price: '', priceDetail: 'yours' });
    if (st.prov >= 4) { const z = this.sizes().find((x) => x.id === st.size) || this.sizes()[0]; list.push({ id: st.instName || 'cloud-orrery-2', kind: 'instance', os: 'Ubuntu 24.04', where: 'Hetzner · ' + st.region, presence: 'online', sessions: 0, providers: 'anthropic · gemini (synced)', repos: [], up: '1m', latency: '39 ms', node: '0.25.0', size: z.label + ' · ' + z.spec.split(' · ').slice(0, 2).join(' · '), price: z.price, priceDetail: 'Hetzner ' + z.id.toUpperCase() + ' ' + z.vps + ' + service ' + z.fee }); }
    return list;
  }
  hue(p) { return { online: '#3fb6c4', running: '#3fb6c4', needs: '#d9a441', waiting: '#d9a441', done: '#57c98a', failed: '#e06c7a', offline: 'transparent', idle: 'transparent' }[p] || '#8a8b8c'; }
  dotOf(p) {
    const off = p === 'offline' || p === 'idle';
    return { hue: this.hue(p), ring: off ? '#68696b' : 'transparent', halo: off ? '0' : '.22', anim: p === 'needs' || p === 'waiting' ? 'pulse 1.1s ease-in-out infinite' : 'none' };
  }
  apiState(st) {
    if (st.consent === 'pending') return 'waiting';
    if (st.consent === 'denied') return 'done';
    if (st.run < 2) return 'running';
    if (st.consent2 === 'pending') return 'waiting';
    return 'done';
  }
  sessions(st) {
    const api = this.apiState(st);
    const list = [
      { id: 'api-refactor', repo: 'kouji-dev/orrery', branch: 'agent/api-refactor', machine: 'cloud-orrery-1', agent: 'main', model: 'claude · sonnet-4.6', state: api, label: { waiting: 'waiting for you', running: 'running', done: 'done' }[api], where: 'ADE · phone', last: api === 'waiting' ? '40s' : 'now', tokens: '128k', cost: '$0.42', ctx: 38 },
      { id: 'docs-platform', repo: 'kouji-dev/orrery', branch: 'agent/docs-platform', machine: 'narut-desktop', agent: 'main', model: 'claude · sonnet-4.6', state: 'running', label: 'running', where: 'TUI', last: 'now', tokens: '64k', cost: '$0.18', ctx: 21 },
      { id: 'kouji-ui-tabs', repo: 'kouji-dev/kouji-ui', branch: 'agent/tabs-a11y', machine: 'narut-desktop', agent: 'reviewer', model: 'gemini · 2.5-pro', state: 'done', label: 'done', where: '—', last: '18m', tokens: '212k', cost: '$0.61', ctx: 54 },
    ];
    st.created.forEach((c) => list.unshift({ id: c.id, repo: c.repo, branch: 'agent/' + c.id, machine: c.machine, agent: c.agent, model: 'claude · sonnet-4.6', state: 'running', label: 'running', where: 'web', last: 'now', tokens: '2k', cost: '$0.01', ctx: 3 }));
    return list;
  }
  P(text, code) { return { text: text, isCode: !!code, notCode: !code }; }
  consentItem(st, which) {
    const self = this;
    const after = (c) => {
      if (which === 'run') {
        self.set({ consent: c, run: c === 'denied' ? -1 : 0 });
        self.flash(c === 'denied' ? 'Denied · the agent was told' : 'Allowed · the ADE and phone prompts closed');
        if (c !== 'denied') { self.later(1800, () => self.set({ run: 1 })); self.later(3800, () => self.set({ run: 2 })); }
      } else {
        self.set({ consent2: c, pushed: c !== 'denied' });
        self.flash(c === 'denied' ? 'Not pushed · the branch stays on the instance' : 'Pushed agent/api-refactor · PR #142 opened');
      }
    };
    return which === 'run'
      ? { kind: 'consent', title: 'api-refactor wants to run now', cmd: '$ pnpm add -D supertest && pnpm install', detail: 'cwd /work/orrery · network registry.npmjs.org · writes node_modules, pnpm-lock.yaml', key: 'permissions.shell = "ask"', alwaysLabel: 'Always in this repo', allow: () => after('allowed'), always: () => after('always'), deny: () => after('denied') }
      : { kind: 'consent', title: 'api-refactor wants to push', cmd: '$ git push -u origin agent/api-refactor && gh pr create', detail: '4 files · +214 −97 · opens a pull request against main', key: 'permissions.push = "ask"', alwaysLabel: 'Always for agent branches', allow: () => after('allowed'), always: () => after('always'), deny: () => after('denied') };
  }
  items(st, sid) {
    const P = this.P.bind(this);
    const o = st.open;
    const t = (id) => () => this.set({ open: Object.assign({}, this.st().open, { [id]: !this.st().open[id] }) });
    let it = [];
    if (sid === 'api-refactor') {
      it = [
        { kind: 'meta', text: '── session · api-refactor · kouji-dev/orrery · cloud-orrery-1 · agent/api-refactor · claude · sonnet-4.6 ──' },
        { kind: 'user', time: '−12m', via: 'from the web', parts: [P('Split the routes in '), P('api/routes.rs', 1), P(' by resource and add tests for each one.')] },
        { kind: 'event', text: 'container started · orrery-universal:2026.10 · env from lockfiles: node 22 · pnpm · rust stable · cached (restored in 6s)' },
        { kind: 'event', text: 'worktree mounted → /work/orrery (agent/api-refactor)' },
        { kind: 'reason', label: 'Thought for 9s', open: !!o.reason, toggle: t('reason'), text: 'routes.rs mixes users, sessions and billing handlers in 412 lines. Splitting by resource keeps each module under 150 lines, and the tests can share one app fixture.' },
        { kind: 'asst', time: '−12m', parts: [P('I’ll move each resource into '), P('api/routes/', 1), P(' with its own router, keep '), P('routes.rs', 1), P(' as the composition root, and add one test file per resource.')] },
        { kind: 'tools', title: 'Explored 3 files', meta: '1.9k tok', open: !!o.tools, toggle: t('tools'), rows: [
          { glyph: '✓', gc: '#57c98a', anim: 'none', label: 'read', cmd: 'api/routes.rs', meta: '412 lines' },
          { glyph: '✓', gc: '#57c98a', anim: 'none', label: 'grep', cmd: 'Router::new() api/', meta: '7 matches' },
          { glyph: '✓', gc: '#57c98a', anim: 'none', label: 'read', cmd: 'api/main.rs', meta: '88 lines' },
        ] },
        { kind: 'edits', title: 'edited 4 files', add: '+214', del: '−97', open: !!o.edits, toggle: t('edits'), files: [
          { name: 'api/routes/users.rs', add: '+88', del: '' }, { name: 'api/routes/sessions.rs', add: '+71', del: '' },
          { name: 'api/routes/billing.rs', add: '+43', del: '' }, { name: 'api/routes.rs', add: '+12', del: '−97' },
        ], diff: [
          { n: '12', s: ' ', text: 'pub fn router(state: AppState) -> Router {', c: '#b0b1b3', bg: 'transparent' },
          { n: '13', s: '-', text: '    Router::new().route("/users", get(list_users)).route("/users/:id", get(get_user))', c: '#ef8a95', bg: 'rgba(224,108,122,.10)' },
          { n: '14', s: '-', text: '        .route("/sessions", post(create_session)) // … 94 more lines', c: '#ef8a95', bg: 'rgba(224,108,122,.10)' },
          { n: '13', s: '+', text: '    Router::new()', c: '#7fd7a5', bg: 'rgba(87,201,138,.10)' },
          { n: '14', s: '+', text: '        .nest("/users", users::router())', c: '#7fd7a5', bg: 'rgba(87,201,138,.10)' },
          { n: '15', s: '+', text: '        .nest("/sessions", sessions::router())', c: '#7fd7a5', bg: 'rgba(87,201,138,.10)' },
          { n: '16', s: '+', text: '        .nest("/billing", billing::router())', c: '#7fd7a5', bg: 'rgba(87,201,138,.10)' },
          { n: '17', s: ' ', text: '        .with_state(state)', c: '#b0b1b3', bg: 'transparent' },
        ] },
        { kind: 'asst', time: '−2m', parts: [P('Routes are split. The new tests use '), P('supertest', 1), P(', so I need to install dependencies before I can run them.')] },
      ];
      if (st.consent === 'pending') it.push(this.consentItem(st, 'run'));
      else {
        const who = { allowed: 'Allowed once', always: 'Always allowed in this repo', denied: 'Denied' }[st.consent];
        it.push({ kind: 'event', text: who + ' · by you on the web · first answer wins', color: st.consent === 'denied' ? '#e06c7a' : '#57c98a' });
        if (st.consent === 'denied') {
          it.push({ kind: 'asst', time: 'now', parts: [P('Understood, nothing installed. The tests are written but not run; you can run '), P('pnpm install && pnpm vitest run api/', 1), P(' yourself.')] });
        } else {
          const r0 = st.run >= 1, r1 = st.run >= 2;
          it.push({ kind: 'tools', title: r1 ? 'Ran 2 commands' : 'Running commands', meta: r1 ? '2.4k tok' : '', open: true, toggle: t('run'), rows: [
            { glyph: r0 ? '✓' : '●', gc: r0 ? '#57c98a' : '#3fb6c4', anim: r0 ? 'none' : 'pulse 1.4s ease-in-out infinite', label: 'deps', cmd: 'pnpm install', meta: r0 ? '412 packages · 6.1s' : 'running' },
            { glyph: r1 ? '✓' : (r0 ? '●' : '○'), gc: r1 ? '#57c98a' : (r0 ? '#3fb6c4' : '#68696b'), anim: r0 && !r1 ? 'pulse 1.4s ease-in-out infinite' : 'none', label: 'test', cmd: 'pnpm vitest run api/', meta: r1 ? '18/18 passing' : (r0 ? 'running' : 'queued') },
          ] });
          if (!r1) it.push({ kind: 'working', text: r0 ? 'running tests' : 'installing dependencies' });
          else {
            it.push({ kind: 'tools', title: 'Committed', meta: 'permissions.commit = "allow"', open: true, toggle: t('commit'), rows: [{ glyph: '✓', gc: '#57c98a', anim: 'none', label: 'git', cmd: 'commit -m "api: split routes by resource, add tests"', meta: 'a3f91c2' }] });
            it.push({ kind: 'asst', time: 'now', parts: [P('All 18 tests pass and the change is committed on '), P('agent/api-refactor', 1), P('. Pushing needs your OK.')] });
            if (st.consent2 === 'pending') it.push(this.consentItem(st, 'push'));
            else if (st.pushed) {
              it.push({ kind: 'event', text: (st.consent2 === 'always' ? 'Always allowed for agent branches' : 'Allowed once') + ' · pushed agent/api-refactor · PR #142 opened', color: '#57c98a' });
              it.push({ kind: 'asst', time: 'now', parts: [P('Pushed. Pull request '), P('#142', 1), P(' is open against main; the live diff above is what it contains.')] });
            } else it.push({ kind: 'event', text: 'Push denied · the branch stays on cloud-orrery-1', color: '#e06c7a' });
          }
        }
      }
    } else if (sid === 'docs-platform') {
      it = [
        { kind: 'meta', text: '── session · docs-platform · kouji-dev/orrery · narut-desktop · main · claude · sonnet-4.6 ──' },
        { kind: 'user', time: '−9m', via: 'from the TUI', parts: [P('Write the platform plans, one per part, in '), P('docs/plans/', 1), P('.')] },
        { kind: 'asst', time: '−8m', parts: [P('Six parts: node, relay, Cloud, TUI, ADE and phone. Each plan gets Target, Today, New, Work, Depends on and Done when.')] },
        { kind: 'tools', title: 'Wrote 2 files', meta: '3.1k tok', open: true, toggle: t('d1'), rows: [
          { glyph: '✓', gc: '#57c98a', anim: 'none', label: 'write', cmd: 'docs/plans/01-node.md', meta: '64 lines' },
          { glyph: '✓', gc: '#57c98a', anim: 'none', label: 'write', cmd: 'docs/plans/02-relay.md', meta: '41 lines' },
          { glyph: '●', gc: '#3fb6c4', anim: 'pulse 1.4s ease-in-out infinite', label: 'write', cmd: 'docs/plans/03-cloud.md', meta: 'writing' },
        ] },
        { kind: 'working', text: 'writing docs/plans/03-cloud.md' },
      ];
    } else if (sid === 'kouji-ui-tabs') {
      it = [
        { kind: 'meta', text: '── session · kouji-ui-tabs · kouji-dev/kouji-ui · narut-desktop · reviewer · gemini · 2.5-pro ──' },
        { kind: 'user', time: '−31m', via: 'from the ADE', parts: [P('Review the tabs component for keyboard support.')] },
        { kind: 'asst', time: '−18m', parts: [P('Arrow keys, Home and End work. Two gaps: '), P('Delete', 1), P(' on a closable tab does nothing, and focus is lost when the active tab closes. I left 2 review comments.')] },
        { kind: 'event', text: 'finished · 212k tok · $0.61', color: '#57c98a' },
      ];
    } else {
      const c = st.created.find((x) => x.id === sid) || { prompt: '' };
      const cloud = (c.machine || '').indexOf('cloud') === 0;
      it = [
        { kind: 'meta', text: '── session · ' + sid + ' · ' + (c.repo || '') + ' · ' + (c.machine || '') + ' · ' + (c.agent || '') + ' ──' },
        { kind: 'user', time: 'now', via: this.via(), parts: [P(c.prompt || 'New session')] },
        { kind: 'event', text: cloud ? 'container started · orrery-universal:2026.10 · env from lockfiles: node 22 · pnpm · rust stable · cached' : 'worktree mounted on ' + c.machine },
        { kind: 'working', text: 'reading the repository' },
      ];
    }
    (st.sent[sid] || []).forEach((m, i, a) => {
      it.push({ kind: 'user', time: 'now', via: this.via(), parts: [P(m)] });
      if (i === a.length - 1) it.push({ kind: 'working', text: 'thinking' });
    });
    return it.map((x, i) => Object.assign({ key: i, isMeta: x.kind === 'meta', isUser: x.kind === 'user', isAsst: x.kind === 'asst', isReason: x.kind === 'reason', isTools: x.kind === 'tools', isEdits: x.kind === 'edits', isEvent: x.kind === 'event', isConsent: x.kind === 'consent', isWorking: x.kind === 'working', color: '#8a8b8c', chev: x.open ? '▾' : '▸' }, x));
  }
  // </shared>

  // ---------- render ----------
  renderVals() {
    const st = this.st();
    const go = (view, extra) => () => this.set(Object.assign({ view: view, palette: false, newOpen: false }, extra || {}));
    const machines = this.machines(st);
    const sessions = this.sessions(st);
    const needs = sessions.filter((s) => s.state === 'waiting').length;
    const nav = (id, active) => ({ bg: active ? '#232427' : 'transparent', border: active ? '#444548' : 'transparent', color: active ? '#dee0e2' : '#b0b1b3', weight: active ? '600' : '400', ind: active ? 'block' : 'none', icon: active ? '#c39afc' : 'currentColor' });
    const isMachines = st.view === 'machines', isSession = st.view === 'session', isExt = st.view === 'extensions', isAdd = st.view === 'add', isSettings = st.view === 'settings';
    const sess = sessions.find((s) => s.id === st.sid) || sessions[0];
    const send = () => {
      const s = this.st(); const v = (s.draft || '').trim(); if (!v) return;
      const sent = Object.assign({}, s.sent); sent[s.sid] = (sent[s.sid] || []).concat([v]);
      this.set({ sent: sent, draft: '' });
    };
    const sel = machines.find((m) => m.id === st.sel);
    const machineView = (m) => Object.assign({}, m, this.dotOf(m.presence), {
      isInstance: m.kind === 'instance', isComputer: m.kind === 'computer', isOffline: m.presence === 'offline', notOffline: m.presence !== 'offline',
      repoList: m.repos.join(', ') || '—',
      state: { online: 'online', needs: 'needs you', offline: 'offline' }[m.presence], stateColor: { online: '#3fb6c4', needs: '#d9a441', offline: '#68696b' }[m.presence],
      nameColor: m.presence === 'offline' ? '#b0b1b3' : '#dee0e2',
      cardBorder: st.sel === m.id ? '#a855f7' : '#353739', cardShadow: st.sel === m.id ? '0 0 0 3px rgba(168,85,247,.16)' : 'none',
      select: () => this.set({ view: 'machines', sel: this.st().sel === m.id ? null : m.id }),
      newHere: () => this.set({ newOpen: true, newWhere: m.id, newRepo: m.repos[0] || 'kouji-dev/orrery' }),
      configure: () => this.set({ view: 'extensions', extMachine: m.id, tab: 'extensions' }),
      hasCount: m.sessions > 0, count: String(m.sessions),
    });
    const sessionView = (s) => Object.assign({}, s, this.dotOf(s.state), {
      stateColor: this.hue(s.state) === 'transparent' ? '#8a8b8c' : this.hue(s.state),
      open: () => this.set({ view: 'session', sid: s.id, sel: null }),
      bg: isSession && st.sid === s.id ? '#232427' : 'transparent', border: isSession && st.sid === s.id ? '#444548' : 'transparent',
      anim: s.state === 'running' ? 'pulse 1.4s ease-in-out infinite' : (s.state === 'waiting' ? 'pulse 1.1s ease-in-out infinite' : 'none'),
      onInstance: machines.some((m) => m.id === s.machine && m.kind === 'instance'),
    });
    const repos = []; sessions.forEach((s) => { let g = repos.find((r) => r.repo === s.repo); if (!g) { g = { repo: s.repo, short: s.repo.split('/')[1], sessions: [] }; repos.push(g); } g.sessions.push(sessionView(s)); });
    // extensions
    const extDefs = [
      { id: 'git', ver: '1.4.0', desc: 'Status, diff and commit tools for the agent.' },
      { id: 'web-search', ver: '0.3.1', desc: 'Lets agents search the web. Needs network.' },
      { id: 'agents', ver: 'built in', desc: 'Sub-agents, briefs and the agent tree.' },
      { id: 'client-ink', ver: '0.9.0', desc: 'Ink terminal client. Only used when this machine runs a TUI.' },
    ];
    const exts = extDefs.map((e) => {
      const on = !!st.ext[e.id]; const changed = on !== !!st.saved[e.id];
      return Object.assign({}, e, { on: on, changed: changed, key: '[extensions.' + e.id + '] enabled = ' + on, rowBg: changed ? 'rgba(168,85,247,.12)' : 'transparent', tg: on ? '#b082f7' : '#444548', knob: on ? '15px' : '0px', label: on ? 'on' : 'off', labelColor: on ? '#57c98a' : '#8a8b8c',
        toggle: () => { const x = Object.assign({}, this.st().ext); x[e.id] = !x[e.id]; this.set({ ext: x }); } });
    });
    const pending = exts.filter((e) => e.changed);
    const diff = [];
    pending.forEach((e) => { diff.push({ text: ' [extensions.' + e.id + ']', c: '#68696b', bg: 'transparent' }); diff.push({ text: '-enabled = ' + !e.on, c: '#ef8a95', bg: 'rgba(224,108,122,.10)' }); diff.push({ text: '+enabled = ' + e.on, c: '#7fd7a5', bg: 'rgba(87,201,138,.10)' }); });
    const tabs = ['extensions', 'agents', 'providers', 'permissions'].map((id) => ({ id: id, label: id[0].toUpperCase() + id.slice(1), color: st.tab === id ? '#dee0e2' : '#8a8b8c', bar: st.tab === id ? 'block' : 'none', pick: () => this.set({ tab: id }) }));
    // providers: where each key is set
    const provDefs = [
      { id: 'anthropic', name: 'Anthropic', models: 'claude-sonnet-4.6 · claude-opus-4.6', auth: 'API key', key: 'apiKey' },
      { id: 'gemini', name: 'Gemini', models: 'gemini-2.5-pro · 2.5-flash', auth: 'OAuth', key: 'auth = "oauth"' },
      { id: 'openai', name: 'OpenAI', models: 'gpt-5.1 · gpt-5.1-codex', auth: 'API key', key: 'apiKey' },
      { id: 'ollama', name: 'Ollama', models: 'qwen3 · local', auth: 'URL', key: 'baseUrl' },
    ];
    const synced = machines.filter((m) => m.presence !== 'offline').map((m) => m.id);
    const providers = provDefs.map((p) => {
      const where = st.provSaved[p.id];
      const status = where === 'cloud' ? 'set in Orrery Cloud · synced to ' + synced.length + ' machines' : (where === 'machine' ? 'set on ' + st.extMachine + ' only' : 'not configured');
      return Object.assign({}, p, { where: where, status: status, hue: where ? '#57c98a' : '#68696b', isSet: !!where, notSet: !where,
        keyLine: '[providers.' + p.id + '] ' + (p.auth === 'API key' ? 'apiKey = "$' + p.id.toUpperCase() + '_API_KEY"' : p.key), editing: st.provEdit === p.id,
        edit: () => this.set({ provEdit: this.st().provEdit === p.id ? '' : p.id, provKey: '' }),
        remove: () => { const x = Object.assign({}, this.st().provSaved); x[p.id] = ''; this.set({ provSaved: x, provEdit: '' }); this.flash(p.name + ' removed from every machine'); },
      });
    });
    const editing = providers.find((p) => p.editing);
    const saveProvider = (where) => () => { const s = this.st(); if (!s.provEdit) return; const x = Object.assign({}, s.provSaved); x[s.provEdit] = where; this.set({ provSaved: x, provEdit: '', provKey: '' }); this.flash(where === 'cloud' ? 'Saved · synced to ' + synced.join(', ') : 'Saved on ' + s.extMachine + ' only'); };
    const permDefs = [
      { id: 'shell', label: 'Run shell commands', key: 'permissions.shell' },
      { id: 'network', label: 'Network access from a session', key: 'permissions.network' },
      { id: 'commit', label: 'Commit on the agent’s branch', key: 'permissions.commit' },
      { id: 'push', label: 'Push and open pull requests', key: 'permissions.push' },
    ];
    const perms = permDefs.map((p) => Object.assign({}, p, { value: st.perms[p.id], opts: ['ask', 'allow', 'deny'].map((v) => ({ label: v, bg: st.perms[p.id] === v ? '#232427' : 'transparent', shadow: st.perms[p.id] === v ? '0 0 0 1px #444548' : 'none', color: st.perms[p.id] === v ? '#dee0e2' : '#8a8b8c', pick: () => { const x = Object.assign({}, this.st().perms); x[p.id] = v; this.set({ perms: x }); this.flash(p.key + ' = "' + v + '" saved to ' + this.st().extMachine); } })) }));
    // instance sizes + provisioning
    const sizes = this.sizes().map((z) => Object.assign({}, z, { selected: st.size === z.id, border: st.size === z.id ? '#a855f7' : '#353739', shadow: st.size === z.id ? '0 0 0 3px rgba(168,85,247,.16)' : 'none', pick: () => this.set({ size: z.id }) }));
    const chosen = sizes.find((z) => z.selected) || sizes[0];
    const provSteps = ['Create the VPS at Hetzner ' + st.region, 'Install orrery 0.25.0 and Docker', 'Pull orrery-universal:2026.10', 'Join the relay and sync your providers', 'Ready'].map((l, i) => ({ label: l, glyph: st.prov > i || st.prov >= 4 ? '✓' : (st.prov === i ? '●' : '○'), gc: st.prov > i || st.prov >= 4 ? '#57c98a' : (st.prov === i ? '#3fb6c4' : '#68696b'), color: st.prov >= i ? '#dee0e2' : '#8a8b8c', anim: st.prov === i && st.prov < 4 ? 'pulse 1.4s ease-in-out infinite' : 'none' }));
    // palette
    const q = (st.query || '').toLowerCase();
    const pal = [].concat(
      machines.map((m) => ({ group: m.kind === 'instance' ? 'Instance' : 'Computer', label: m.id, sub: m.os + ' · ' + m.where, go: () => this.set({ view: 'machines', sel: m.id, palette: false }) })),
      sessions.map((s) => ({ group: 'Session', label: s.id, sub: s.repo + ' · ' + s.label, go: () => this.set({ view: 'session', sid: s.id, palette: false }) })),
      [{ group: 'Command', label: 'New session…', sub: 'Ctrl N', go: () => this.set({ palette: false, newOpen: true }) }, { group: 'Command', label: 'Create an instance', sub: 'Machines', go: go('add') }, { group: 'Command', label: 'Connect a computer', sub: 'Machines', go: go('add') }]
    ).filter((x) => !q || (x.group + ' ' + x.label + ' ' + x.sub).toLowerCase().indexOf(q) >= 0).slice(0, 8).map((x, i) => Object.assign(x, { bg: i === 0 ? '#232427' : 'transparent', bar: i === 0 ? '#a855f7' : 'transparent' }));
    const crumbs = { machines: ['Machines', sel ? sel.id : ''], session: [sess.repo.split('/')[1], st.sid], extensions: ['Extensions & agents', st.extMachine], add: ['Machines', 'Add a machine'], settings: ['Settings', ''] }[st.view];
    const its = this.items(st, sess.id);
    const done = st.consent !== 'pending' && st.consent !== 'denied' && st.run >= 2;
    const todos = [['Split users routes', true], ['Split sessions routes', true], ['Split billing routes', true], ['Add tests per resource', true], ['Run the test suite', done], ['Commit and push', st.pushed]].map((x) => ({ label: x[0], glyph: x[1] ? '✓' : '○', gc: x[1] ? '#57c98a' : '#68696b', color: x[1] ? '#b0b1b3' : '#dee0e2' }));
    const nDone = todos.filter((x) => x.glyph === '✓').length;
    const working = its.some((x) => x.isWorking);
    const instances = machines.filter((m) => m.kind === 'instance');
    const monthly = instances.reduce((n, m) => n + (parseInt(m.price.replace(/\D/g, ''), 10) || 0), 0);
    // new session: where can this repo run
    const repoChoices = ['kouji-dev/orrery', 'kouji-dev/kouji-ui', 'kouji-dev/landing'];
    const whereChoices = machines.filter((m) => m.presence !== 'offline').map((m) => ({ id: m.id, label: m.id, sub: m.kind === 'instance' ? 'instance · ' + m.size.split(' · ')[0] + ' · ' + m.price : m.os + ' · ' + m.where, hasRepo: m.repos.indexOf(st.newRepo) >= 0, isInstance: m.kind === 'instance', selected: st.newWhere === m.id, border: st.newWhere === m.id ? '#a855f7' : '#353739', bg: st.newWhere === m.id ? 'rgba(168,85,247,.12)' : 'transparent', pick: () => this.set({ newWhere: m.id }), note: m.repos.indexOf(st.newRepo) >= 0 ? 'repo already there' : 'will clone it' }));
    const newIsCloud = (machines.find((m) => m.id === st.newWhere) || {}).kind === 'instance';
    return {
      isMachines, isSession, isExt, isAdd, isSettings,
      crumbA: crumbs[0], crumbB: crumbs[1], hasCrumbB: !!crumbs[1], crumbColor: crumbs[1] ? '#8a8b8c' : '#dee0e2',
      navMachines: nav('m', isMachines || isAdd), navSessions: nav('s', isSession), navExt: nav('e', isExt), navSettings: nav('x', isSettings),
      goMachines: go('machines', { sel: null }), goSessions: go('session'), goExt: go('extensions'), goSettings: go('settings'), goAdd: go('add'),
      machinesSide: machines.map(machineView), repos: repos,
      hasNeeds: needs > 0, needsLabel: 'Needs you · ' + needs, openNeeds: () => this.set({ view: 'session', sid: 'api-refactor', palette: false }),
      needsText: st.consent === 'pending' ? 'wants to run pnpm add -D supertest' : 'wants to push agent/api-refactor and open a PR',
      hasToast: !!st.toast, toast: st.toast,
      online: machines.filter((m) => m.presence !== 'offline').length + ' of ' + machines.length + ' machines online',
      instancesLabel: instances.length + (instances.length === 1 ? ' instance' : ' instances') + ' · $' + monthly + '/mo',
      // machines view
      cards: machines.map(machineView), table: sessions.map(sessionView), sessionCount: String(sessions.length),
      hasSel: !!sel, sel: sel ? machineView(sel) : {}, selSessions: sel ? sessions.filter((s) => s.machine === sel.id).map(sessionView) : [], selEmpty: !!sel && !sessions.some((s) => s.machine === sel.id),
      closeSel: () => this.set({ sel: null }), stopMachine: () => this.flash((this.st().sel || '') + ' powering off · its disk and sessions are kept; billing continues until destroyed'), restartNode: () => this.flash('Restarting orrery node on ' + this.st().sel),
      // session view
      s: sessionView(sess), items: its, working: working, notWorking: !working, todos: todos, todoLabel: nDone + ' of ' + todos.length, todoW: Math.round((nDone / todos.length) * 100) + '%',
      ctxW: sess.ctx + '%', ctxLabel: sess.ctx + '%', liveLabel: st.pushed ? 'pushed · PR #142' : 'streaming from ' + sess.machine,
      draft: st.draft, onDraft: (e) => this.set({ draft: e.target.value }), onKey: (e) => { if (e.key === 'Enter') send(); }, send: send,
      stop: () => this.flash('Stopped · the turn ended, the session stays'),
      // extensions view
      tabs: tabs, tabExt: st.tab === 'extensions', tabAgents: st.tab === 'agents', tabProv: st.tab === 'providers', tabPerm: st.tab === 'permissions',
      extMachine: st.extMachine, pickMachine: (e) => this.set({ extMachine: e.target.value }),
      exts: exts, hasPending: pending.length > 0, noPending: pending.length === 0, pendingLabel: pending.length + (pending.length === 1 ? ' change to save' : ' changes to save'), diff: diff,
      save: () => { const s = this.st(); this.set({ saved: Object.assign({}, s.ext) }); this.flash('Saved · ~/.orrery/config.toml updated on ' + s.extMachine); },
      discard: () => this.set({ ext: Object.assign({}, this.st().saved) }),
      providers: providers, hasEditing: !!editing, editing: editing || {}, provKey: st.provKey, onProvKey: (e) => this.set({ provKey: e.target.value }),
      saveCloud: saveProvider('cloud'), saveMachine: saveProvider('machine'), cancelProv: () => this.set({ provEdit: '', provKey: '' }), syncedList: synced.join(' · '),
      perms: perms,
      // add view
      code: st.code, onCode: (e) => this.set({ code: e.target.value.toUpperCase() }),
      pairIdle: st.pair === 'idle', pairWaiting: st.pair === 'waiting', pairDone: st.pair === 'done',
      approve: () => { this.set({ pair: 'waiting' }); this.later(1600, () => { this.set({ pair: 'done' }); this.flash('studio-pc connected'); }); },
      sizes: sizes, chosen: chosen, region: st.region, onRegion: (e) => this.set({ region: e.target.value }), instName: st.instName, onInstName: (e) => this.set({ instName: e.target.value }),
      provIdle: st.prov < 0, provRunning: st.prov >= 0, provDone: st.prov >= 4, provSteps: provSteps,
      create: () => { this.set({ prov: 0 }); [1, 2, 3, 4].forEach((n) => this.later(n * 1300, () => { this.set({ prov: n }); if (n === 4) this.flash(this.st().instName + ' is ready · ' + chosen.price); })); },
      // settings
      instances: instances.map((m) => Object.assign({}, m, this.dotOf(m.presence))), hasInstances: instances.length > 0, monthlyLabel: '$' + monthly + '/mo', nextInvoice: 'Nov 1',
      notif: ['needs', 'done', 'failed', 'digest'].map((id) => ({ label: { needs: 'A session needs you', done: 'A session finished', failed: 'A session failed', digest: 'Daily digest' }[id], key: 'notify.' + id, tg: st.notif[id] ? '#b082f7' : '#444548', knob: st.notif[id] ? '15px' : '0px', toggle: () => { const x = Object.assign({}, this.st().notif); x[id] = !x[id]; this.set({ notif: x }); } })),
      // overlays
      palette: st.palette, query: st.query, onQuery: (e) => this.set({ query: e.target.value }), pal: pal,
      openPalette: () => this.set({ palette: true, query: '' }), closePalette: () => this.set({ palette: false }),
      newOpen: st.newOpen, newRepo: st.newRepo, newAgent: st.newAgent, newPrompt: st.newPrompt, repoChoices: repoChoices.map((r) => ({ id: r })), whereChoices: whereChoices, newIsCloud: newIsCloud,
      envNote: newIsCloud ? 'Container from orrery-universal · env from lockfiles (node 22 · pnpm · rust) · cached for this repo' : 'Runs in a worktree on ' + st.newWhere + ', as from the TUI',
      onNewRepo: (e) => this.set({ newRepo: e.target.value }), onNewAgent: (e) => this.set({ newAgent: e.target.value }), onNewPrompt: (e) => this.set({ newPrompt: e.target.value }),
      openNew: () => this.set({ newOpen: true }), closeNew: () => this.set({ newOpen: false }),
      startNew: () => { const s = this.st(); const id = 'session-' + (s.created.length + 1); this.set({ created: s.created.concat([{ id: id, repo: s.newRepo, machine: s.newWhere, agent: s.newAgent, prompt: s.newPrompt }]), newOpen: false, view: 'session', sid: id, newPrompt: '' }); this.flash('Started ' + id + ' on ' + s.newWhere); },
    };
  }
}
