// design/landing/shared/components/levels.js — <site-levels>: the level picker on the home page. Each level of the
// harness, its config.toml key and the commands that write it. Levels are site-data's levels; the one shown is
// site.home.level.
(self.DS = self.DS || []).push(function (ds) {
  class Levels extends ds.Base {
    static styles = [ds.css('shared/components/levels.css')];
    constructor() { super(); this._copied = ds.signal(false); }

    render() {
      const site = ds.use('site'), data = ds.use('site-data');
      if (!site || !data) return ds.html``;
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1;
      const s = site.home.value, LEVELS = data.levels, lv = LEVELS[s.level], copied = this._copied.value;
      const v = {
        levels: LEVELS.map((l, i) => ({
          icon: l.icon, name: l.name, target: l.target, sel: i === s.level,
          cls: 'lv-item' + (i === s.level ? ' on' : ''),
          pick: () => { this._copied.value = false; site.home.set({ level: i }); },
        })),
        lvClass: 'lv-detail' + (lv.target ? ' loop' : ''),
        lvIcon: lv.icon, lvName: lv.name, lvWhat: lv.what, lvTarget: lv.target, lvNote: lv.note,
        lvLines: lv.lines, lvCmds: lv.cmds,
        copyKey: () => { site.copy(lv.lines.map((l) => l.text.replace(/ /g, ' ')).join('\n')); this.flash(); },
        keyLabel: copied ? 'Copied' : 'Copy', keyIcon: copied ? 'check' : 'copy',
      };
      this._out = { html: h`<div class="lv">
      <div class="lv-list" role="tablist" aria-label="Levels">
        ${(v.levels || []).map((l) => h`
        <button type="button" role="tab"${h.a("button", "class", l?.cls)}${h.a("button", "aria-selected", l?.sel)} data-on-click="${on(l?.pick)}"><ds-icon${h.a("ds-icon", "name", l?.icon)} size="sm"></ds-icon><span>${h.t(l?.name)}</span>${l?.target ? h`<span class="o-badge o-badge--accent">target</span>` : ''}</button>
        `)}
      </div>
      <div${h.a("div", "class", v.lvClass)} role="tabpanel">
        <h3><ds-icon${h.a("ds-icon", "name", v.lvIcon)}></ds-icon>${h.t(v.lvName)}${v.lvTarget ? h`<span class="o-badge o-badge--accent">target</span>` : ''}</h3>
        <p>${h.t(v.lvWhat)}</p>
        <div class="lv-row">
          <div class="lv-col">
            <span class="lv-lab">config.toml<button class="o-btn o-btn--ghost o-btn--sm" type="button" data-on-click="${on(v.copyKey)}"><ds-icon${h.a("ds-icon", "name", v.keyIcon)} size="sm"></ds-icon>${h.t(v.keyLabel)}</button></span>
            <div class="code">${(v.lvLines || []).map((ln) => h`<span${h.a("span", "class", ln?.cls)}>${h.t(ln?.text)}</span>`)}</div>
          </div>
          <div class="lv-col">
            <span class="lv-lab">or type</span>
            <div class="lv-cmds">${(v.lvCmds || []).map((c) => h`<code>${h.t(c?.text)}</code>`)}</div>
            <p class="note">${h.t(v.lvNote)}</p>
          </div>
        </div>
      </div>
    </div>`, fns };
      return ds.html`<slot></slot>`;
    }

    flash() { this._copied.value = true; clearTimeout(this._t); this._t = setTimeout(() => { this._copied.value = false; }, 1500); }
    rendered() { if (this._out) ds.use('site').mount(this, this._out); }
    disconnectedCallback() { super.disconnectedCallback(); clearTimeout(this._t); }
  }
  ds.define('site-levels', Levels);
});
