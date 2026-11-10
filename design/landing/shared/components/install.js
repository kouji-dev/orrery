// design/landing/shared/components/install.js — <site-install>: the install box on the home page. Pick the system,
// copy its one-line installer. The commands are site-data's install; the system picked is site.home.os.
(self.DS = self.DS || []).push(function (ds) {
  class Install extends ds.Base {
    static styles = [ds.css('shared/components/install.css')];
    constructor() { super(); this._copied = ds.signal(false); }

    render() {
      const site = ds.use('site'), data = ds.use('site-data');
      if (!site || !data) return ds.html``;
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1;
      const s = site.home.value, copied = this._copied.value;
      const v = {
        osUnix: s.os === 'unix', osWin: s.os === 'win',
        pickUnix: () => site.home.set({ os: 'unix' }),
        pickWin: () => site.home.set({ os: 'win' }),
        copyInstall: () => { site.copy(data.install[s.os] || ''); this.flash(); },
        copyLabel: copied ? 'Copied' : 'Copy', copyIcon: copied ? 'check' : 'copy',
      };
      this._out = { html: h`<div class="install" id="install">
        <div class="o-tabs" role="tablist" aria-label="Install">
          <button class="o-tab" type="button" role="tab"${h.a("button", "aria-selected", v.osUnix)} data-on-click="${on(v.pickUnix)}">macOS · Linux</button>
          <button class="o-tab" type="button" role="tab"${h.a("button", "aria-selected", v.osWin)} data-on-click="${on(v.pickWin)}">Windows</button>
          
        </div>
        ${v.osUnix ? h`
        <div class="cmd"><code>curl -fsSL https://getorrery.dev/install.sh | sh</code><button class="o-btn o-btn--outline o-btn--sm" type="button" data-on-click="${on(v.copyInstall)}"><ds-icon${h.a("ds-icon", "name", v.copyIcon)} size="sm"></ds-icon>${h.t(v.copyLabel)}</button></div>
        <p class="foot">Checks the release's sha256 before it writes anything. Read it first: <a href="https://getorrery.dev/install.sh">install.sh</a></p>
        ` : ''}
        ${v.osWin ? h`
        <div class="cmd ps"><code>irm https://getorrery.dev/install.ps1 | iex</code><button class="o-btn o-btn--outline o-btn--sm" type="button" data-on-click="${on(v.copyInstall)}"><ds-icon${h.a("ds-icon", "name", v.copyIcon)} size="sm"></ds-icon>${h.t(v.copyLabel)}</button></div>
        <p class="foot">In PowerShell. Checks the release's sha256 before it writes anything. Read it first: <a href="https://getorrery.dev/install.ps1">install.ps1</a></p>
        ` : ''}
      </div>`, fns };
      return ds.html`<slot></slot>`;
    }

    flash() { this._copied.value = true; clearTimeout(this._t); this._t = setTimeout(() => { this._copied.value = false; }, 1500); }
    rendered() { if (this._out) ds.use('site').mount(this, this._out); }
    disconnectedCallback() { super.disconnectedCallback(); clearTimeout(this._t); }
  }
  ds.define('site-install', Install);
});
