// <ds-card> — a panel with a head, a body and a foot.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, svgIcon }) {
    ds.define('ds-card', class extends Element {
      static attributes = ['heading', 'icon', 'selected', 'hover'];
      static styles = [...styles, ds.css('../design-system/components/card.css')];
      render() {
        this.html('<section class="o-card' + (this.has('hover') ? ' o-card--hover' : '') + '"' + (this.has('selected') ? ' aria-selected="true"' : '') + '>' +
          '<header class="o-card__head" data-head>' + (this.has('icon') ? svgIcon(this.a('icon'), 'sm') : '') + '<slot name="head"><span class="o-card__title">' + esc(this.a('heading')) + '</span></slot><slot name="actions"></slot></header>' +
          '<div class="o-card__body"><slot></slot></div><footer class="o-card__foot" data-foot><slot name="foot"></slot></footer></section>');
        const head = this.$('[data-head]'), foot = this.$('[data-foot]');
        const sync = () => {
          head.hidden = !this.has('heading') && !this.querySelector('[slot="head"],[slot="actions"]');
          foot.hidden = !this.querySelector('[slot="foot"]');
        };
        this.$$('slot').forEach((s) => s.addEventListener('slotchange', sync)); sync();
      }
    });
  }
});
