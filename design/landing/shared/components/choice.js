// design/landing/shared/components/choice.js — <site-choice of="<page>.<key>" attr="aria-selected">: a row of tabs or
// segments drawn in the page. Each option is marked data-value="<value>"; the one equal to the state gets
// attr="true" (aria-selected by default, aria-checked for a segmented control), the others "false"; a click picks it.
(self.DS = self.DS || []).push(function (ds) {
  class Choice extends ds.Base {
    static styles = [ds.css('shared/components/choice.css')];
    static attributes = ['of', 'attr'];

    connectedCallback() {
      super.connectedCallback();
      if (this._wired) return;
      this._wired = true;
      this.addEventListener('click', (e) => {
        const t = e.target.closest('[data-value]');
        if (!t || !this.contains(t)) return;
        const site = ds.use('site'), [pg, key] = (this.attr('of') || '').split('.');
        if (site && site[pg]) site[pg].set({ [key]: t.dataset.value });
      });
    }

    render() {
      const site = ds.use('site'), [pg, key] = (this.attr('of') || '').split('.');
      this._cur = site && site[pg] ? String(site[pg].value[key]) : null;
      return ds.html`<slot></slot>`;
    }

    rendered() {
      if (this._cur === null) return;
      const a = this.attr('attr') || 'aria-selected';
      this.querySelectorAll('[data-value]').forEach((o) => o.setAttribute(a, String(o.dataset.value === this._cur)));
    }
  }
  ds.define('site-choice', Choice);
});
