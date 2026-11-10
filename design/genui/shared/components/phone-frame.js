// <genui-phone-frame caption="…" badge="…" sheet="" hint="…"> — one 390×844 phone with its caption and badge. The screen is the child.
// sheet: the child pane is a bottom sheet over a dimmed screen. hint: a line at the left edge (where pane.left opens from).
(self.DS = self.DS || []).push(function (ds) {
  class PhoneFrame extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/phone-frame.css')];
    static attributes = ['caption', 'badge', 'sheet', 'hint'];

    render() {
      const badge = this.attr('badge');
      const hint = this.attr('hint');
      return ds.html`<figure>
        <figcaption><span class="caption">${this.attr('caption')}</span>${badge ? ds.html`<span class="o-badge o-badge--attn">${badge}</span>` : ''}</figcaption>
        <div class="phone">${hint ? ds.html`<span class="o-badge o-badge--neutral hint">${hint}</span>` : ''}<slot></slot></div>
      </figure>`;
    }
  }
  ds.define('genui-phone-frame', PhoneFrame);
});
