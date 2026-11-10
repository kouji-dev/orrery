// <ds-empty> — what a view says when it has nothing to show.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, svgIcon }) {
    ds.define('ds-empty', class extends Element {
      static attributes = ['icon', 'heading', 'line'];
      static styles = [...styles, ds.css('../design-system/components/empty.css')];
      render() {
        if (this.has('line')) { this.html('<div class="o-empty o-empty--line"><slot></slot><slot name="action"></slot></div>'); return; }
        this.html('<div class="o-empty">' + (this.has('icon') ? '<span class="o-empty__ico">' + svgIcon(this.a('icon'), 'lg') + '</span>' : '') +
          (this.has('heading') ? '<span class="o-empty__title">' + esc(this.a('heading')) + '</span>' : '') +
          '<span class="o-empty__body"><slot></slot></span><span class="o-empty__action" data-slotbox><slot name="action"></slot></span></div>');
        const s = this.$('slot[name="action"]'), box = this.$('[data-slotbox]');
        const sync = () => { box.hidden = !s.assignedNodes().length; };
        s.addEventListener('slotchange', sync); sync();
      }
    });
  }
});
