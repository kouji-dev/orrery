// <ds-meter> — a usage bar that turns attention, then danger, as it fills.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    ds.define('ds-meter', class extends Element {
      static attributes = ['value', 'max', 'tone', 'label', 'size'];
      static styles = [...styles, ds.css('../design-system/components/meter.css')];
      render() {
        const v = parseFloat(this.a('value', '0')) || 0, m = parseFloat(this.a('max', '100')) || 100;
        const pct = Math.max(0, Math.min(100, (v / m) * 100));
        let tone = this.a('tone');
        if (!tone && pct >= 90) tone = 'danger'; else if (!tone && pct >= 75) tone = 'attn';
        this.html('<div class="o-meter' + (tone ? ' o-meter--' + esc(tone) : '') + (this.a('size') === 'lg' ? ' o-meter--lg' : '') + '" role="meter" aria-valuemin="0" aria-valuemax="' + m + '" aria-valuenow="' + v + '"' +
          (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + ' style="--v:' + pct.toFixed(2) + '%"></div>');
      }
    });
  }
});
