// <ds-tabbar-item> — one tab inside ds-tabbar.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, svgIcon, groupSelected }) {
    ds.define('ds-tabbar-item', class extends Element {
      static attributes = ['selected', 'icon', 'value', 'disabled', 'badge'];
      static focus = true;
      static styles = [...styles, ds.css('../design-system/components/tabbar-item.css')];
      render() {
        const on = groupSelected(this, 'ds-tabbar', 'ds-tabbar-item', false);
        this.html('<button type="button" class="o-tabbar__item" style="width:100%"' + (on ? ' aria-selected="true" aria-current="page"' : ' aria-selected="false"') + (this.has('disabled') ? ' disabled' : '') + '>' +
          '<span class="o-tabbar__ico">' + svgIcon(this.a('icon', 'square'), 'lg') + (this.has('badge') ? '<span class="o-tabbar__badge">' + esc(this.a('badge')) + '</span>' : '') + '</span>' +
          '<span class="o-tabbar__label"><slot></slot></span></button>');
      }
    });
  }
});
