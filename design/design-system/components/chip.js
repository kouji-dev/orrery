// <ds-chip> — a removable or selectable tag.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, emit, svgIcon }) {
    ds.define('ds-chip', class extends Element {
      static attributes = ['removable', 'selected', 'icon'];
      static styles = [...styles, ds.css('../design-system/components/chip.css')];
      render() {
        this.html('<span class="o-chip"' + (this.has('selected') ? ' aria-selected="true"' : '') + '>' + (this.has('icon') ? svgIcon(this.a('icon'), 'xs') : '') + '<slot></slot>' +
          (this.has('removable') ? '<button class="o-chip__x" type="button" aria-label="Remove">' + svgIcon('x', 'xs') + '</button>' : '') + '</span>');
        const x = this.$('.o-chip__x');
        if (x) x.addEventListener('click', (e) => { e.stopPropagation(); emit(this, 'ds-close', { value: this.textContent.trim() }); });
      }
    });
  }
});
