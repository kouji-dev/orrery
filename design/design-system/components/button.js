// <ds-button> — runs an action: default, outline, ghost and the other variants, sizes, icons, loading and pressed.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, svgIcon }) {
    ds.define('ds-button', class extends Element {
      static attributes = ['variant', 'size', 'icon', 'icon-end', 'disabled', 'loading', 'pressed', 'type', 'label', 'block'];
      static focus = true;
      static watchChildren = true;
      static styles = [...styles, ds.css('../design-system/components/button.css')];
      childrenChanged() { this.render(); }
      render() {
        const v = this.a('variant', 'default'), s = this.a('size', 'md');
        const text = this.textContent.trim();
        const iconOnly = this.has('icon') && !text;
        const isz = s === 'sm' ? 'sm' : s === 'lg' ? 'lg' : 'sm';
        const cls = ['o-btn', 'o-btn--' + v, s !== 'md' ? 'o-btn--' + s : '', iconOnly ? 'o-btn--icon' : ''].join(' ');
        const busy = this.has('loading');
        const lead = busy ? '<span class="o-spin o-spin--sm"></span>' : (this.has('icon') ? svgIcon(this.a('icon'), isz) : '');
        const trail = this.has('icon-end') ? svgIcon(this.a('icon-end'), isz) : '';
        const lab = this.a('label') || (iconOnly ? this.a('icon') : '');
        this.html('<button part="button" class="' + cls + '" type="button"' + (this.has('disabled') ? ' disabled' : '') + (busy ? ' aria-busy="true"' : '') +
          (this.has('pressed') ? ' aria-pressed="' + (this.a('pressed') !== 'false') + '"' : '') + (lab ? ' aria-label="' + esc(lab) + '"' : '') + '>' + lead + '<slot></slot>' + trail + '</button>');
      }
    });
  }
});
