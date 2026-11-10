// design/landing/shared/components/copy.js — <site-copy text="npm publish">: the small copy button beside a command.
// It copies text and shows "Copied" for a moment.
(self.DS = self.DS || []).push(function (ds) {
  class Copy extends ds.Base {
    static styles = [ds.css('shared/components/copy.css')];
    static attributes = ['text'];
    constructor() { super(); this._copied = ds.signal(false); }

    render() {
      const site = ds.use('site');
      if (!site) return ds.html``;
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1, c = this._copied.value;
      const v = {
        cls: c ? 'o-btn o-btn--ghost o-btn--sm copied' : 'o-btn o-btn--ghost o-btn--sm o-btn--icon',
        copied: c, notCopied: !c,
        copy: () => { site.copy(this.attr('text') || ''); this._copied.value = true; clearTimeout(this._t); this._t = setTimeout(() => { this._copied.value = false; }, 1500); },
      };
      this._out = { html: h`<button${h.a("button", "class", v.cls)} type="button" aria-label="Copy" data-on-click="${on(v.copy)}">${v.copied ? h`<ds-icon name="check" size="xs"></ds-icon>Copied` : ''}${v.notCopied ? h`<ds-icon name="copy" size="sm"></ds-icon>` : ''}</button>`, fns };
      return ds.html`<slot></slot>`;
    }

    rendered() { if (this._out) ds.use('site').mount(this, this._out); }
    disconnectedCallback() { super.disconnectedCallback(); clearTimeout(this._t); }
  }
  ds.define('site-copy', Copy);
});
