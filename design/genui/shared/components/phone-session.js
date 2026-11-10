// <genui-phone-session session="fix-ci" live=""> — one session's phone screen: a header (title, agent, cost, CI, Mods),
// the shared thread, and with `live` the shared release band and composer. Only the header is drawn here.
(self.DS = self.DS || []).push(function (ds) {
  class Session extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/phone-session.css')];
    static attributes = ['session', 'live', 'focus'];

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const id = this.attr('session') || g.current.value;
      const s = g.sessions.find((x) => x.id === id) || g.sessions[0];
      const attached = g.mods.filter((m) => m.place.startsWith('after.')).length;
      const agent = s.external ? `${s.agent} · ${s.via}` : s.agent;
      return ds.html`<header class="head">
          <div class="o-sheet__head"><span class="o-sheet__title">${s.title}</span>
            <span class="o-badge ${s.external ? 'o-badge--change' : 'o-badge--neutral'}">${agent}</span></div>
          <div class="row"><genui-mod mod="ci"></genui-mod><span class="o-badge o-badge--mono">${s.cost}</span>
            <span class="spacer"></span><button type="button" class="o-btn o-btn--sm">Mods (${attached})</button></div>
        </header>
        <div class="body"><genui-thread session="${id}" variant="compact" focus="${this.attr('focus') || ''}"></genui-thread></div>
        ${this.flag('live') ? ds.html`<genui-band variant="compact"></genui-band>` : ''}<genui-composer variant="compact" session="${id}"></genui-composer>`;
    }
  }
  ds.define('genui-phone-session', Session);
});
