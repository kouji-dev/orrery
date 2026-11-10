// <ds-tooltip> — wraps its trigger and shows a label on hover or focus.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    /* ═══ ds-tooltip ═══ wraps its trigger; shows on hover/focus (or always with `open`) */
    ds.define('ds-tooltip', class extends Element {
      static attributes = ['text', 'open', 'placement'];
      static styles = [...styles, ds.css('../design-system/components/tooltip.css')];
      mounted() {
        const show = (v) => { const t = this.$('.o-tip'); if (t && !this.has('open')) t.hidden = !v; };
        this.addEventListener('mouseenter', () => show(true));
        this.addEventListener('mouseleave', () => show(false));
        this.addEventListener('focusin', () => show(true));
        this.addEventListener('focusout', () => show(false));
        this.addEventListener('keydown', (e) => { if (e.key === 'Escape') show(false); });
      }
      render() {
        this.html('<slot></slot><span class="o-tip" role="tooltip" data-p="' + esc(this.a('placement', 'top')) + '"' + (this.has('open') ? '' : ' hidden') + '>' + esc(this.a('text')) + '</span>');
      }
    });
  }
});
