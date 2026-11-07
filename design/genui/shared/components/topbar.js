// <genui-topbar> — the session's header (.o-topbar): where, who runs it, the left pane's toggle, context and cost.
(self.DS = self.DS || []).push(function (ds) {
  class Topbar extends ds.Base {
    static styles = [ds.css('../system/components.css'), ds.css('../system/layout.css'), ds.css('shared/components/genui.css')];
    static attributes = ['session'];

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const s = g.sessions.find((x) => x.id === (this.attr('session') || g.current.value)) || g.sessions[0];
      const left = g.mods.filter((m) => m.place === 'pane.left');
      return ds.html`<div class="o-topbar">
        <button type="button" class="o-btn o-btn--outline o-btn--sm lp" aria-pressed="${g.leftOpen.value ? 'true' : 'false'}"
          title="pane.left holds ${left.map((m) => m.title).join(' and ')}">Left pane · ${left.length}</button>
        <span class="num">${s.external ? s.machine : "orrery · feat/mods"}</span>
        <span class="o-topbar__title">${s.title}</span>
        <span class="o-badge ${s.external ? 'o-badge--change' : 'o-badge--neutral'}" title="${s.external ? "Its own tools run outside Orrery's rules" : "Orrery's own loop"}">${s.agent}${s.via ? ` · ${s.via}` : ''}</span>
        <span class="o-topbar__spacer"></span>
        <span class="num">context ${s.context}</span>
        <span class="num ${s.cost === 'not reported' ? 'nr' : ''}">${s.cost}</span>
      </div>`;
    }

    rendered() {
      const g = ds.use('genui');
      if (!g) return;
      this.$('.lp').addEventListener('click', () => { g.leftOpen.value = !g.leftOpen.value; });
    }
  }
  ds.define('genui-topbar', Topbar);
});
