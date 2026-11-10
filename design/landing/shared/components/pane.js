// design/landing/shared/components/pane.js — <site-pane of="<page>.<key>" when="<value> …">: shows what it wraps only
// while that state is one of the listed values, like a tab's panel. of names a page's state in the store
// (changelog.f, ade.mode, compare.product, docs.page …). Inside, a click on data-set="<page>.<key>:<value>"
// sets that state.
(self.DS = self.DS || []).push(function (ds) {
  class Pane extends ds.Base {
    static styles = [ds.css('shared/components/pane.css')];
    static attributes = ['of', 'when'];

    connectedCallback() {
      super.connectedCallback();
      if (this._wired) return;
      this._wired = true;
      this.addEventListener('click', (e) => {
        const t = e.target.closest('[data-set]');
        if (!t || !this.contains(t)) return;
        const site = ds.use('site'), m = /^(\w+)\.(\w+):(.*)$/.exec(t.dataset.set);
        if (site && m) site[m[1]].set({ [m[2]]: m[3] });
      });
    }

    render() {
      const site = ds.use('site'), [pg, key] = (this.attr('of') || '').split('.');
      if (!site || !site[pg]) return ds.html``;
      const on = (this.attr('when') || '').split(/\s+/).includes(String(site[pg].value[key]));
      return on ? ds.html`<slot></slot>` : ds.html``;
    }
  }
  ds.define('site-pane', Pane);
});
