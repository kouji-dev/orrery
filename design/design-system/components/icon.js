// <ds-icon> — one stroke icon from the set, at xs/sm/md/lg/xl.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, svgIcon }) {
    ds.define('ds-icon', class extends Element {
      static attributes = ['name', 'size', 'label'];
      static styles = [...styles, ds.css('../design-system/components/icon.css')];
      render() {
        const lab = this.a('label');
        this.html('<span class="o-icon o-icon--' + esc(this.a('size', 'md')) + '"' + (lab ? ' role="img" aria-label="' + esc(lab) + '"' : '') + ' style="width:auto;height:auto;display:inline-flex">' + svgIcon(this.a('name'), this.a('size', 'md')) + '</span>');
      }
    });
  }
});
