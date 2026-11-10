// <genui-band variant="compact" open="" focus=""> — the band above the composer (.o-band, decision 0087): one row per
// band mod, stacked in install order, each naming its mod. Release watch's feed advances live; clicking its row opens
// every step with its time (`open` shows them at once); `focus` rings the band.
(self.DS = self.DS || []).push(function (ds) {
  const STEP = { done: 'done', run: 'running', queued: 'idle' };

  class Band extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/genui.css')];
    static attributes = ['variant', 'open', 'focus'];

    constructor() {
      super();
      this.expanded = ds.signal(null); // null: follow `open`
    }

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const r = g.release.value;
      const open = this.expanded.value === null ? this.flag('open') : this.expanded.value;
      const done = r.steps.filter((s) => s.state === 'done').length;
      return ds.html`<div class="${this.attr('variant') === 'compact' ? '' : 'wrap'}"><div class="o-band ${this.flag('focus') ? 'ring' : ''}" role="region" aria-label="Band">
        ${open ? r.steps.map((s) => ds.html`<div class="o-band__row"><span class="o-band__owner o-pill o-pill--${STEP[s.state]}">${s.name}</span>
          <span class="o-band__body">${s.state === 'run' ? ds.html`<span class="o-meter" style="width: 160px; --v: ${s.pct}%"></span> ${s.pct}%` : s.state}</span>
          <span class="o-band__age">${s.time}</span></div>`) : ''}
        <button type="button" class="o-band__row bandrow" aria-expanded="${open ? 'true' : 'false'}">
          <span class="o-band__owner o-badge o-badge--accent">Release watch</span>
          <span class="o-band__body"><b class="num">${r.tag}</b><span class="num">${done} of ${r.steps.length}</span>${open ? '' : ds.html`<ol class="steps">${r.steps.map((s) =>
            ds.html`<li class="o-pill o-pill--${STEP[s.state]}">${s.name}${s.state === 'run' ? ` ${s.pct}%` : ''}</li>`)}</ol>`}</span>
          <span class="o-band__age">${g.ago(g.feedAt.value['release-watch'])}</span></button>
      </div></div>`;
    }

    rendered() {
      const row = this.$('.bandrow');
      if (row) row.addEventListener('click', () => {
        const open = this.expanded.value === null ? this.flag('open') : this.expanded.value;
        this.expanded.value = !open;
      });
    }
  }
  ds.define('genui-band', Band);
});
