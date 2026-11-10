// <genui-rail> — Agent mode's sessions, Orrery's and other agents' through ACP (platform decision 0035): who runs
// each, an "external" badge, and the cost or "not reported". Inside an .o-sidebar.
(self.DS = self.DS || []).push(function (ds) {
  const DOT = { working: 'running', 'needs-you': 'waiting', idle: 'idle' };
  const PILL = { working: 'Working', 'needs-you': 'Needs you', idle: 'Idle' };

  class Rail extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('../design-system/layout.css'), ds.css('shared/components/genui.css')];
    static attributes = ['current'];

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const cur = this.attr('current') || g.current.value;
      return ds.html`<div class="o-sidebar__head"><b>Sessions</b><span class="o-topbar__spacer"></span>
          <button type="button" class="o-btn o-btn--outline o-btn--sm new">New session</button></div>
        <div class="o-sidebar__section"><ul class="sessions">${g.sessions.map((s) => ds.html`<li>
          <button type="button" class="sess" data-id="${s.id}" aria-current="${s.id === cur ? 'true' : 'false'}">
            <span class="o-dot o-dot--${DOT[s.state]} ${s.state === 'working' ? 'o-dot--pulse' : ''}" aria-hidden="true"></span>
            <span class="sess-title">${s.title}</span>
            <span class="o-pill o-pill--nodot o-pill--${DOT[s.state]}">${PILL[s.state]}</span>
            <span class="sess-who">${s.agent}${s.via ? ` · ${s.via}` : ''} · ${s.machine}${s.external
              ? ds.html`<span class="o-badge o-badge--change" title="Its own tools run outside Orrery's rules">external</span>` : ''}</span>
            <span class="sess-cost ${s.cost === 'not reported' ? 'nr' : ''}">${s.cost}</span>
          </button></li>`)}</ul></div>
        <div class="o-sidebar__foot">${g.sessions.length} sessions · 2 through ACP</div>`;
    }

    rendered() {
      const g = ds.use('genui');
      if (!g) return;
      if (this.attr('current') === null) this.shadowRoot.querySelectorAll('.sess').forEach((b) => b.addEventListener('click', () => { g.current.value = b.dataset.id; }));
      this.$('.new').addEventListener('click', () => { g.newOpen.value = true; });
    }
  }
  ds.define('genui-rail', Rail);
});
