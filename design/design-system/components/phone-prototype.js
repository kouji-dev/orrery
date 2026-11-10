// <ds-phone-prototype start="…" still=""> — The Orrery phone (Cloud as a PWA): the canvas prototype as one element.
// Its markup (holes, <sc-for>, <sc-if> and all) and its DCLogic class are the board's own, unchanged, run by
// dc-proto.js the way the canvas runtime ran them. start picks the state it opens on, still freezes it.
// Edit the markup in `template` and the behaviour in `class Component`, as on the board.
(self.DCProto = self.DCProto || []).push(function (proto, ds) {
const DCLogic = proto.DCLogic;

class Component extends DCLogic {
  // fill the Play view; inside a fixed frame (an embed), take that frame's height instead
  fillRef(el) {
    if (!el || this._fillEl === el) return;
    this._fillEl = el;
    let p = el.parentElement, h = '';
    while (p && p !== document.body) {
      const m = /(?:^|;)\s*height:\s*(\d+(?:\.\d+)?)px/.exec(p.getAttribute('style') || '');
      if (m) { h = m[1] + 'px'; break; }
      p = p.parentElement;
    }
    if (h !== (this._fillH || '')) { this._fillH = h; this.forceUpdate(); }
  }
  renderVals() {
    const v = this.renderVals0();
    v.fillRef = (el) => this.fillRef(el);
    v.rootH = this._fillH || '100vh';
    v.rootMinH = this._fillH ? '0px' : '568px';
    return v;
  }

  base() {
    const s = this.props.start || 'boot';
    const b = {
      screen: 'home', sheet: '', push: false, sid: 'api-refactor', consent: 'pending', run: -1, consent2: 'pending', pushed: false, open: {}, sent: {}, draft: '',
      boot: this.props.still ? 2 : 0, pair: 'idle', prov: -1, size: 'cx22', region: 'fsn1', instName: '', created: [], toast: '', sel: 'cloud-orrery-1',
      newRepo: 'kouji-dev/orrery', newWhere: 'narut-desktop', newAgent: 'main',
      notif: { needs: true, done: true, failed: true, digest: false }, quiet: false, theme: 'graphite',
    };
    const m = {
      boot: { screen: 'boot' },
      home: {},
      push: { push: true },
      consent: { screen: 'chat', sheet: 'consent' },
      chat: { screen: 'chat', sid: 'docs-platform' },
      waiting: { screen: 'chat' },
      details: { screen: 'chat', open: { reason: true, tools: true, edits: true } },
      pushconsent: { screen: 'chat', consent: 'allowed', run: 2, sheet: 'consent' },
      answered: { screen: 'chat', consent: 'allowed', run: 2, consent2: 'allowed', pushed: true },
      info: { screen: 'chat', sheet: 'info' },
      commands: { screen: 'chat', sid: 'docs-platform', sheet: 'commands', draft: '/' },
      newsession: { sheet: 'new' },
      machines: { screen: 'machines' },
      machine: { screen: 'machine', sel: 'cloud-orrery-1' },
      settings: { screen: 'settings' },
      // plan 41 (designed, not built): the pane folds into a chip above the composer, band rows stay, the chip opens a sheet
      placements: { screen: 'chat', sid: 'stripe-retry', pl: true },
      'placements-sheet': { screen: 'chat', sid: 'stripe-retry', pl: true, sheet: 'pl' },
    }[s] || {};
    return Object.assign(b, m);
  }
  via() { return 'from your phone'; }
  st() { return Object.assign(this.base(), this.state || {}); }
  set(p) { this.setState(Object.assign({}, this.st(), p)); }
  componentDidMount() {
    if (this.props.still) return;
    if (this.st().screen === 'boot') {
      [1, 2, 3, 4].forEach((n) => this.later(n * 600, () => this.set({ boot: n })));
      this.later(2900, () => this.set({ screen: 'home' }));
      this.later(5200, () => { if (this.st().consent === 'pending' && this.st().screen === 'home') this.set({ push: true }); });
    }
  }
  componentWillUnmount() { (this.timers || []).forEach(clearTimeout); }
  later(ms, fn) { if (this.props.still) return; this.timers = this.timers || []; this.timers.push(setTimeout(fn, ms)); }
  flash(t) { this.set({ toast: t }); this.later(2400, () => this.set({ toast: '' })); }
  // A move (decision 0014): the steps the source and the target report, then the moved line.
  move(x, to) {
    const steps = ['asking ' + x.machine, 'snapshot: 3 files · 1.2 KB', 'uploading 4.1 KB', to + ' is claiming it', 'attached on ' + to];
    this.set({ moving: x.id, moved: null, moveTarget: to, moveStep: steps[0] });
    steps.forEach((step, i) => this.later(700 * (i + 1), () => this.set(i === steps.length - 1 ? { moving: null, moved: x.id, moveStep: step } : { moveStep: step })));
  }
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
  hue(p) { return { online: 'var(--sem-live)', running: 'var(--sem-live)', needs: 'var(--sem-attn)', waiting: 'var(--sem-attn)', done: 'var(--sem-add)', failed: 'var(--sem-del)', offline: 'transparent', idle: 'transparent' }[p] || 'var(--ink-3)'; }
  dotOf(p) {
    const off = p === 'offline' || p === 'idle';
    return { dot: { online: 'online', running: 'running', needs: 'waiting', waiting: 'waiting', done: 'done', failed: 'blocked', offline: 'offline', idle: 'idle' }[p] || 'idle', pulse: p === 'running' || p === 'needs' || p === 'waiting' ? '' : null, hue: this.hue(p), ring: off ? 'var(--ink-4)' : 'transparent', halo: off ? '0' : '.22', anim: p === 'needs' || p === 'waiting' ? 'pulse 1.1s ease-in-out infinite' : 'none' };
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
      // Its machine is offline: read from Orrery Cloud, read-only (platform decision 0013 §7).
      { id: 'nightly-ci', repo: 'kouji-dev/orrery', branch: 'agent/nightly-ci', machine: 'build-box', agent: 'main', model: 'ollama · qwen3', state: 'offline', label: 'offline', where: '—', last: '2h', tokens: '41k', cost: '$0.00', ctx: 17, kept: true, offlineSince: '14:02', unsynced: '4' },
    ];
    st.created.forEach((c) => list.unshift({ id: c.id, repo: c.repo, branch: 'agent/' + c.id, machine: c.machine, agent: c.agent, model: 'claude · sonnet-4.6', state: 'running', label: 'running', where: 'web', last: 'now', tokens: '2k', cost: '$0.01', ctx: 3 }));
    if (st.pl) list.unshift({ id: 'stripe-retry', repo: 'kouji-dev/payments-service', branch: 'feat/retry-webhooks', machine: 'VECTORGP66', agent: 'main', model: 'claude · sonnet-4.6', state: 'waiting', label: 'waiting for you', where: 'web · phone', last: 'now', tokens: '361k', cost: '$1.93', ctx: 46 });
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
          { glyph: '✓', gc: 'var(--sem-add)', anim: 'none', label: 'read', cmd: 'api/routes.rs', meta: '412 lines' },
          { glyph: '✓', gc: 'var(--sem-add)', anim: 'none', label: 'grep', cmd: 'Router::new() api/', meta: '7 matches' },
          { glyph: '✓', gc: 'var(--sem-add)', anim: 'none', label: 'read', cmd: 'api/main.rs', meta: '88 lines' },
        ] },
        { kind: 'edits', title: 'edited 4 files', add: '+214', del: '−97', open: !!o.edits, toggle: t('edits'), files: [
          { name: 'api/routes/users.rs', add: '+88', del: '' }, { name: 'api/routes/sessions.rs', add: '+71', del: '' },
          { name: 'api/routes/billing.rs', add: '+43', del: '' }, { name: 'api/routes.rs', add: '+12', del: '−97' },
        ], diff: [
          { n: '12', s: ' ', text: 'pub fn router(state: AppState) -> Router {', c: 'var(--ink-2)', bg: 'transparent' },
          { n: '13', s: '-', text: '    Router::new().route("/users", get(list_users)).route("/users/:id", get(get_user))', c: 'var(--code-del-ink)', bg: 'color-mix(in oklch, var(--sem-del), transparent 90%)' },
          { n: '14', s: '-', text: '        .route("/sessions", post(create_session)) // … 94 more lines', c: 'var(--code-del-ink)', bg: 'color-mix(in oklch, var(--sem-del), transparent 90%)' },
          { n: '13', s: '+', text: '    Router::new()', c: 'var(--code-add-ink)', bg: 'color-mix(in oklch, var(--sem-add), transparent 90%)' },
          { n: '14', s: '+', text: '        .nest("/users", users::router())', c: 'var(--code-add-ink)', bg: 'color-mix(in oklch, var(--sem-add), transparent 90%)' },
          { n: '15', s: '+', text: '        .nest("/sessions", sessions::router())', c: 'var(--code-add-ink)', bg: 'color-mix(in oklch, var(--sem-add), transparent 90%)' },
          { n: '16', s: '+', text: '        .nest("/billing", billing::router())', c: 'var(--code-add-ink)', bg: 'color-mix(in oklch, var(--sem-add), transparent 90%)' },
          { n: '17', s: ' ', text: '        .with_state(state)', c: 'var(--ink-2)', bg: 'transparent' },
        ] },
        { kind: 'asst', time: '−2m', parts: [P('Routes are split. The new tests use '), P('supertest', 1), P(', so I need to install dependencies before I can run them.')] },
      ];
      if (st.consent === 'pending') it.push(this.consentItem(st, 'run'));
      else {
        const who = { allowed: 'Allowed once', always: 'Always allowed in this repo', denied: 'Denied' }[st.consent];
        it.push({ kind: 'event', text: who + ' · by you on the web · first answer wins', color: st.consent === 'denied' ? 'var(--sem-del)' : 'var(--sem-add)' });
        if (st.consent === 'denied') {
          it.push({ kind: 'asst', time: 'now', parts: [P('Understood, nothing installed. The tests are written but not run; you can run '), P('pnpm install && pnpm vitest run api/', 1), P(' yourself.')] });
        } else {
          const r0 = st.run >= 1, r1 = st.run >= 2;
          it.push({ kind: 'tools', title: r1 ? 'Ran 2 commands' : 'Running commands', meta: r1 ? '2.4k tok' : '', open: true, toggle: t('run'), rows: [
            { glyph: r0 ? '✓' : '●', gc: r0 ? 'var(--sem-add)' : 'var(--sem-live)', anim: r0 ? 'none' : 'pulse 1.4s ease-in-out infinite', label: 'deps', cmd: 'pnpm install', meta: r0 ? '412 packages · 6.1s' : 'running' },
            { glyph: r1 ? '✓' : (r0 ? '●' : '○'), gc: r1 ? 'var(--sem-add)' : (r0 ? 'var(--sem-live)' : 'var(--ink-4)'), anim: r0 && !r1 ? 'pulse 1.4s ease-in-out infinite' : 'none', label: 'test', cmd: 'pnpm vitest run api/', meta: r1 ? '18/18 passing' : (r0 ? 'running' : 'queued') },
          ] });
          if (!r1) it.push({ kind: 'working', text: r0 ? 'running tests' : 'installing dependencies' });
          else {
            it.push({ kind: 'tools', title: 'Committed', meta: 'permissions.commit = "allow"', open: true, toggle: t('commit'), rows: [{ glyph: '✓', gc: 'var(--sem-add)', anim: 'none', label: 'git', cmd: 'commit -m "api: split routes by resource, add tests"', meta: 'a3f91c2' }] });
            it.push({ kind: 'asst', time: 'now', parts: [P('All 18 tests pass and the change is committed on '), P('agent/api-refactor', 1), P('. Pushing needs your OK.')] });
            if (st.consent2 === 'pending') it.push(this.consentItem(st, 'push'));
            else if (st.pushed) {
              it.push({ kind: 'event', text: (st.consent2 === 'always' ? 'Always allowed for agent branches' : 'Allowed once') + ' · pushed agent/api-refactor · PR #142 opened', color: 'var(--sem-add)' });
              it.push({ kind: 'asst', time: 'now', parts: [P('Pushed. Pull request '), P('#142', 1), P(' is open against main; the live diff above is what it contains.')] });
            } else it.push({ kind: 'event', text: 'Push denied · the branch stays on cloud-orrery-1', color: 'var(--sem-del)' });
          }
        }
      }
    } else if (sid === 'docs-platform') {
      it = [
        { kind: 'meta', text: '── session · docs-platform · kouji-dev/orrery · narut-desktop · main · claude · sonnet-4.6 ──' },
        { kind: 'user', time: '−9m', via: 'from the TUI', parts: [P('Write the platform plans, one per part, in '), P('docs/plans/', 1), P('.')] },
        { kind: 'asst', time: '−8m', parts: [P('Six parts: node, relay, Cloud, TUI, ADE and phone. Each plan gets Target, Today, New, Work, Depends on and Done when.')] },
        { kind: 'tools', title: 'Wrote 2 files', meta: '3.1k tok', open: true, toggle: t('d1'), rows: [
          { glyph: '✓', gc: 'var(--sem-add)', anim: 'none', label: 'write', cmd: 'docs/plans/01-node.md', meta: '64 lines' },
          { glyph: '✓', gc: 'var(--sem-add)', anim: 'none', label: 'write', cmd: 'docs/plans/02-relay.md', meta: '41 lines' },
          { glyph: '●', gc: 'var(--sem-live)', anim: 'pulse 1.4s ease-in-out infinite', label: 'write', cmd: 'docs/plans/03-cloud.md', meta: 'writing' },
        ] },
        { kind: 'working', text: 'writing docs/plans/03-cloud.md' },
      ];
    } else if (sid === 'nightly-ci') {
      it = [
        { kind: 'meta', text: '── nightly-ci · build-box · read from Orrery Cloud ──' },
        { kind: 'user', time: '−2h', via: 'from the TUI', parts: [P('Why does the nightly build fail since Tuesday?')] },
        { kind: 'asst', time: '−2h', parts: [P('The cache key changed: '), P('pnpm-lock.yaml', 1), P(' moved, so every nightly restores nothing and times out.')] },
        { kind: 'event', text: '4 entries are still only on build-box', color: 'var(--ink-4)' },
      ];
    } else if (sid === 'kouji-ui-tabs') {
      it = [
        { kind: 'meta', text: '── session · kouji-ui-tabs · kouji-dev/kouji-ui · narut-desktop · reviewer · gemini · 2.5-pro ──' },
        { kind: 'user', time: '−31m', via: 'from the ADE', parts: [P('Review the tabs component for keyboard support.')] },
        { kind: 'asst', time: '−18m', parts: [P('Arrow keys, Home and End work. Two gaps: '), P('Delete', 1), P(' on a closable tab does nothing, and focus is lost when the active tab closes. I left 2 review comments.')] },
        { kind: 'event', text: 'finished · 212k tok · $0.61', color: 'var(--sem-add)' },
      ];
    } else if (sid === 'stripe-retry') {
      it = [
        { kind: 'event', text: 'placements · designed, not built · plan 41', color: 'var(--sem-attn)' },
        { kind: 'user', time: '−14m', via: 'from the web', parts: [P('Retry Stripe webhooks with backoff, then get CI green on '), P('feat/retry-webhooks', 1), P('.')] },
        { kind: 'asst', time: '−6m', parts: [P('Pushed. Lint and unit pass; e2e is running; preview-deploy failed.')] },
        { kind: 'user', time: '−2m', via: 'from your phone', parts: [P('Which tests are flaky on this branch?')] },
        { kind: 'asst', time: 'now', parts: [P('Four flaked in the last 20 runs; '), P('webhooks.retry', 1), P(' the most.')] },
        { kind: 'chart', isChart: true },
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
      if (typeof m === 'object') { it.push.apply(it, this.cxItems(m, st, t)); return; }
      it.push({ kind: 'user', time: 'now', via: this.via(), parts: [P(m)] });
      if (i === a.length - 1) it.push({ kind: 'working', text: 'thinking' });
    });
    return it.map((x, i) => Object.assign({ key: i, isMeta: x.kind === 'meta', isUser: x.kind === 'user', isAsst: x.kind === 'asst', isReason: x.kind === 'reason', isTools: x.kind === 'tools', isEdits: x.kind === 'edits', isEvent: x.kind === 'event', isConsent: x.kind === 'consent', isWorking: x.kind === 'working', color: 'var(--ink-3)', chev: x.open ? '▾' : '▸' }, x));
  }
  

  // plan 49: /compact, /context, /skill:<name> in the thread (ADE-18 §07, Phone-05 §05)
  cxItems(m, st, t) {
    const ev = (text) => ({ kind: 'event', text: text });
    const u = { kind: 'user', time: 'now', via: this.via(), parts: [this.P(m.line)] };
    const row = (glyph, gc, label, cmd, meta) => ({ glyph: glyph, gc: gc, anim: 'none', label: label, cmd: cmd, meta: meta });
    const tl = (title, meta, rows, open, toggle) => ({ kind: 'tools', title: title, meta: meta, open: open, toggle: toggle || (() => {}), chev: toggle ? (open ? '▾' : '▸') : '', rows: rows });
    const ok = 'var(--sem-add)';
    if (m.cx === 'context') return [u];
    if (m.cx === 'skill') return [u, tl('Skill ' + m.name, 'loaded · 2.2k tok', [], false)];
    if (m.busy) return [u, ev('/compact waits for this turn to end · esc takes it back')];
    const sum = [row('·', 'var(--ink-4)', 'goal', 'retry Stripe webhooks with backoff', ''), row('·', 'var(--ink-4)', 'done', 'backoff in src/webhooks/stripe.ts, 9 tests pass', ''), row('·', 'var(--ink-4)', 'open', 'e2e is flaky, preview-deploy failed', '')];
    return [u, ev('history summarized · by you · ' + (m.n ? 'kept last ' + m.n + ' of ' : '') + '14 turns · 118k → 2.1k tok')]
      .concat(m.prompt ? [ev('focus  ' + m.prompt)] : [])
      .concat([ev('top rebuilt  AGENTS.md read again · 2 skills, 3 tools kept'), tl('History summary', '2.1k tok', sum, !!st.open.cxs, t('cxs')),
        tl('Search', '3 tools loaded', ['jira.create_issue', 'jira.comment', 'jira.get_issue'].map((n) => row('✓', ok, 'tool', n, '')), true),
        tl('Ran 1 command', '', [row('✓', ok, 'bash', 'pnpm test', 'cut for the model · 4,210 lines in a file')], true),
        tl('Read', '', [row('○', 'var(--ink-4)', 'read', 'src/webhooks/stripe.ts', "cleared from the model's view · read again if needed")], true),
        ev('cleared 12 old results · 34k freed · /context')]);
  }

  renderVals0() {
    const st = this.st();
    const sessions = this.sessions(st);
    const machines = this.machines(st);
    const sess = sessions.find((x) => x.id === st.sid) || sessions[0];
    const scr = st.screen;
    const go = (screen, extra) => () => this.set(Object.assign({ screen: screen, sheet: '', push: false }, extra || {}));
    const send = () => {
      const s = this.st(); const v = (s.draft || '').trim(); if (!v || v === '/') return;
      const sent = Object.assign({}, s.sent); const cm = /^\/(compact|context|skill:[\w-]+)(?:\s+(.*))?$/.exec(v); const num = cm && cm[1] === 'compact' ? /^(\d+)(?:\s+(.*))?$/.exec(cm[2] || '') : null;
      sent[s.sid] = (sent[s.sid] || []).concat([cm ? { cx: cm[1].split(':')[0], line: v, name: cm[1].slice(6), n: num ? num[1] : '', prompt: ((num ? num[2] : cm[2]) || '').trim(), busy: cm[1] === 'compact' && working } : v]);
      this.set({ sent: sent, draft: '', sheet: cm && cm[1] === 'context' ? 'ctx' : '' });
    };
    const preview = (x) => {
      if (x.id !== 'api-refactor') return { 'docs-platform': 'Writing docs/plans/03-cloud.md', 'kouji-ui-tabs': 'Left 2 review comments on keyboard support', 'nightly-ci': 'Node offline · 4 not synced · read from Cloud' }[x.id] || 'Reading the repository';
      if (st.consent === 'pending') return 'Wants to run pnpm add -D supertest';
      if (st.consent === 'denied') return 'Tests written, not run (install denied)';
      if (st.run < 2) return 'Installing and running the tests…';
      if (st.consent2 === 'pending') return '18/18 pass · wants to push and open a PR';
      return st.pushed ? 'Pushed · PR #142 open' : 'Done · push denied, branch kept';
    };
    const sView = (x) => Object.assign({}, x, this.dotOf(x.state), {
      stateColor: this.hue(x.state) === 'transparent' ? 'var(--ink-3)' : this.hue(x.state), short: x.repo.split('/')[1],
      anim: x.state === 'running' ? 'pulse 1.4s ease-in-out infinite' : (x.state === 'waiting' ? 'pulse 1.1s ease-in-out infinite' : 'none'),
      preview: preview(x), onInstance: machines.some((m) => m.id === x.machine && m.kind === 'instance'),
      open: () => this.set({ screen: 'chat', sid: x.id, sheet: '', push: false }),
      kept: !!x.kept, notKept: !x.kept, hasUnsynced: !!x.unsynced,
      // "Move to…" / "Move to cloud" (decision 0014): the steps, then the moved line.
      moving: st.moving === x.id, moved: st.moved === x.id, moveTarget: st.moveTarget || 'build-vps', moveStep: st.moveStep || 'asking ' + x.machine, movedAt: '14:05 UTC',
      moveTo: () => this.move(x, 'build-vps'),
      moveToCloud: () => this.move(x, 'build-vps'),
    });
    const mView = (m) => Object.assign({}, m, this.dotOf(m.presence), {
      isInstance: m.kind === 'instance', isOffline: m.presence === 'offline', repoList: m.repos.join(', ') || '—',
      state: { online: 'online', needs: 'needs you', offline: 'offline' }[m.presence], stateColor: { online: 'var(--sem-live)', needs: 'var(--sem-attn)', offline: 'var(--ink-4)' }[m.presence],
      nameColor: m.presence === 'offline' ? 'var(--ink-3)' : 'var(--ink)', sub: (m.kind === 'instance' ? m.size.split(' · ')[0] + ' · ' + m.price : m.os) + ' · ' + (m.presence === 'offline' ? m.up : m.sessions + (m.sessions === 1 ? ' session' : ' sessions')),
      open: () => this.set({ screen: 'machine', sel: m.id }),
      on: String(st.newWhere === m.id), selected: st.newWhere === m.id, border: st.newWhere === m.id ? 'var(--ui-line)' : 'var(--hair)', bg: st.newWhere === m.id ? 'var(--ui-sel)' : 'transparent', color: st.newWhere === m.id ? 'var(--accent-ink)' : 'var(--ink-2)', pick: () => this.set({ newWhere: m.id }),
    });
    const its = this.items(st, sess.id);
    const working = its.some((x) => x.isWorking);
    const pendingItem = its.find((x) => x.isConsent);
    const wrap = (fn) => () => { fn(); this.set({ sheet: '', screen: 'chat', sid: 'api-refactor', push: false }); };
    const cs = pendingItem ? { title: pendingItem.title, cmd: pendingItem.cmd, detail: pendingItem.detail, key: pendingItem.key, alwaysLabel: pendingItem.alwaysLabel, allow: wrap(pendingItem.allow), always: wrap(pendingItem.always), deny: wrap(pendingItem.deny) } : null;
    const stages = ['Connecting to the relay', 'Verifying this device', 'Opening the session stream', 'Loading 3 sessions', 'Ready'];
    const sel = machines.find((m) => m.id === st.sel) || machines[0];
    const tab = (id, active) => ({ sel: active ? '' : null, color: active ? 'var(--accent-ink)' : 'var(--ink-3)', bar: active ? 'block' : 'none' });
    const cmds = [['/model', 'Switch the model for this session'], ['/compact', 'Summarise the thread to free context'], ['/context', 'What fills the window'], ['/skill:review-checklist', 'Load this skill'], ['/agents', 'Show the agent tree'], ['/stop', 'End the turn; the session stays'], ['/review', 'Ask reviewer to read the changes']]
      .filter((c) => !st.draft || st.draft === '/' || c[0].indexOf(st.draft) === 0)
      .map((c) => ({ name: c[0], desc: c[1], pick: () => this.set({ draft: c[0] + ' ', sheet: '' }) }));
    const needs = sessions.some((x) => x.state === 'waiting');
    const active = sessions.filter((x) => x.state !== 'done').map(sView);
    const earlier = sessions.filter((x) => x.state === 'done').map(sView);
    const instances = machines.filter((m) => m.kind === 'instance');
    const monthly = instances.reduce((n, m) => n + (parseInt(m.price.replace(/\D/g, ''), 10) || 0), 0);
    const repoChoices = ['kouji-dev/orrery', 'kouji-dev/kouji-ui', 'kouji-dev/landing'].map((r) => ({ id: r, short: r.split('/')[1], on: String(st.newRepo === r), selected: st.newRepo === r, border: st.newRepo === r ? 'var(--ui-line)' : 'var(--hair)', bg: st.newRepo === r ? 'var(--ui-sel)' : 'transparent', color: st.newRepo === r ? 'var(--accent-ink)' : 'var(--ink-2)', pick: () => this.set({ newRepo: r }) }));
    const whereChoices = machines.filter((m) => m.presence !== 'offline').map(mView);
    return {
      plOn: !!st.pl, sheetPl: st.sheet === 'pl', openPl: () => this.set({ sheet: 'pl' }), plSheetStr: String(st.sheet === 'pl'), plChipBorder: st.sheet === 'pl' ? 'var(--ui-line)' : 'var(--hair-2)', plChipBg: st.sheet === 'pl' ? 'var(--ui-sel)' : 'var(--panel-2)',
      isBoot: scr === 'boot', isHome: scr === 'home', isChat: scr === 'chat', isMachines: scr === 'machines', isMachine: scr === 'machine', isSettings: scr === 'settings',
      tabSessions: tab('s', scr === 'home'), tabMachines: tab('m', scr === 'machines' || scr === 'machine'), tabSettings: tab('x', scr === 'settings'),
      goHome: go('home'), goMachines: go('machines'), goSettings: go('settings'),
      bootStage: stages[Math.min(st.boot, 4)], bootW: Math.round((Math.min(st.boot + 1, 5) / 5) * 100) + '%', skipBoot: go('home'),
      needs: needs, needsText: st.consent === 'pending' ? 'wants to run pnpm add -D supertest' : 'wants to push and open a PR', active: active, earlier: earlier, hasEarlier: earlier.length > 0,
      openConsent: () => this.set({ screen: 'chat', sid: 'api-refactor', sheet: 'consent', push: false }),
      push: st.push && needs, dismissPush: () => this.set({ push: false }),
      onlineLabel: machines.filter((m) => m.presence !== 'offline').length + ' of ' + machines.length + ' machines online',
      s: sView(sess), items: its, working: working, notWorking: !working,
      draft: st.draft, onDraft: (e) => { const v = e.target.value; this.set({ draft: v, sheet: v.indexOf('/') === 0 ? 'commands' : (this.st().sheet === 'commands' ? '' : this.st().sheet) }); },
      onKey: (e) => { if (e.key === 'Enter') send(); }, send: send,
      queued: working && (st.sent[st.sid] || []).length > 0,
      stop: () => this.flash('Stopped · the turn ended, the session stays'),
      openInfo: () => this.set({ sheet: 'info' }), openCommands: () => this.set({ sheet: 'commands', draft: '/' }), closeSheet: () => this.set({ sheet: '' }),
      reviewConsent: () => this.set({ sheet: 'consent' }),
      hasCs: !!cs, cs: cs || {},
      sheetConsent: st.sheet === 'consent' && !!cs, sheetInfo: st.sheet === 'info', sheetCommands: st.sheet === 'commands', sheetCtx: st.sheet === 'ctx', sheetNew: st.sheet === 'new', anySheet: !!st.sheet && !(st.sheet === 'consent' && !cs),
      cmds: cmds,
      ctxW: sess.ctx + '%', ctxLabel: sess.ctx + '%', liveLabel: st.pushed ? 'pushed · PR #142' : sess.machine,
      openNew: () => this.set({ sheet: 'new' }), repoChoices: repoChoices, whereChoices: whereChoices, newAgent: st.newAgent,
      startNew: () => { const s = this.st(); const id = 'session-' + (s.created.length + 1); this.set({ created: s.created.concat([{ id: id, repo: s.newRepo, machine: s.newWhere, agent: s.newAgent, prompt: 'Add rate limiting to the public API routes.' }]), sheet: '', screen: 'chat', sid: id }); },
      machines: machines.map(mView), sel: mView(sel), selSessions: sessions.filter((x) => x.machine === sel.id).map(sView), selEmpty: !sessions.some((x) => x.machine === sel.id),
      instances: instances.map(mView), hasInstances: instances.length > 0, monthlyLabel: '$' + monthly + '/mo',
      notif: ['needs', 'done', 'failed', 'digest'].map((id) => ({ label: { needs: 'A session needs you', done: 'A session finished', failed: 'A session failed', digest: 'Daily digest at 9:00' }[id], sw: st.notif[id] ? '' : null, tg: st.notif[id] ? 'var(--accent-fill)' : 'var(--hair-2)', knob: st.notif[id] ? '15px' : '0px', toggle: () => { const x = Object.assign({}, this.st().notif); x[id] = !x[id]; this.set({ notif: x }); } })),
      quietSw: st.quiet ? '' : null, quietTg: st.quiet ? 'var(--accent-fill)' : 'var(--hair-2)', quietKnob: st.quiet ? '15px' : '0px', toggleQuiet: () => this.set({ quiet: !this.st().quiet }),
      themes: ['graphite', 'paper', 'system'].map((t) => ({ label: t[0].toUpperCase() + t.slice(1), on: String(st.theme === t), bg: st.theme === t ? 'var(--panel-3)' : 'transparent', shadow: st.theme === t ? '0 0 0 1px var(--hair-2)' : 'none', color: st.theme === t ? 'var(--ink)' : 'var(--ink-3)', pick: () => this.set({ theme: t }) })),
      hasToast: !!st.toast, toast: st.toast,
    };
  }
}

