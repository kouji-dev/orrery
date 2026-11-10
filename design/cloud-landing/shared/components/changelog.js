// design/cloud-landing/shared/components/changelog.js — <cloudsite-changelog region="bar|release">: the Cloud
// changelog's filter. region="bar" draws the product tabs and the count; region="release" show="harness|ade" wraps
// one release and shows it while the tab picked includes its product. The tab is cloudsite.changelog.tab.
(self.DS = self.DS || []).push(function (ds) {
  const TABS = [['all', 'All products'], ['harness', 'Orrery 0.1'], ['ade', 'Desktop app']];

  class Changelog extends ds.Base {
    static styles = [ds.css('shared/components/changelog.css')];
    static attributes = ['region', 'show'];

    render() {
      const site = ds.use('cloudsite');
      if (!site) return ds.html``;
      const t = site.changelog.value.tab;
      this._out = null;
      if (this.attr('region') === 'release') return t === 'all' || t === this.attr('show') ? ds.html`<slot></slot>` : ds.html``;
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1;
      const v = {
        tabs: TABS.map((x) => ({ name: x[1], cls: x[0] === t ? 'on' : '', sel: x[0] === t ? 'true' : 'false', pick: () => site.changelog.set({ tab: x[0] }) })),
        countLabel: t === 'all' ? '5 releases' : t === 'harness' ? '1 release' : '4 releases',
      };
      this._out = { html: h`
      <div class="cl-tabs" role="tablist" aria-label="Product">
        ${(v.tabs || []).map((t) => h`<button type="button" role="tab"${h.a("button", "class", t?.cls)}${h.a("button", "aria-selected", t?.sel)} data-on-click="${on(t?.pick)}">${h.t(t?.name)}</button>`)}
      </div>
      <small>${h.t(v.countLabel)}</small>
    `, fns };
      return ds.html`<slot></slot>`;
    }

    rendered() { if (this._out) ds.use('cloudsite').mount(this, this._out); }
  }
  ds.define('cloudsite-changelog', Changelog);
});
