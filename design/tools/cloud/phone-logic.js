class Component extends DCLogic {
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
  /*SHARED*/

  renderVals() {
    const st = this.st();
    const sessions = this.sessions(st);
    const machines = this.machines(st);
    const sess = sessions.find((x) => x.id === st.sid) || sessions[0];
    const scr = st.screen;
    const go = (screen, extra) => () => this.set(Object.assign({ screen: screen, sheet: '', push: false }, extra || {}));
    const send = () => {
      const s = this.st(); const v = (s.draft || '').trim(); if (!v || v === '/') return;
      const sent = Object.assign({}, s.sent); sent[s.sid] = (sent[s.sid] || []).concat([v]);
      this.set({ sent: sent, draft: '', sheet: '' });
    };
    const preview = (x) => {
      if (x.id !== 'api-refactor') return { 'docs-platform': 'Writing docs/plans/03-cloud.md', 'kouji-ui-tabs': 'Left 2 review comments on keyboard support' }[x.id] || 'Reading the repository';
      if (st.consent === 'pending') return 'Wants to run pnpm add -D supertest';
      if (st.consent === 'denied') return 'Tests written, not run (install denied)';
      if (st.run < 2) return 'Installing and running the tests…';
      if (st.consent2 === 'pending') return '18/18 pass · wants to push and open a PR';
      return st.pushed ? 'Pushed · PR #142 open' : 'Done · push denied, branch kept';
    };
    const sView = (x) => Object.assign({}, x, this.dotOf(x.state), {
      stateColor: this.hue(x.state) === 'transparent' ? '#8a8b8c' : this.hue(x.state), short: x.repo.split('/')[1],
      anim: x.state === 'running' ? 'pulse 1.4s ease-in-out infinite' : (x.state === 'waiting' ? 'pulse 1.1s ease-in-out infinite' : 'none'),
      preview: preview(x), onInstance: machines.some((m) => m.id === x.machine && m.kind === 'instance'),
      open: () => this.set({ screen: 'chat', sid: x.id, sheet: '', push: false }),
    });
    const mView = (m) => Object.assign({}, m, this.dotOf(m.presence), {
      isInstance: m.kind === 'instance', isOffline: m.presence === 'offline', repoList: m.repos.join(', ') || '—',
      state: { online: 'online', needs: 'needs you', offline: 'offline' }[m.presence], stateColor: { online: '#3fb6c4', needs: '#d9a441', offline: '#68696b' }[m.presence],
      nameColor: m.presence === 'offline' ? '#8a8b8c' : '#dee0e2', sub: (m.kind === 'instance' ? m.size.split(' · ')[0] + ' · ' + m.price : m.os) + ' · ' + (m.presence === 'offline' ? m.up : m.sessions + (m.sessions === 1 ? ' session' : ' sessions')),
      open: () => this.set({ screen: 'machine', sel: m.id }),
      selected: st.newWhere === m.id, border: st.newWhere === m.id ? 'rgba(168,85,247,.45)' : '#353739', bg: st.newWhere === m.id ? 'rgba(168,85,247,.12)' : 'transparent', color: st.newWhere === m.id ? '#c39afc' : '#b0b1b3', pick: () => this.set({ newWhere: m.id }),
    });
    const its = this.items(st, sess.id);
    const working = its.some((x) => x.isWorking);
    const pendingItem = its.find((x) => x.isConsent);
    const wrap = (fn) => () => { fn(); this.set({ sheet: '', screen: 'chat', sid: 'api-refactor', push: false }); };
    const cs = pendingItem ? { title: pendingItem.title, cmd: pendingItem.cmd, detail: pendingItem.detail, key: pendingItem.key, alwaysLabel: pendingItem.alwaysLabel, allow: wrap(pendingItem.allow), always: wrap(pendingItem.always), deny: wrap(pendingItem.deny) } : null;
    const stages = ['Connecting to the relay', 'Verifying this device', 'Opening the session stream', 'Loading 3 sessions', 'Ready'];
    const sel = machines.find((m) => m.id === st.sel) || machines[0];
    const tab = (id, active) => ({ color: active ? '#c39afc' : '#8a8b8c', bar: active ? 'block' : 'none' });
    const cmds = [['/model', 'Switch the model for this session'], ['/compact', 'Summarise the thread to free context'], ['/agents', 'Show the agent tree'], ['/stop', 'End the turn; the session stays'], ['/review', 'Ask reviewer to read the changes']]
      .filter((c) => !st.draft || st.draft === '/' || c[0].indexOf(st.draft) === 0)
      .map((c) => ({ name: c[0], desc: c[1], pick: () => this.set({ draft: c[0] + ' ', sheet: '' }) }));
    const needs = sessions.some((x) => x.state === 'waiting');
    const active = sessions.filter((x) => x.state !== 'done').map(sView);
    const earlier = sessions.filter((x) => x.state === 'done').map(sView);
    const instances = machines.filter((m) => m.kind === 'instance');
    const monthly = instances.reduce((n, m) => n + (parseInt(m.price.replace(/\D/g, ''), 10) || 0), 0);
    const repoChoices = ['kouji-dev/orrery', 'kouji-dev/kouji-ui', 'kouji-dev/landing'].map((r) => ({ id: r, short: r.split('/')[1], selected: st.newRepo === r, border: st.newRepo === r ? 'rgba(168,85,247,.45)' : '#353739', bg: st.newRepo === r ? 'rgba(168,85,247,.12)' : 'transparent', color: st.newRepo === r ? '#c39afc' : '#b0b1b3', pick: () => this.set({ newRepo: r }) }));
    const whereChoices = machines.filter((m) => m.presence !== 'offline').map(mView);
    return {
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
      sheetConsent: st.sheet === 'consent' && !!cs, sheetInfo: st.sheet === 'info', sheetCommands: st.sheet === 'commands', sheetNew: st.sheet === 'new', anySheet: !!st.sheet && !(st.sheet === 'consent' && !cs),
      cmds: cmds,
      ctxW: sess.ctx + '%', ctxLabel: sess.ctx + '%', liveLabel: st.pushed ? 'pushed · PR #142' : 'live from ' + sess.machine,
      openNew: () => this.set({ sheet: 'new' }), repoChoices: repoChoices, whereChoices: whereChoices, newAgent: st.newAgent,
      startNew: () => { const s = this.st(); const id = 'session-' + (s.created.length + 1); this.set({ created: s.created.concat([{ id: id, repo: s.newRepo, machine: s.newWhere, agent: s.newAgent, prompt: 'Add rate limiting to the public API routes.' }]), sheet: '', screen: 'chat', sid: id }); },
      machines: machines.map(mView), sel: mView(sel), selSessions: sessions.filter((x) => x.machine === sel.id).map(sView), selEmpty: !sessions.some((x) => x.machine === sel.id),
      instances: instances.map(mView), hasInstances: instances.length > 0, monthlyLabel: '$' + monthly + '/mo',
      notif: ['needs', 'done', 'failed', 'digest'].map((id) => ({ label: { needs: 'A session needs you', done: 'A session finished', failed: 'A session failed', digest: 'Daily digest at 9:00' }[id], tg: st.notif[id] ? '#b082f7' : '#444548', knob: st.notif[id] ? '15px' : '0px', toggle: () => { const x = Object.assign({}, this.st().notif); x[id] = !x[id]; this.set({ notif: x }); } })),
      quietTg: st.quiet ? '#b082f7' : '#444548', quietKnob: st.quiet ? '15px' : '0px', toggleQuiet: () => this.set({ quiet: !this.st().quiet }),
      themes: ['graphite', 'paper', 'system'].map((t) => ({ label: t[0].toUpperCase() + t.slice(1), bg: st.theme === t ? '#232427' : 'transparent', shadow: st.theme === t ? '0 0 0 1px #444548' : 'none', color: st.theme === t ? '#dee0e2' : '#8a8b8c', pick: () => this.set({ theme: t }) })),
      hasToast: !!st.toast, toast: st.toast,
    };
  }
}