const template = `

<div data-fill-root="phone" ref="{{fillRef}}" style="width: 100%; height: {{rootH}}; min-width: 320px; min-height: {{rootMinH}}; box-sizing: border-box; position: relative; display: flex; flex-direction: column; background: var(--bg); color: var(--ink); font-family: var(--font-ui); font-size: 15px; letter-spacing: -0.15px; -webkit-font-smoothing: antialiased; overflow: hidden">
<sc-if value="{{isBoot}}" hint-placeholder-val="{{ true }}"><button onClick="{{skipBoot}}" aria-label="Skip" style="flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 22px; border: 0; padding: 0; color: var(--ink); cursor: pointer; background-color: var(--bg); background-image: linear-gradient(rgba(255,255,255,0.02) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.02) 1px, transparent 1px); background-size: 34px 34px; position: relative">
<ds-logo size="132" state="loading"></ds-logo>
<div style="font-family: 'Space Grotesk', var(--font-ui); font-weight: 600; font-size: 40px; letter-spacing: .01em; animation: rise 320ms cubic-bezier(.2,.7,.2,1) 400ms both"><span style="color: var(--accent-ink)">O</span>rrery</div>
<div style="width: 180px; height: 2px; border-radius: 2px; background: var(--panel-3); overflow: hidden"><div style="width: {{bootW}}; height: 2px; background: linear-gradient(90deg, var(--brand-1), var(--accent), var(--brand-3)); transition: width 600ms cubic-bezier(.2,.7,.2,1)"></div></div>
<div style="font: 10.5px var(--font-mono); letter-spacing: .2em; text-transform: uppercase; color: var(--ink-3)">{{bootStage}}</div>
<div style="position: absolute; bottom: 34px; font-size: 12px; color: var(--ink-4)">Tap to skip</div></button></sc-if>
<sc-if value="{{isHome}}" hint-placeholder-val="{{ true }}"><header style="display: flex; align-items: center; gap: 6px; min-height: 56px; padding: 6px 6px 6px 8px; background: var(--panel); border-bottom: 1px solid var(--hair); flex-shrink: 0"><span style="width: 40px; display: grid; place-items: center"><ds-logo size="26" plate=""></ds-logo></span><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px"><h1 style="margin: 0; font-size: 17px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">Sessions</h1><span style="font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{onlineLabel}}</span></div><button aria-label="Account" class="o-btn o-btn--ghost o-btn--icon" style="width: 44px; height: 44px"><ds-avatar name="N D" tone="1" size="lg"></ds-avatar></button></header>
<div style="flex: 1; overflow: auto">
<sc-if value="{{needs}}" hint-placeholder-val="{{ true }}"><button onClick="{{openConsent}}" style="width: calc(100% - 24px); margin: 12px 12px 4px; display: flex; flex-direction: column; gap: 10px; padding: 14px; border-radius: 12px; border: 1px solid var(--attn-line); background: var(--attn-fill); color: var(--ink); font: 15px var(--font-ui); text-align: left; cursor: pointer"><span style="display: flex; align-items: center; gap: 8px; width: 100%"><ds-dot state="waiting" pulse=""></ds-dot><span style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--sem-attn)">Needs you</span><span style="margin-left: auto; font: 12px var(--font-mono); color: var(--ink-3)">40s</span></span><span style="line-height: 22px"><b style="font-weight: 500">api-refactor</b> on cloud-orrery-1 {{needsText}}</span><span style="width: 100%; min-height: 44px; display: flex; align-items: center; justify-content: center; border-radius: 8px; background: var(--accent-fill); color: var(--accent-on); font-weight: 600">Review</span></button></sc-if>
<div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">Active</div></div><sc-for list="{{active}}" as="x" hint-placeholder-count="2"><button onClick="{{x.open}}" style="width: 100%; display: flex; align-items: center; gap: 12px; min-height: 64px; padding: 8px 12px 8px 16px; border: 0; border-bottom: 1px solid var(--hair); background: transparent; color: var(--ink); font: 15px var(--font-ui); text-align: left; cursor: pointer"><ds-dot state="{{x.dot}}" pulse="{{x.pulse}}"></ds-dot><span style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px"><span style="display: flex; align-items: center; gap: 8px"><b style="font-weight: 500">{{x.id}}</b><span style="font-size: 12px; color: {{x.stateColor}}">{{x.label}}</span></span><span style="font-size: 13px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{x.preview}}</span><span style="font: 12px var(--font-mono); color: var(--ink-4)">{{x.short}} · {{x.machine}} · {{x.agent}}</span></span><span style="font: 12px var(--font-mono); color: var(--ink-4)">{{x.last}}</span><ds-icon name="chevron-right" size="md" style="color: var(--ink-4)"></ds-icon></button></sc-for>
<sc-if value="{{hasEarlier}}" hint-placeholder-val="{{ true }}"><div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">Earlier</div></div><sc-for list="{{earlier}}" as="x" hint-placeholder-count="1"><button onClick="{{x.open}}" style="width: 100%; display: flex; align-items: center; gap: 12px; min-height: 64px; padding: 8px 12px 8px 16px; border: 0; border-bottom: 1px solid var(--hair); background: transparent; color: var(--ink); font: 15px var(--font-ui); text-align: left; cursor: pointer"><ds-dot state="{{x.dot}}" pulse="{{x.pulse}}"></ds-dot><span style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px"><span style="display: flex; align-items: center; gap: 8px"><b style="font-weight: 500">{{x.id}}</b><span style="font-size: 12px; color: {{x.stateColor}}">{{x.label}}</span></span><span style="font-size: 13px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{x.preview}}</span><span style="font: 12px var(--font-mono); color: var(--ink-4)">{{x.short}} · {{x.machine}} · {{x.agent}}</span></span><span style="font: 12px var(--font-mono); color: var(--ink-4)">{{x.last}}</span><ds-icon name="chevron-right" size="md" style="color: var(--ink-4)"></ds-icon></button></sc-for></sc-if>
<div style="padding: 16px"><ds-button onClick="{{openNew}}" variant="outline" size="tap" block="">+ New session</ds-button></div>
</div><ds-tabbar label="Sections" style="flex-shrink: 0"><ds-tabbar-item value="sessions" icon="menu" onClick="{{goHome}}" selected="{{tabSessions.sel}}">Sessions</ds-tabbar-item><ds-tabbar-item value="machines" icon="monitor" onClick="{{goMachines}}" selected="{{tabMachines.sel}}">Machines</ds-tabbar-item><ds-tabbar-item value="settings" icon="settings" onClick="{{goSettings}}" selected="{{tabSettings.sel}}">Settings</ds-tabbar-item></ds-tabbar>
<sc-if value="{{push}}" hint-placeholder-val="{{ true }}"><div style="position: absolute; top: 10px; left: 10px; right: 10px; z-index: 4; animation: rise 320ms cubic-bezier(.2,.7,.2,1)"><div style="display: flex; align-items: flex-start; gap: 12px; padding: 12px 8px 12px 14px; border-radius: 15px; background: var(--elev); border: 1px solid var(--hair-2); box-shadow: var(--shadow)"><button onClick="{{openConsent}}" style="flex: 1; display: flex; gap: 12px; padding: 0; border: 0; background: transparent; color: var(--ink); font: 14px var(--font-ui); text-align: left; cursor: pointer"><span style="flex-shrink: 0"><ds-logo size="34" plate=""></ds-logo></span><span style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px"><span style="display: flex; font-size: 13px; color: var(--ink-3)"><b style="font-weight: 600; color: var(--ink)">Orrery</b><span style="margin-left: auto">now</span></span><span style="line-height: 20px">api-refactor needs you</span><span style="font-size: 12px; color: var(--ink-3)">Tap to review</span></span></button><ds-button onClick="{{dismissPush}}" variant="ghost" icon="x" label="Dismiss"></ds-button></div></div></sc-if></sc-if>
<sc-if value="{{isChat}}" hint-placeholder-val="{{ true }}"><header style="display: flex; align-items: center; gap: 6px; min-height: 56px; padding: 6px 6px 6px 8px; background: var(--panel); border-bottom: 1px solid var(--hair); flex-shrink: 0"><button onClick="{{goHome}}" aria-label="Back" class="o-btn o-btn--ghost o-btn--icon" style="width: 44px; height: 44px"><ds-icon name="chevron-left" size="lg"></ds-icon></button><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px"><h1 style="margin: 0; font-size: 17px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{s.id}}</h1><span style="font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{s.machine}} · {{s.agent}} · {{s.model}}</span></div><span style="display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: {{s.stateColor}}"><ds-dot state="{{s.dot}}" pulse="{{s.pulse}}"></ds-dot>{{s.label}}</span><sc-if value="{{s.notKept}}" hint-placeholder-val="{{ true }}"><button onClick="{{s.moveTo}}" aria-label="Move to another machine" class="o-btn o-btn--ghost o-btn--icon" style="width: 44px; height: 44px; flex-shrink: 0"><ds-icon name="upload" size="lg"></ds-icon></button></sc-if><button onClick="{{openInfo}}" aria-label="Session details" class="o-btn o-btn--ghost o-btn--icon" style="width: 44px; height: 44px; flex-shrink: 0"><ds-icon name="layers" size="lg"></ds-icon></button></header>
<sc-if value="{{s.moving}}" hint-placeholder-val="{{ false }}"><div role="status" aria-label="Moving the session" style="display: flex; align-items: center; gap: 8px; padding: 8px 12px; border-bottom: 1px solid var(--hair); background: var(--panel-2); font-size: 13px; color: var(--ink-2); flex-shrink: 0"><ds-dot state="running" pulse="{{ true }}"></ds-dot><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px"><b style="font-weight: 600; color: var(--ink)">Moving to {{s.moveTarget}}</b><span style="font: 12px var(--font-mono); color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{s.moveStep}}</span></div></div></sc-if>
<sc-if value="{{s.moved}}" hint-placeholder-val="{{ false }}"><div role="status" aria-label="Session moved" style="display: flex; align-items: center; gap: 8px; padding: 8px 12px; border-bottom: 1px solid var(--hair); background: var(--panel-2); font-size: 13px; color: var(--ink-2); flex-shrink: 0"><ds-icon name="check" size="sm" style="color: var(--sem-add)"></ds-icon><b style="font-weight: 600; color: var(--ink)">Moved to {{s.moveTarget}} by phone at {{s.movedAt}}</b></div></sc-if>
<sc-if value="{{s.kept}}" hint-placeholder-val="{{ true }}"><div role="status" aria-label="Session kept in Orrery Cloud" style="display: flex; align-items: center; gap: 8px; padding: 8px 12px; border-bottom: 1px solid var(--hair); background: var(--panel-2); font-size: 13px; color: var(--ink-2); flex-shrink: 0"><ds-icon name="cloud" size="sm" style="color: var(--ink-3)"></ds-icon><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px"><b style="font-weight: 600; color: var(--ink)">Node offline since {{s.offlineSince}}</b><span style="font-size: 12px; color: var(--ink-3)"><sc-if value="{{s.hasUnsynced}}" hint-placeholder-val="{{ true }}"><span style="color: var(--sem-attn)">{{s.unsynced}} not synced</span> · </sc-if>read-only</span></div><button onClick="{{s.moveToCloud}}" class="o-btn o-btn--outline" style="min-height: 44px">Move to cloud</button></div></sc-if>
<div style="flex: 1; overflow: auto; padding: 14px 14px 18px; display: flex; flex-direction: column; gap: 12px"><sc-for list="{{items}}" as="it" hint-placeholder-count="8">
<sc-if value="{{it.isMeta}}" hint-placeholder-val="{{ true }}"><div style="text-align: center; font: 11px var(--font-mono); color: var(--ink-4); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{it.text}}</div></sc-if>
<sc-if value="{{it.isUser}}" hint-placeholder-val="{{ true }}"><div style="align-self: flex-end; max-width: 88%; display: flex; flex-direction: column; gap: 3px"><div style="display: flex; gap: 6px; justify-content: flex-end; font: 11px var(--font-mono); color: var(--ink-4)"><span>{{it.via}}</span><span>{{it.time}}</span></div><div style="padding: 9px 12px; background: var(--panel-2); border: 1px solid var(--hair-2); border-radius: 8px; line-height: 22px"><sc-for list="{{it.parts}}" as="pt" hint-placeholder-count="3"><sc-if value="{{pt.isCode}}" hint-placeholder-val="{{ true }}"><code style="padding: 1px 5px; background: var(--panel-2); border-radius: 4px; color: var(--ink-2); font: 12.5px var(--font-mono)">{{pt.text}}</code></sc-if><sc-if value="{{pt.notCode}}" hint-placeholder-val="{{ true }}"><span>{{pt.text}}</span></sc-if></sc-for></div></div></sc-if>
<sc-if value="{{it.isAsst}}" hint-placeholder-val="{{ true }}"><div style="display: flex; flex-direction: column; gap: 3px"><div style="display: flex; align-items: center; gap: 6px; font: 11px var(--font-mono); color: var(--ink-4)"><span style="width: 14px; height: 14px; box-sizing: border-box; display: grid; place-items: center; border-radius: 4px; background: color-mix(in oklch, var(--tool-claude), transparent 84%); border: 1px solid color-mix(in oklch, var(--tool-claude), transparent 64%); color: var(--tool-claude); font-size: 8.7px; line-height: 8.7px">✳</span><span style="color: var(--ink-3)">claude · sonnet-4.6</span><span>{{it.time}}</span></div><div style="padding: 9px 12px; background: var(--panel); border: 1px solid var(--hair); border-radius: 8px; line-height: 22px"><sc-for list="{{it.parts}}" as="pt" hint-placeholder-count="3"><sc-if value="{{pt.isCode}}" hint-placeholder-val="{{ true }}"><code style="padding: 1px 5px; background: var(--panel-2); border-radius: 4px; color: var(--ink-2); font: 12.5px var(--font-mono)">{{pt.text}}</code></sc-if><sc-if value="{{pt.notCode}}" hint-placeholder-val="{{ true }}"><span>{{pt.text}}</span></sc-if></sc-for></div></div></sc-if>
<sc-if value="{{it.isReason}}" hint-placeholder-val="{{ true }}"><div style="display: flex; flex-direction: column; gap: 6px"><button onClick="{{it.toggle}}" style="align-self: flex-start; min-height: 32px; display: inline-flex; align-items: center; gap: 6px; padding: 0; border: 0; background: transparent; color: var(--ink-3); font: 13px var(--font-mono); cursor: pointer"><span>{{it.chev}}</span>{{it.label}}</button><sc-if value="{{it.open}}" hint-placeholder-val="{{ true }}"><div style="padding-left: 12px; border-left: 2px solid var(--hair); color: var(--ink-3); font-size: 14px; line-height: 22px">{{it.text}}</div></sc-if></div></sc-if>
<sc-if value="{{it.isEvent}}" hint-placeholder-val="{{ true }}"><div style="display: flex; align-items: center; gap: 7px; font: 12px var(--font-mono); color: {{it.color}}"><svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex-shrink: 0"><path d="M5 12h4m6 0h4M9 12a3 3 0 106 0 3 3 0 00-6 0z"></path></svg><span>{{it.text}}</span></div></sc-if>
<sc-if value="{{it.isTools}}" hint-placeholder-val="{{ true }}"><div style="flex-shrink: 0; background: var(--panel); border: 1px solid var(--hair); border-radius: 8px; overflow: hidden"><button onClick="{{it.toggle}}" class="o-item o-item--tap" style="width: 100%; border: 0; background: transparent; text-align: left"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex-shrink: 0"><path d="M4 5h16v14H4zM7 9l3 3-3 3M12 15h5"></path></svg><span style="font-weight: 500">{{it.title}}</span><span style="margin-left: auto; font: 12px var(--font-mono); color: var(--ink-4)">{{it.meta}}</span><span style="font: 13px var(--font-mono); color: var(--ink-4)">{{it.chev}}</span></button><sc-if value="{{it.open}}" hint-placeholder-val="{{ true }}"><div style="border-top: 1px solid var(--hair); padding: 6px 0"><sc-for list="{{it.rows}}" as="r" hint-placeholder-count="3"><div style="display: grid; grid-template-columns: 16px minmax(0, 1fr); gap: 2px 8px; padding: 5px 12px; font: 12.5px var(--font-mono)"><span style="color: {{r.gc}}; animation: {{r.anim}}">{{r.glyph}}</span><span style="color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis"><span style="color: var(--ink-3)">{{r.label}}</span> {{r.cmd}}</span><span></span><span style="color: var(--ink-4); font-size: 11.5px">{{r.meta}}</span></div></sc-for></div></sc-if></div></sc-if>
<sc-if value="{{it.isEdits}}" hint-placeholder-val="{{ true }}"><div style="flex-shrink: 0; background: var(--panel); border: 1px solid var(--hair); border-radius: 8px; overflow: hidden"><button onClick="{{it.toggle}}" class="o-item o-item--tap" style="width: 100%; border: 0; background: transparent; text-align: left"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex-shrink: 0"><path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5"></path></svg><span style="font-weight: 500">{{it.title}}</span><span style="font: 12px var(--font-mono); color: var(--code-add-ink)">{{it.add}}</span><span style="font: 12px var(--font-mono); color: var(--code-del-ink)">{{it.del}}</span><span style="margin-left: auto; font: 13px var(--font-mono); color: var(--ink-4)">{{it.chev}}</span></button><div style="border-top: 1px solid var(--hair); padding: 6px 0"><sc-for list="{{it.files}}" as="f" hint-placeholder-count="4"><div style="display: flex; align-items: center; gap: 8px; padding: 4px 12px; font: 12.5px var(--font-mono)"><span style="width: 5px; height: 5px; border-radius: 50%; background: var(--sem-change)"></span><span style="color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{f.name}}</span><span style="margin-left: auto; color: var(--code-add-ink)">{{f.add}}</span><span style="color: var(--code-del-ink)">{{f.del}}</span></div></sc-for></div><sc-if value="{{it.open}}" hint-placeholder-val="{{ true }}"><div style="border-top: 1px solid var(--hair); background: var(--well); padding: 6px 0; font: 11.5px/18px var(--font-mono); overflow-x: auto"><sc-for list="{{it.diff}}" as="d" hint-placeholder-count="6"><div style="padding: 0 12px; white-space: pre; background: {{d.bg}}; color: {{d.c}}">{{d.s}} {{d.text}}</div></sc-for></div></sc-if></div></sc-if>
<sc-if value="{{it.isConsent}}" hint-placeholder-val="{{ true }}"><div style="flex-shrink: 0; border: 1px solid var(--attn-line); border-radius: 8px; background: var(--panel); overflow: hidden"><div style="display: flex; align-items: center; gap: 8px; padding: 10px 12px; background: var(--attn-fill)"><ds-dot state="waiting" pulse=""></ds-dot><span style="font-size: 13px; font-weight: 500">{{it.title}}</span></div><div style="padding: 10px 12px; display: flex; flex-direction: column; gap: 10px"><div style="font: 13px/20px var(--font-mono); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{it.cmd}}</div><span style="font: 11px var(--font-mono); color: var(--ink-4)">{{it.key}} · asked on every screen</span><ds-button onClick="{{reviewConsent}}" variant="default" size="tap" block="">Review</ds-button></div></div></sc-if>
<sc-if value="{{it.isWorking}}" hint-placeholder-val="{{ true }}"><div style="display: flex; align-items: center; gap: 8px; font: 12.5px var(--font-mono); color: var(--ink-3)"><span style="animation: pulse 1.4s ease-in-out infinite"><span style="width: 14px; height: 14px; box-sizing: border-box; display: grid; place-items: center; border-radius: 4px; background: color-mix(in oklch, var(--tool-claude), transparent 84%); border: 1px solid color-mix(in oklch, var(--tool-claude), transparent 64%); color: var(--tool-claude); font-size: 8.7px; line-height: 8.7px">✳</span></span>working · {{it.text}}<span style="color: var(--accent-ink); animation: blink 1s steps(1) infinite">▋</span></div></sc-if>
<sc-if value="{{it.isChart}}" hint-placeholder-val="{{ false }}"><div role="img" aria-label="Flaky tests, last 20 runs: webhooks.retry 7, checkout.e2e 4, auth.refresh 2, search.index 1" style="flex-shrink: 0; background: var(--panel); border: 1px solid var(--hair); border-radius: 8px; overflow: hidden"><div style="display: flex; align-items: center; gap: 8px; padding: 10px 12px 6px; font-size: 14px"><ds-icon name="sparkle" size="sm" style="flex: none; color: var(--ink-3)"></ds-icon><span style="font-weight: 500">Flaky tests, last 20 runs</span><span style="margin-left: auto"><span style="display: inline-flex; align-items: center; gap: 5px; font: 10.5px var(--font-mono); color: var(--ink-4); white-space: nowrap"><b style="font-weight: 500; color: var(--ink-3)">agent</b>· session</span></span></div><div style="display: grid; grid-template-columns: max-content minmax(0, 1fr) max-content; gap: 8px 10px; align-items: center; padding: 6px 12px 12px; font: 12.5px var(--font-mono)"><span style="color: var(--ink-2)">webhooks.retry</span><span style="display: flex"><span style="width: 100%; height: 10px; border-radius: 0 4px 4px 0; background: var(--accent)"></span></span><span style="text-align: right; color: var(--ink-2)">7</span><span style="color: var(--ink-2)">checkout.e2e</span><span style="display: flex"><span style="width: 57.1%; height: 10px; border-radius: 0 4px 4px 0; background: var(--accent)"></span></span><span style="text-align: right; color: var(--ink-2)">4</span><span style="color: var(--ink-2)">auth.refresh</span><span style="display: flex"><span style="width: 28.6%; height: 10px; border-radius: 0 4px 4px 0; background: var(--accent)"></span></span><span style="text-align: right; color: var(--ink-2)">2</span><span style="color: var(--ink-2)">search.index</span><span style="display: flex"><span style="width: 14.3%; height: 10px; border-radius: 0 4px 4px 0; background: var(--accent)"></span></span><span style="text-align: right; color: var(--ink-2)">1</span></div></div></sc-if>
</sc-for></div>
<sc-if value="{{working}}" hint-placeholder-val="{{ true }}"><div style="display: flex; align-items: center; gap: 8px; padding: 6px 12px; border-top: 1px solid var(--hair); background: var(--panel-2); font-size: 13px; color: var(--ink-3)"><sc-if value="{{queued}}" hint-placeholder-val="{{ true }}"><span style="padding: 2px 8px; border-radius: 999px; border: 1px solid var(--hair); background: var(--panel); font: 12px var(--font-mono); color: var(--ink-2)">1 queued</span></sc-if><span>The agent is working</span><ds-button onClick="{{stop}}" variant="outline" icon="stop" style="margin-left: auto">Stop</ds-button></div></sc-if>
<div style="padding: 8px 10px 22px; background: var(--panel); border-top: 1px solid var(--hair); display: flex; flex-direction: column; gap: 6px; flex-shrink: 0">
<sc-if value="{{plOn}}" hint-placeholder-val="{{ false }}"><div aria-label="band · dock.band" style="border: 1px solid var(--hair); border-radius: 8px; background: var(--panel-2); overflow: hidden"><div style="display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; font-size: 13px; color: var(--ink-2)"><ds-dot state="running" pulse=""></ds-dot><span style="flex: 1; min-width: 0; font: 12px var(--font-mono); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">e2e running 4:05 · CI 2/4</span><span style="display: inline-flex; align-items: center; gap: 5px; font: 10.5px var(--font-mono); color: var(--ink-4); white-space: nowrap"><b style="font-weight: 500; color: var(--ink-3)">ci-watch</b>· config</span></div><div style="display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; border-top: 1px solid var(--hair); font-size: 13px; color: var(--ink-2)"><span style="flex: none; white-space: nowrap">staging deploy</span><span class="o-meter" style="--v: 62%; flex: 1 1 40px; min-width: 40px"></span><span style="flex: none; width: 40px; text-align: right; font: 12px var(--font-mono)">62%</span><span style="display: inline-flex; align-items: center; gap: 5px; font: 10.5px var(--font-mono); color: var(--ink-4); white-space: nowrap"><b style="font-weight: 500; color: var(--ink-3)">deploy-bot</b>· session</span></div></div><div style="display: flex; align-items: center; gap: 6px"><button type="button" onClick="{{openPl}}" aria-expanded="{{plSheetStr}}" aria-label="CI pane · ci-watch · open as a sheet" style="display: inline-flex; align-items: center; gap: 7px; height: 34px; padding: 0 13px 0 11px; border: 1px solid {{plChipBorder}}; border-radius: 999px; background: {{plChipBg}}; font: 13px var(--font-ui); color: var(--ink); white-space: nowrap; cursor: pointer"><span style="font: 14px/1 var(--font-mono); color: var(--ink-3)">◧</span>CI 2/4</button></div></sc-if>
<sc-if value="{{s.kept}}" hint-placeholder-val="{{ true }}"><label for="p-ro" class="sr-only">Message</label><input id="p-ro" disabled="" placeholder="read-only: build-box is offline" class="o-input o-input--tap"></sc-if><sc-if value="{{s.notKept}}" hint-placeholder-val="{{ true }}"><div style="display: flex; gap: 6px; align-items: center"><button onClick="{{openCommands}}" aria-label="Commands" class="o-btn o-btn--outline o-btn--icon" style="width: 44px; height: 44px; font: 600 17px var(--font-mono)">/</button><label for="p-msg" class="sr-only">Message</label><input id="p-msg" value="{{draft}}" onChange="{{onDraft}}" onKeyDown="{{onKey}}" placeholder="Steer the agent…" class="o-input o-input--tap" style="flex: 1; min-width: 0"><button onClick="{{send}}" aria-label="Send" class="o-btn o-btn--default o-btn--icon" style="width: 44px; height: 44px"><ds-icon name="arrow-right" size="lg"></ds-icon></button></div></sc-if>
<div style="display: flex; gap: 10px; padding: 0 4px; font: 11.5px var(--font-mono); color: var(--ink-4)"><span>ctx {{ctxLabel}}</span><span>{{s.tokens}} tok</span><span>{{s.cost}}</span><span style="margin-left: auto">also in {{s.where}}</span></div></div></sc-if>
<sc-if value="{{isMachines}}" hint-placeholder-val="{{ true }}"><header style="display: flex; align-items: center; gap: 6px; min-height: 56px; padding: 6px 6px 6px 8px; background: var(--panel); border-bottom: 1px solid var(--hair); flex-shrink: 0"><span style="width: 40px; display: grid; place-items: center"><ds-logo size="26" plate=""></ds-logo></span><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px"><h1 style="margin: 0; font-size: 17px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">Machines</h1><span style="font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{onlineLabel}}</span></div><button aria-label="Account" class="o-btn o-btn--ghost o-btn--icon" style="width: 44px; height: 44px"><ds-avatar name="N D" tone="1" size="lg"></ds-avatar></button></header>
<div style="flex: 1; overflow: auto"><div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">Yours</div></div>
<sc-for list="{{machines}}" as="m" hint-placeholder-count="3"><button onClick="{{m.open}}" style="width: 100%; display: flex; align-items: center; gap: 12px; min-height: 56px; padding: 6px 12px 6px 16px; border: 0; border-bottom: 1px solid var(--hair); background: transparent; color: var(--ink); font: 15px var(--font-ui); text-align: left; cursor: pointer"><ds-dot state="{{m.dot}}" pulse="{{m.pulse}}"></ds-dot><span style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px"><span style="display: flex; align-items: center; gap: 8px"><b style="font-weight: 500; color: {{m.nameColor}}">{{m.id}}</b><sc-if value="{{m.isInstance}}" hint-placeholder-val="{{ true }}"><span style="padding: 0 6px; border-radius: 999px; border: 1px solid var(--hair); font-size: 11px; color: var(--accent-ink)">instance</span></sc-if></span><span style="font-size: 13px; color: var(--ink-3)">{{m.sub}}</span></span><span style="font-size: 12px; color: {{m.stateColor}}">{{m.state}}</span><ds-icon name="chevron-right" size="md" style="color: var(--ink-4)"></ds-icon></button></sc-for>
<p style="margin: 16px; font-size: 13px; line-height: 21px; color: var(--ink-3)">Instances are billed monthly. Creating one, and editing extensions or providers, happens in Orrery Cloud on the web.</p></div><ds-tabbar label="Sections" style="flex-shrink: 0"><ds-tabbar-item value="sessions" icon="menu" onClick="{{goHome}}" selected="{{tabSessions.sel}}">Sessions</ds-tabbar-item><ds-tabbar-item value="machines" icon="monitor" onClick="{{goMachines}}" selected="{{tabMachines.sel}}">Machines</ds-tabbar-item><ds-tabbar-item value="settings" icon="settings" onClick="{{goSettings}}" selected="{{tabSettings.sel}}">Settings</ds-tabbar-item></ds-tabbar></sc-if>
<sc-if value="{{isMachine}}" hint-placeholder-val="{{ true }}"><header style="display: flex; align-items: center; gap: 6px; min-height: 56px; padding: 6px 6px 6px 8px; background: var(--panel); border-bottom: 1px solid var(--hair); flex-shrink: 0"><button onClick="{{goMachines}}" aria-label="Back" class="o-btn o-btn--ghost o-btn--icon" style="width: 44px; height: 44px"><ds-icon name="chevron-left" size="lg"></ds-icon></button><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px"><h1 style="margin: 0; font-size: 17px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{sel.id}}</h1><span style="font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{sel.os}} · {{sel.where}}</span></div><span style="margin-right: 10px; display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: {{sel.stateColor}}"><ds-dot state="{{sel.dot}}" pulse="{{sel.pulse}}"></ds-dot>{{sel.state}}</span></header>
<div style="flex: 1; overflow: auto"><div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">Machine</div></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Size</span><span style="margin-left: auto; color: var(--ink-2); ">{{sel.size}}</span></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Up</span><span style="margin-left: auto; color: var(--ink-2); ">{{sel.up}}</span></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Latency</span><span style="margin-left: auto; color: var(--ink-2); font: 13px var(--font-mono)">{{sel.latency}}</span></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Node</span><span style="margin-left: auto; color: var(--ink-2); font: 13px var(--font-mono)">orrery {{sel.node}}</span></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Providers</span><span style="margin-left: auto; color: var(--ink-2); ">{{sel.providers}}</span></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Repos</span><span style="margin-left: auto; color: var(--ink-2); font: 13px var(--font-mono)">{{sel.repos}}</span></div>
<div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">Sessions</div></div><sc-for list="{{selSessions}}" as="x" hint-placeholder-count="1"><button onClick="{{x.open}}" style="width: 100%; display: flex; align-items: center; gap: 12px; min-height: 64px; padding: 8px 12px 8px 16px; border: 0; border-bottom: 1px solid var(--hair); background: transparent; color: var(--ink); font: 15px var(--font-ui); text-align: left; cursor: pointer"><ds-dot state="{{x.dot}}" pulse="{{x.pulse}}"></ds-dot><span style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px"><span style="display: flex; align-items: center; gap: 8px"><b style="font-weight: 500">{{x.id}}</b><span style="font-size: 12px; color: {{x.stateColor}}">{{x.label}}</span></span><span style="font-size: 13px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{{x.preview}}</span><span style="font: 12px var(--font-mono); color: var(--ink-4)">{{x.short}} · {{x.machine}} · {{x.agent}}</span></span><span style="font: 12px var(--font-mono); color: var(--ink-4)">{{x.last}}</span><ds-icon name="chevron-right" size="md" style="color: var(--ink-4)"></ds-icon></button></sc-for><sc-if value="{{selEmpty}}" hint-placeholder-val="{{ true }}"><p style="margin: 8px 16px; font-size: 14px; color: var(--ink-3)">No sessions on this machine.</p></sc-if>
<div style="padding: 16px; display: flex; flex-direction: column; gap: 8px"><ds-button onClick="{{openNew}}" variant="outline" size="tap" block="">+ New session here</ds-button></div></div><ds-tabbar label="Sections" style="flex-shrink: 0"><ds-tabbar-item value="sessions" icon="menu" onClick="{{goHome}}" selected="{{tabSessions.sel}}">Sessions</ds-tabbar-item><ds-tabbar-item value="machines" icon="monitor" onClick="{{goMachines}}" selected="{{tabMachines.sel}}">Machines</ds-tabbar-item><ds-tabbar-item value="settings" icon="settings" onClick="{{goSettings}}" selected="{{tabSettings.sel}}">Settings</ds-tabbar-item></ds-tabbar></sc-if>
<sc-if value="{{isSettings}}" hint-placeholder-val="{{ true }}"><header style="display: flex; align-items: center; gap: 6px; min-height: 56px; padding: 6px 6px 6px 8px; background: var(--panel); border-bottom: 1px solid var(--hair); flex-shrink: 0"><span style="width: 40px; display: grid; place-items: center"><ds-logo size="26" plate=""></ds-logo></span><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px"><h1 style="margin: 0; font-size: 17px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">Settings</h1><span style="font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis">narut · Pro</span></div><button aria-label="Account" class="o-btn o-btn--ghost o-btn--icon" style="width: 44px; height: 44px"><ds-avatar name="N D" tone="1" size="lg"></ds-avatar></button></header>
<div style="flex: 1; overflow: auto"><div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">Notify me when</div></div>
<sc-for list="{{notif}}" as="n" hint-placeholder-count="4"><div style="display: flex; align-items: center; gap: 12px; min-height: 52px; padding: 0 16px; border-bottom: 1px solid var(--hair)"><span style="flex: 1">{{n.label}}</span><ds-switch onClick="{{n.toggle}}" checked="{{n.sw}}" aria-label="Toggle" style="flex-shrink: 0"></ds-switch></div></sc-for>
<div style="display: flex; align-items: center; gap: 12px; min-height: 52px; padding: 0 16px; border-bottom: 1px solid var(--hair)"><span style="flex: 1; display: flex; flex-direction: column"><span>Quiet hours</span><span style="font-size: 12px; color: var(--ink-3)">22:00 – 08:00 · Needs you still comes through</span></span><ds-switch onClick="{{toggleQuiet}}" checked="{{quietSw}}" aria-label="Toggle" style="flex-shrink: 0"></ds-switch></div>
<div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">Theme</div></div><div class="o-seg o-seg--block o-seg--tap" role="radiogroup" aria-label="Theme" style="margin: 0 16px"><sc-for list="{{themes}}" as="t" hint-placeholder-count="3"><button role="radio" onClick="{{t.pick}}" aria-checked="{{t.on}}" class="o-seg__opt">{{t.label}}</button></sc-for></div>
<div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">Instances &amp; billing</div></div><sc-for list="{{instances}}" as="m" hint-placeholder-count="1"><div style="display: flex; align-items: center; gap: 10px; min-height: 48px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><ds-dot state="{{m.dot}}" pulse="{{m.pulse}}"></ds-dot><span style="font-weight: 500">{{m.id}}</span><span style="margin-left: auto; font: 13px var(--font-mono); color: var(--accent-ink)">{{m.price}}</span></div></sc-for><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 13px; color: var(--ink-3)"><span>Next invoice Nov 1</span><span style="margin-left: auto; font: 500 13px var(--font-mono); color: var(--ink)">{{monthlyLabel}}</span></div><div style="padding: 18px 16px 8px"><div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--ink-3)">This device</div></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Relay</span><span style="margin-left: auto; color: var(--ink-2); font: 13px var(--font-mono)">relay.example.dev</span></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Encryption</span><span style="margin-left: auto; color: var(--ink-2); ">end to end</span></div><div style="display: flex; align-items: center; min-height: 44px; padding: 0 16px; border-bottom: 1px solid var(--hair); font-size: 15px"><span style="color: var(--ink-3)">Paired</span><span style="margin-left: auto; color: var(--ink-2); ">Oct 11 · iPhone</span></div>
<div style="padding: 16px"><ds-button variant="destructive" size="tap" block="">Sign out of this device</ds-button></div></div><ds-tabbar label="Sections" style="flex-shrink: 0"><ds-tabbar-item value="sessions" icon="menu" onClick="{{goHome}}" selected="{{tabSessions.sel}}">Sessions</ds-tabbar-item><ds-tabbar-item value="machines" icon="monitor" onClick="{{goMachines}}" selected="{{tabMachines.sel}}">Machines</ds-tabbar-item><ds-tabbar-item value="settings" icon="settings" onClick="{{goSettings}}" selected="{{tabSettings.sel}}">Settings</ds-tabbar-item></ds-tabbar></sc-if>
<sc-if value="{{anySheet}}" hint-placeholder-val="{{ true }}"><button onClick="{{closeSheet}}" aria-label="Close sheet" class="o-scrim o-scrim--local" style="z-index: 4; border: 0; padding: 0; cursor: pointer"></button></sc-if>
<sc-if value="{{sheetConsent}}" hint-placeholder-val="{{ true }}"><div class="o-sheet" role="dialog" style="position: absolute; left: 0; right: 0; bottom: 0; z-index: 5"><div class="o-sheet__body"><div style="display: flex; align-items: center; gap: 8px"><ds-icon name="shield" size="md" style="color: var(--sem-attn)"></ds-icon><span style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: var(--sem-attn)">Run a command?</span><button onClick="{{closeSheet}}" aria-label="Close" class="o-btn o-btn--ghost o-btn--icon" style="width: 36px; height: 36px; margin-left: auto"><ds-icon name="x" size="md"></ds-icon></button></div>
<div style="display: flex; flex-direction: column; gap: 4px"><h2 style="margin: 0; font-size: 20px; font-weight: 600; line-height: 26px">{{cs.title}}</h2><span style="font-size: 13px; color: var(--ink-3)">cloud-orrery-1 · agent main · 40s ago</span></div>
<div style="padding: 10px 12px; border-radius: 5px; background: var(--well); border: 1px solid var(--hair); font: 13.5px/20px var(--font-mono)">{{cs.cmd}}<div style="font-size: 12px; color: var(--ink-4)">{{cs.detail}}</div></div>
<p style="margin: 0; font: 12px var(--font-mono); color: var(--ink-4)">{{cs.key}}</p>
<div style="display: flex; flex-direction: column; gap: 8px"><ds-button onClick="{{cs.allow}}" variant="default" size="tap" block="">Allow once</ds-button><ds-button onClick="{{cs.always}}" variant="outline" size="tap" block="">{{cs.alwaysLabel}}</ds-button><ds-button onClick="{{cs.deny}}" variant="destructive" size="tap" block="">Deny</ds-button></div>
<p style="margin: 0; text-align: center; font-size: 12px; color: var(--ink-4)">Also asked in the ADE. The first answer wins.</p></div></div></sc-if>
<sc-if value="{{sheetInfo}}" hint-placeholder-val="{{ true }}"><div class="o-sheet" role="dialog" style="position: absolute; left: 0; right: 0; bottom: 0; z-index: 5"><div class="o-sheet__body"><div style="display: flex; align-items: center; gap: 8px"><ds-dot state="{{s.dot}}" pulse="{{s.pulse}}"></ds-dot><b style="font-size: 17px; font-weight: 600">{{s.id}}</b><button onClick="{{closeSheet}}" aria-label="Close" class="o-btn o-btn--ghost o-btn--icon" style="width: 36px; height: 36px; margin-left: auto"><ds-icon name="x" size="md"></ds-icon></button></div>
<div style="display: flex; flex-direction: column; gap: 8px"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Agents</div><div style="display: flex; align-items: center; gap: 8px"><span style="width: 14px; height: 14px; box-sizing: border-box; display: grid; place-items: center; border-radius: 4px; background: color-mix(in oklch, var(--tool-claude), transparent 84%); border: 1px solid color-mix(in oklch, var(--tool-claude), transparent 64%); color: var(--tool-claude); font-size: 8.7px; line-height: 8.7px">✳</span><ds-dot state="{{s.dot}}" pulse="{{s.pulse}}"></ds-dot><span style="font-weight: 500">main</span><span style="margin-left: auto; font: 12px var(--font-mono); color: var(--ink-4)">{{s.model}}</span></div><div style="display: flex; align-items: center; gap: 8px; padding-left: 16px; color: var(--ink-3)"><span style="color: var(--ink-4)">└</span><span style="width: 14px; height: 14px; box-sizing: border-box; display: grid; place-items: center; border-radius: 4px; background: color-mix(in oklch, var(--tool-claude), transparent 84%); border: 1px solid color-mix(in oklch, var(--tool-claude), transparent 64%); color: var(--tool-claude); font-size: 8.7px; line-height: 8.7px">✳</span>test-writer<span style="margin-left: auto; font: 12px var(--font-mono); color: var(--ink-4)">done · 2m</span></div></div>
<div style="display: flex; flex-direction: column; gap: 8px"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Context</div><div class="o-meter" style="--v: {{ctxW}}"></div><div style="display: flex; font: 12.5px var(--font-mono); color: var(--ink-3)"><span>{{ctxLabel}} · {{s.tokens}} tok</span><span style="margin-left: auto">{{s.cost}}</span></div></div>
<div style="display: flex; flex-direction: column; gap: 6px"><div style="display: flex; align-items: center"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Live changes · 4 files</div><span style="margin-left: auto; font: 11px var(--font-mono); color: var(--sem-live)">{{liveLabel}}</span><div class="o-seg o-seg--xs" role="radiogroup" aria-label="File list layout" style="margin-left: 6px"><button role="radio" aria-checked="true" class="o-seg__opt" title="Tree view"><ds-icon name="git-branch" size="sm"></ds-icon></button><button role="radio" aria-checked="false" class="o-seg__opt" title="Flat view"><ds-icon name="menu" size="sm"></ds-icon></button></div></div><div style="display: flex; gap: 8px; font: 12.5px var(--font-mono)"><span style="color: var(--ink-2)">api/routes/users.rs</span><span style="margin-left: auto; color: var(--code-add-ink)">+88</span><span style="color: var(--code-del-ink)"></span></div><div style="display: flex; gap: 8px; font: 12.5px var(--font-mono)"><span style="color: var(--ink-2)">api/routes/sessions.rs</span><span style="margin-left: auto; color: var(--code-add-ink)">+71</span><span style="color: var(--code-del-ink)"></span></div><div style="display: flex; gap: 8px; font: 12.5px var(--font-mono)"><span style="color: var(--ink-2)">api/routes/billing.rs</span><span style="margin-left: auto; color: var(--code-add-ink)">+43</span><span style="color: var(--code-del-ink)"></span></div><div style="display: flex; gap: 8px; font: 12.5px var(--font-mono)"><span style="color: var(--ink-2)">api/routes.rs</span><span style="margin-left: auto; color: var(--code-add-ink)">+12</span><span style="color: var(--code-del-ink)">−97</span></div></div>
<div style="display: flex; flex-direction: column; gap: 6px"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Open in</div><span style="font-size: 14px; color: var(--ink-2)">{{s.where}} · this phone</span></div></div></div></sc-if>
<sc-if value="{{sheetCtx}}" hint-placeholder-val="{{ true }}"><div class="o-sheet" role="dialog" aria-label="Context" style="position: absolute; left: 0; right: 0; bottom: 0; z-index: 5"><div class="o-sheet__body"><div style="display: flex; align-items: center"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Context · 40% of 200k</div><button onClick="{{closeSheet}}" aria-label="Close" class="o-btn o-btn--ghost o-btn--icon" style="width: 36px; height: 36px; margin-left: auto"><ds-icon name="x" size="md"></ds-icon></button></div><div class="ctx"><div class="ctx-bar"><i style="width:0.2%;background:var(--ink)"></i><i style="width:0.75%;background:var(--sem-change)"></i><i style="width:0.8%;background:var(--sem-live)"></i><i style="width:0.25%;background:var(--sem-attn)"></i><i style="width:2.55%;background:var(--accent-ink)"></i><i style="width:26.1%;background:var(--sem-add)"></i><i style="width:9.35%;background:var(--ink-2)"></i></div><div class="ctx-row"><i style="background:var(--ink)"></i><span>base</span><span>0.4k</span></div><div class="ctx-row"><i style="background:var(--sem-change)"></i><span>instructions</span><span>1.5k</span></div><div class="ctx-row"><i style="background:var(--sem-live)"></i><span>tools</span><span>1.6k</span></div><div class="ctx-row"><i style="background:var(--sem-attn)"></i><span>skill index</span><span>0.5k</span></div><div class="ctx-row"><i style="background:var(--accent-ink)"></i><span>loaded</span><span>5.1k</span></div><div class="ctx-row"><i style="background:var(--sem-add)"></i><span>results</span><span>52.2k</span></div><div class="ctx-row"><i style="background:var(--ink-2)"></i><span>messages</span><span>18.7k</span></div><div class="ctx-row"><i style="background:var(--ink-4)"></i><span>free</span><span>120.0k</span></div><div class="ctx-more">AGENTS.md · src/api/AGENTS.md<br>skill review-checklist · 2 tools loaded<br>12 results cleared · 34k freed<br>top: Orrery's · compaction at 95%</div></div></div></div></sc-if>
<sc-if value="{{sheetCommands}}" hint-placeholder-val="{{ true }}"><div class="o-sheet" role="dialog" style="position: absolute; left: 0; right: 0; bottom: 0; z-index: 5"><div class="o-sheet__body"><div style="display: flex; align-items: center"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Commands</div><button onClick="{{closeSheet}}" aria-label="Close" class="o-btn o-btn--ghost o-btn--icon" style="width: 36px; height: 36px; margin-left: auto"><ds-icon name="x" size="md"></ds-icon></button></div>
<div style="display: flex; flex-direction: column"><sc-for list="{{cmds}}" as="c" hint-placeholder-count="5"><button onClick="{{c.pick}}" style="display: flex; align-items: center; gap: 12px; min-height: 52px; padding: 0 4px; border: 0; border-bottom: 1px solid var(--hair); background: transparent; color: var(--ink); font: 15px var(--font-ui); text-align: left; cursor: pointer"><span style="width: 84px; font: 14px var(--font-mono); color: var(--accent-ink)">{{c.name}}</span><span style="color: var(--ink-3); font-size: 14px">{{c.desc}}</span></button></sc-for></div></div></div></sc-if>
<sc-if value="{{sheetPl}}" hint-placeholder-val="{{ false }}"><div class="o-sheet" role="dialog" aria-label="pane.right · layout.panes.right · ci-watch" style="position: absolute; left: 0; right: 0; bottom: 0; z-index: 5"><div class="o-sheet__body"><div style="display: flex; align-items: flex-start; gap: 6px"><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; padding-top: 4px"><b style="font-size: 17px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">CI · feat/retry-webhooks</b><span style="display: inline-flex; align-items: center; gap: 5px; font: 10.5px var(--font-mono); color: var(--ink-4); white-space: nowrap"><b style="font-weight: 500; color: var(--ink-3)">ci-watch</b><span style="display: inline-flex; align-items: center; height: 16px; padding: 0 5px; border-radius: 4px; box-shadow: inset 0 0 0 1px var(--hair-2); font-size: 10.5px; color: var(--ink-3)">resident</span>· config</span></div><button type="button" aria-label="Move, Hide always, Save to config: each writes config" class="o-btn o-btn--ghost o-btn--icon" style="width: 36px; height: 36px"><ds-icon name="more" size="md"></ds-icon></button><button type="button" onClick="{{closeSheet}}" aria-label="Close the sheet · the chip stays" class="o-btn o-btn--ghost o-btn--icon" style="width: 36px; height: 36px"><ds-icon name="x" size="md"></ds-icon></button></div>
<div style="display: flex; flex-direction: column"><div style="display: flex; align-items: center; gap: 10px; min-height: 44px; border-bottom: 1px solid var(--hair); font: 14px var(--font-mono); color: var(--ink-2)"><span style="width: 16px; flex: none; text-align: center; color: var(--sem-add)">✓</span>lint<span style="margin-left: auto; color: var(--ink-4)">0:42</span></div><div style="display: flex; align-items: center; gap: 10px; min-height: 44px; border-bottom: 1px solid var(--hair); font: 14px var(--font-mono); color: var(--ink-2)"><span style="width: 16px; flex: none; text-align: center; color: var(--sem-add)">✓</span>unit<span style="margin-left: auto; color: var(--ink-4)">3:10</span></div><div style="display: flex; align-items: center; gap: 10px; min-height: 44px; border-bottom: 1px solid var(--hair); font: 14px var(--font-mono); color: var(--ink-2)"><span style="width: 16px; flex: none; text-align: center; color: var(--sem-live)">●</span>e2e<span style="margin-left: auto; color: var(--ink-4)">running 4:05</span></div><div style="display: flex; align-items: center; gap: 10px; min-height: 44px; border-bottom: 1px solid var(--hair); font: 14px var(--font-mono); color: var(--ink-2)"><span style="width: 16px; flex: none; text-align: center; color: var(--sem-del)">✗</span>preview-deploy<span style="margin-left: auto; color: var(--ink-4)">failed</span></div></div>
<div style="display: flex; gap: 8px"><button type="button" class="o-btn o-btn--outline o-btn--tap" style="flex: 1">Move<ds-icon name="chevron-down" size="sm" style="flex: none"></ds-icon></button><button type="button" class="o-btn o-btn--ghost o-btn--tap" style="flex: 1">Hide always</button></div>
<p style="margin: 0; text-align: center; font: 11.5px/1.5 var(--font-mono); color: var(--ink-4)">Move and Hide always write config · ✕ closes the sheet, the chip stays</p></div></div></sc-if>
<sc-if value="{{sheetNew}}" hint-placeholder-val="{{ true }}"><div class="o-sheet" role="dialog" style="position: absolute; left: 0; right: 0; bottom: 0; z-index: 5"><div class="o-sheet__body"><div style="display: flex; align-items: center"><b style="font-size: 17px; font-weight: 600">New session</b><button onClick="{{closeSheet}}" aria-label="Close" class="o-btn o-btn--ghost o-btn--icon" style="width: 36px; height: 36px; margin-left: auto"><ds-icon name="x" size="md"></ds-icon></button></div>
<div style="display: flex; flex-direction: column; gap: 8px"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Repository</div><div style="display: flex; flex-wrap: wrap; gap: 8px"><sc-for list="{{repoChoices}}" as="r" hint-placeholder-count="3"><button onClick="{{r.pick}}" class="o-chip" aria-selected="{{r.on}}" style="min-height: var(--ctl-h-lg); padding: 0 12px; font-size: var(--fs-body); cursor: pointer"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex-shrink: 0"><path d="M6 3h11a1 1 0 011 1v16l-3-2-3 2-3-2-3 2V4a1 1 0 011-1zM9 7h6"></path></svg>{{r.short}}</button></sc-for></div></div>
<div style="display: flex; flex-direction: column; gap: 8px"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Run on</div><div style="display: flex; flex-wrap: wrap; gap: 8px"><sc-for list="{{whereChoices}}" as="w" hint-placeholder-count="2"><button onClick="{{w.pick}}" class="o-chip" aria-selected="{{w.on}}" style="min-height: var(--ctl-h-lg); padding: 0 12px; font-size: var(--fs-body); cursor: pointer"><sc-if value="{{w.isInstance}}" hint-placeholder-val="{{ true }}"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex-shrink: 0"><path d="M7 18h10a4 4 0 00.5-7.97A6 6 0 006.1 9.5 4.25 4.25 0 007 18z"></path></svg></sc-if><ds-dot state="{{w.dot}}" pulse="{{w.pulse}}"></ds-dot>{{w.id}}</button></sc-for></div><span style="font-size: 12px; color: var(--ink-4)">An instance runs it in a container from the universal image; your computer runs it in a worktree.</span></div>
<div style="display: flex; flex-direction: column; gap: 8px"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Agent</div><ds-seg value="main" block="" size="tap" label="Agent"><ds-seg-opt value="main">main</ds-seg-opt><ds-seg-opt value="reviewer">reviewer</ds-seg-opt><ds-seg-opt value="docs">docs</ds-seg-opt></ds-seg></div>
<div style="display: flex; flex-direction: column; gap: 8px"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">Profile</div><ds-seg value="default" block="" size="tap" label="Profile"><ds-seg-opt value="default">default</ds-seg-opt><ds-seg-opt value="work">work</ds-seg-opt></ds-seg></div>
<div style="display: flex; flex-direction: column; gap: 8px"><div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4)">First message</div><label for="p-new" class="sr-only">First message</label><textarea id="p-new" rows="3" class="o-textarea" style="resize: none; font-size: var(--fs-phone)">Add rate limiting to the public API routes.</textarea></div>
<ds-button onClick="{{startNew}}" variant="default" size="tap" block="">Start session</ds-button></div></div></sc-if>
<sc-if value="{{hasToast}}" hint-placeholder-val="{{ true }}"><ds-toast tone="ok" persistent="" style="position: absolute; left: 12px; right: 12px; bottom: 96px; z-index: 6">{{toast}}</ds-toast></sc-if>
</div>
`;

ds.define('ds-phone-prototype', proto.element({
  template,
  Logic: Component,
  props: {"start":{"editor":"enum","options":["boot","home","push","consent","waiting","details","pushconsent","answered","chat","info","commands","newsession","machines","machine","settings","placements","placements-sheet"],"default":"boot","section":"Prototype"},"still":{"editor":"boolean","default":false,"section":"Prototype"}},
  css: ['../design-system/components/phone-prototype.css'],
}));
});
