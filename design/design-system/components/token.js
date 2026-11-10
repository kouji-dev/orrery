// <ds-token token="--sp-4" kind="space">Gaps inside a control</ds-token> — one token row for the design system's own
// pages: a live sample, the name, its use (slot) and the value the page resolves it to (re-read on a theme switch).
//   kind  space (a bar that long) · radius (a box with that corner) · size (a box that tall) · font (sample text in
//         that family) · type (sample text at that size) · weight (sample text at that weight) · motion (a dot that
//         moves with that duration or easing) · value (the value only)
(self.DS = self.DS || []).push(function (ds) {
  const PROP = { space: 'width', radius: 'border-radius', size: 'height', font: 'font-family', type: 'font-size', weight: 'font-weight' };

  class Token extends ds.Base {
    static styles = [ds.css('../design-system/components/token.css')];
    static attributes = ['token', 'kind'];

    render() {
      ds.use('theme')?.value;                           // re-render when <ds-theme-toggle> switches the theme
      const token = this.attr('token') ?? '', kind = this.attr('kind') ?? 'value';
      const prop = PROP[kind];
      const sample = kind === 'motion'
        ? ds.html`<span class="track"><span class="dot" style="${token.startsWith('--ease') ? `animation-timing-function: var(${token})` : `animation-duration: var(${token})`}"></span></span>`
        : prop ? ds.html`<span class="sample ${kind}" style="${prop}: var(${token})">${/font|type|weight/.test(kind) ? 'Ag Orrery' : ''}</span>` : '';
      return ds.html`<span class="cell">${sample}</span><code>${token}</code><span class="use"><slot></slot></span><code class="value"></code>`;
    }

    rendered() {
      const kind = this.attr('kind') ?? 'value', token = this.attr('token') ?? '';
      const sample = this.$('.sample');
      const raw = getComputedStyle(document.documentElement).getPropertyValue(token).trim();
      // the resolved value, as the page computes it (density and font scale included)
      this.$('.value').textContent = sample ? getComputedStyle(sample).getPropertyValue(PROP[kind]) : raw;
    }
  }
  ds.define('ds-token', Token);
});
