// design/landing/shared/components/docs.js — <site-docs region="nav|drawer|bar|main|toc">: the docs page. The pages
// themselves are static in the page, each in a <site-pane of="docs.page" when="<id>">; this part draws and runs the
// rest, from site-data's docs (every page, its section, its search words and its headings):
//   nav     the index beside the article, with the search (inside aside.dside);
//   drawer  the same index in a drawer, on a phone; bar the phone's bar that opens it, with the page's title;
//   main    wraps the articles: a link marked data-doc="<id>" opens that page, data-act="toc" folds a phone page's
//           index, and scrolling the element marked data-scroll moves the index's mark (the scrollspy);
//   toc     wraps the "On this page" index beside the article.
// The page open, the search, the drawer and the mark are site.docs. A link the index marks has data-spy.
(self.DS = self.DS || []).push(function (ds) {
  class Docs extends ds.Base {
    static styles = [ds.css('shared/components/docs.css')];
    static attributes = ['region', 'phone'];

    go(site, id) { site.docs.set({ page: id, drawer: false, toc: false, spy: '' }); }

    vals(site, data) {
      const S = site.docs.value, set = site.docs.set, D = data.docs;
      const page = D.pages.some((d) => d.id === S.page) ? S.page : D.pages[0].id;
      const v = { __phone: this.flag('phone') };
      const q = (S.query || '').trim().toLowerCase();
      const seen = {};
      let any = false;
      for (const d of D.pages) {
        const hit = !q || d.k.includes(q);
        v['is_' + d.h] = page === d.id;
        v['go_' + d.h] = () => this.go(site, d.id);
        v['show_' + d.h] = hit;
        v['cls_' + d.h] = page === d.id ? 'on' : '';
        if (hit) { any = true; seen[d.s] = true; }
      }
      D.sections.forEach((s, i) => { v['sec_' + i] = !!seen[s]; });
      v.nomatch = !any;
      v.query = S.query || '';
      v.onQuery = (e) => set({ query: e.target.value });
      v.drawer = !!S.drawer;
      v.toggleDrawer = () => set({ drawer: !S.drawer });
      v.closeDrawer = () => set({ drawer: false });
      v.curTitle = (D.pages.find((d) => d.id === page) || {}).t;
      return v;
    }

    connectedCallback() {
      super.connectedCallback();
      if (this._wired) return;
      this._wired = true;
      const r = this.attr('region');
      if (r === 'main') {
        const m = (location.hash || '').match(/^#p-(.+)$/);
        if (m && ds.use('site')) ds.use('site').docs.set({ page: m[1] });
        this.addEventListener('click', (e) => {
          const site = ds.use('site'), t = e.target.closest('[data-doc],[data-act]');
          if (!site || !t || !this.contains(t)) return;
          if (t.dataset.doc) this.go(site, t.dataset.doc);
          else if (t.dataset.act === 'toc') site.docs.set({ toc: !site.docs.peek().toc });
        });
        this._scroller = this.closest('[data-scroll]');
        if (this._scroller) this._scroller.addEventListener('scroll', () => this.spy());
      }
    }

    // the mark: the last heading that has reached the top of the article
    spy() {
      const site = ds.use('site'), data = ds.use('site-data'), el = this._scroller;
      if (!site || !data || !el) return;
      const ids = data.docs.toc[site.docs.peek().page] || [];
      const top = el.getBoundingClientRect().top;
      let cur = ids[0] || '';
      for (const id of ids) {
        const hd = el.querySelector('[id="' + id + '"]');
        if (hd && hd.getBoundingClientRect().top - top <= Math.min(160, el.clientHeight * 0.3)) cur = id;
      }
      if (el.scrollTop + el.clientHeight >= el.scrollHeight - 4 && ids.length) cur = ids[ids.length - 1];
      if (cur !== site.docs.peek().spy) site.docs.set({ spy: cur });
    }

    render() {
      const site = ds.use('site'), data = ds.use('site-data');
      if (!site || !data) return ds.html``;
      const r = this.attr('region'), S = site.docs.value;
      this._out = null;
      if (r === 'main' || r === 'toc') {
        const ids = data.docs.toc[S.page] || [];
        this._spy = ids.includes(S.spy) ? S.spy : ids[0];
        this._page = S.page;
        return ds.html`<slot></slot>`;
      }
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1, v = this.vals(site, data);
      this._out = { html: r === 'nav' ? h`<div class="sbox"><ds-icon name="search" size="sm"></ds-icon><input class="o-input" type="search" placeholder="Search docs"${h.a("input", "value", v.query)} data-on-change="${on(v.onQuery)}" aria-label="Search docs"><span class="hint">⌘ K</span></div><div class="ver"><span>orrery <b>[x.y.z]</b> · latest</span><ds-icon name="chevron-down" size="xs"></ds-icon></div>${v.sec_0 ? h`<div class="dsec"><h4>Start</h4>${v.show_start_install ? h`<a href="#doc-top"${h.a("a", "class", v.cls_start_install)} data-on-click="${on(v.go_start_install)}" data-doc="start-install">Install</a>` : ''}${v.show_start_quickstart ? h`<a href="#doc-top"${h.a("a", "class", v.cls_start_quickstart)} data-on-click="${on(v.go_start_quickstart)}" data-doc="start-quickstart">Quickstart</a>` : ''}${v.show_start_first_session ? h`<a href="#doc-top"${h.a("a", "class", v.cls_start_first_session)} data-on-click="${on(v.go_start_first_session)}" data-doc="start-first-session">Your first session</a>` : ''}</div>` : ''}${v.sec_1 ? h`<div class="dsec"><h4>Use</h4>${v.show_use_sessions ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_sessions)} data-on-click="${on(v.go_use_sessions)}" data-doc="use-sessions">Sessions and resume</a>` : ''}${v.show_use_providers ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_providers)} data-on-click="${on(v.go_use_providers)}" data-doc="use-providers">Providers and models</a>` : ''}${v.show_use_config ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_config)} data-on-click="${on(v.go_use_config)}" data-doc="use-config">config.toml and layers</a>` : ''}${v.show_use_profiles ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_profiles)} data-on-click="${on(v.go_use_profiles)}" data-doc="use-profiles">Profiles</a>` : ''}${v.show_use_permissions ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_permissions)} data-on-click="${on(v.go_use_permissions)}" data-doc="use-permissions">Permissions and consent</a>` : ''}${v.show_use_tui ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_tui)} data-on-click="${on(v.go_use_tui)}" data-doc="use-tui">The TUI and its keys</a>` : ''}</div>` : ''}${v.sec_2 ? h`<div class="dsec"><h4>ADE</h4>${v.show_ade_agent_mode ? h`<a href="#doc-top"${h.a("a", "class", v.cls_ade_agent_mode)} data-on-click="${on(v.go_ade_agent_mode)}" data-doc="ade-agent-mode">Agent mode</a>` : ''}${v.show_ade_ide_mode ? h`<a href="#doc-top"${h.a("a", "class", v.cls_ade_ide_mode)} data-on-click="${on(v.go_ade_ide_mode)}" data-doc="ade-ide-mode">IDE mode</a>` : ''}</div>` : ''}${v.sec_3 ? h`<div class="dsec"><h4>Extend</h4>${v.show_extend_overview ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_overview)} data-on-click="${on(v.go_extend_overview)}" data-doc="extend-overview">Extensions</a>` : ''}${v.show_extend_install ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_install)} data-on-click="${on(v.go_extend_install)}" data-doc="extend-install">Install and manage</a>` : ''}${v.show_extend_first_extension ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_first_extension)} data-on-click="${on(v.go_extend_first_extension)}" data-doc="extend-first-extension">Write your first extension</a>` : ''}${v.show_extend_manifest ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_manifest)} data-on-click="${on(v.go_extend_manifest)}" data-doc="extend-manifest">Manifest reference</a>` : ''}${v.show_extend_mcp ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_mcp)} data-on-click="${on(v.go_extend_mcp)}" data-doc="extend-mcp">MCP servers</a>` : ''}${v.show_extend_skills ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_skills)} data-on-click="${on(v.go_extend_skills)}" data-doc="extend-skills">Skills</a>` : ''}${v.show_extend_clients ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_clients)} data-on-click="${on(v.go_extend_clients)}" data-doc="extend-clients">Clients</a>` : ''}${v.show_extend_publish ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_publish)} data-on-click="${on(v.go_extend_publish)}" data-doc="extend-publish">Publish an extension</a>` : ''}</div>` : ''}${v.sec_4 ? h`<div class="dsec"><h4>Automate</h4>${v.show_automate_run ? h`<a href="#doc-top"${h.a("a", "class", v.cls_automate_run)} data-on-click="${on(v.go_automate_run)}" data-doc="automate-run">One-shot runs</a>` : ''}${v.show_automate_serve_attach ? h`<a href="#doc-top"${h.a("a", "class", v.cls_automate_serve_attach)} data-on-click="${on(v.go_automate_serve_attach)}" data-doc="automate-serve-attach">serve and attach</a>` : ''}${v.show_automate_wire ? h`<a href="#doc-top"${h.a("a", "class", v.cls_automate_wire)} data-on-click="${on(v.go_automate_wire)}" data-doc="automate-wire">The wire protocol</a>` : ''}${v.show_automate_sdk ? h`<a href="#doc-top"${h.a("a", "class", v.cls_automate_sdk)} data-on-click="${on(v.go_automate_sdk)}" data-doc="automate-sdk">The SDK</a>` : ''}</div>` : ''}${v.sec_5 ? h`<div class="dsec"><h4>Reference</h4>${v.show_reference_cli ? h`<a href="#doc-top"${h.a("a", "class", v.cls_reference_cli)} data-on-click="${on(v.go_reference_cli)}" data-doc="reference-cli">CLI</a>` : ''}${v.show_reference_config_keys ? h`<a href="#doc-top"${h.a("a", "class", v.cls_reference_config_keys)} data-on-click="${on(v.go_reference_config_keys)}" data-doc="reference-config-keys">Config keys</a>` : ''}${v.show_reference_environment ? h`<a href="#doc-top"${h.a("a", "class", v.cls_reference_environment)} data-on-click="${on(v.go_reference_environment)}" data-doc="reference-environment">Environment variables</a>` : ''}</div>` : ''}${v.sec_6 ? h`<div class="dsec"><h4>Work safely</h4>${v.show_work_safely_trust ? h`<a href="#doc-top"${h.a("a", "class", v.cls_work_safely_trust)} data-on-click="${on(v.go_work_safely_trust)}" data-doc="work-safely-trust">Workspace trust</a>` : ''}${v.show_work_safely_supply_chain ? h`<a href="#doc-top"${h.a("a", "class", v.cls_work_safely_supply_chain)} data-on-click="${on(v.go_work_safely_supply_chain)}" data-doc="work-safely-supply-chain">Grants and the supply chain</a>` : ''}</div>` : ''}${v.nomatch ? h`<p class="nomatch">No page matches “${h.t(v.query)}”. Try a word from a title, like install or manifest.</p>` : ''}` : r === 'drawer' ? h`${v.drawer ? h`<div class="drawer-scrim" data-on-click="${on(v.closeDrawer)}"></div
><aside class="drawer" aria-label="Docs"
><div class="dh"><ds-logo size="20"></ds-logo><span class="wm"><span class="o">O</span>rrery docs</span><button class="o-btn o-btn--ghost o-btn--icon" type="button" aria-label="Close" data-on-click="${on(v.closeDrawer)}"><ds-icon name="x" size="sm"></ds-icon></button></div
><div class="sbox"><ds-icon name="search" size="sm"></ds-icon><input class="o-input" type="search" placeholder="Search docs"${h.a("input", "value", v.query)} data-on-change="${on(v.onQuery)}" aria-label="Search docs"></div><div class="ver"><span>orrery <b>[x.y.z]</b> · latest</span><ds-icon name="chevron-down" size="xs"></ds-icon></div>${v.sec_0 ? h`<div class="dsec"><h4>Start</h4>${v.show_start_install ? h`<a href="#doc-top"${h.a("a", "class", v.cls_start_install)} data-on-click="${on(v.go_start_install)}" data-doc="start-install">Install</a>` : ''}${v.show_start_quickstart ? h`<a href="#doc-top"${h.a("a", "class", v.cls_start_quickstart)} data-on-click="${on(v.go_start_quickstart)}" data-doc="start-quickstart">Quickstart</a>` : ''}${v.show_start_first_session ? h`<a href="#doc-top"${h.a("a", "class", v.cls_start_first_session)} data-on-click="${on(v.go_start_first_session)}" data-doc="start-first-session">Your first session</a>` : ''}</div>` : ''}${v.sec_1 ? h`<div class="dsec"><h4>Use</h4>${v.show_use_sessions ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_sessions)} data-on-click="${on(v.go_use_sessions)}" data-doc="use-sessions">Sessions and resume</a>` : ''}${v.show_use_providers ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_providers)} data-on-click="${on(v.go_use_providers)}" data-doc="use-providers">Providers and models</a>` : ''}${v.show_use_config ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_config)} data-on-click="${on(v.go_use_config)}" data-doc="use-config">config.toml and layers</a>` : ''}${v.show_use_profiles ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_profiles)} data-on-click="${on(v.go_use_profiles)}" data-doc="use-profiles">Profiles</a>` : ''}${v.show_use_permissions ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_permissions)} data-on-click="${on(v.go_use_permissions)}" data-doc="use-permissions">Permissions and consent</a>` : ''}${v.show_use_tui ? h`<a href="#doc-top"${h.a("a", "class", v.cls_use_tui)} data-on-click="${on(v.go_use_tui)}" data-doc="use-tui">The TUI and its keys</a>` : ''}</div>` : ''}${v.sec_2 ? h`<div class="dsec"><h4>ADE</h4>${v.show_ade_agent_mode ? h`<a href="#doc-top"${h.a("a", "class", v.cls_ade_agent_mode)} data-on-click="${on(v.go_ade_agent_mode)}" data-doc="ade-agent-mode">Agent mode</a>` : ''}${v.show_ade_ide_mode ? h`<a href="#doc-top"${h.a("a", "class", v.cls_ade_ide_mode)} data-on-click="${on(v.go_ade_ide_mode)}" data-doc="ade-ide-mode">IDE mode</a>` : ''}</div>` : ''}${v.sec_3 ? h`<div class="dsec"><h4>Extend</h4>${v.show_extend_overview ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_overview)} data-on-click="${on(v.go_extend_overview)}" data-doc="extend-overview">Extensions</a>` : ''}${v.show_extend_install ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_install)} data-on-click="${on(v.go_extend_install)}" data-doc="extend-install">Install and manage</a>` : ''}${v.show_extend_first_extension ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_first_extension)} data-on-click="${on(v.go_extend_first_extension)}" data-doc="extend-first-extension">Write your first extension</a>` : ''}${v.show_extend_manifest ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_manifest)} data-on-click="${on(v.go_extend_manifest)}" data-doc="extend-manifest">Manifest reference</a>` : ''}${v.show_extend_mcp ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_mcp)} data-on-click="${on(v.go_extend_mcp)}" data-doc="extend-mcp">MCP servers</a>` : ''}${v.show_extend_skills ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_skills)} data-on-click="${on(v.go_extend_skills)}" data-doc="extend-skills">Skills</a>` : ''}${v.show_extend_clients ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_clients)} data-on-click="${on(v.go_extend_clients)}" data-doc="extend-clients">Clients</a>` : ''}${v.show_extend_publish ? h`<a href="#doc-top"${h.a("a", "class", v.cls_extend_publish)} data-on-click="${on(v.go_extend_publish)}" data-doc="extend-publish">Publish an extension</a>` : ''}</div>` : ''}${v.sec_4 ? h`<div class="dsec"><h4>Automate</h4>${v.show_automate_run ? h`<a href="#doc-top"${h.a("a", "class", v.cls_automate_run)} data-on-click="${on(v.go_automate_run)}" data-doc="automate-run">One-shot runs</a>` : ''}${v.show_automate_serve_attach ? h`<a href="#doc-top"${h.a("a", "class", v.cls_automate_serve_attach)} data-on-click="${on(v.go_automate_serve_attach)}" data-doc="automate-serve-attach">serve and attach</a>` : ''}${v.show_automate_wire ? h`<a href="#doc-top"${h.a("a", "class", v.cls_automate_wire)} data-on-click="${on(v.go_automate_wire)}" data-doc="automate-wire">The wire protocol</a>` : ''}${v.show_automate_sdk ? h`<a href="#doc-top"${h.a("a", "class", v.cls_automate_sdk)} data-on-click="${on(v.go_automate_sdk)}" data-doc="automate-sdk">The SDK</a>` : ''}</div>` : ''}${v.sec_5 ? h`<div class="dsec"><h4>Reference</h4>${v.show_reference_cli ? h`<a href="#doc-top"${h.a("a", "class", v.cls_reference_cli)} data-on-click="${on(v.go_reference_cli)}" data-doc="reference-cli">CLI</a>` : ''}${v.show_reference_config_keys ? h`<a href="#doc-top"${h.a("a", "class", v.cls_reference_config_keys)} data-on-click="${on(v.go_reference_config_keys)}" data-doc="reference-config-keys">Config keys</a>` : ''}${v.show_reference_environment ? h`<a href="#doc-top"${h.a("a", "class", v.cls_reference_environment)} data-on-click="${on(v.go_reference_environment)}" data-doc="reference-environment">Environment variables</a>` : ''}</div>` : ''}${v.sec_6 ? h`<div class="dsec"><h4>Work safely</h4>${v.show_work_safely_trust ? h`<a href="#doc-top"${h.a("a", "class", v.cls_work_safely_trust)} data-on-click="${on(v.go_work_safely_trust)}" data-doc="work-safely-trust">Workspace trust</a>` : ''}${v.show_work_safely_supply_chain ? h`<a href="#doc-top"${h.a("a", "class", v.cls_work_safely_supply_chain)} data-on-click="${on(v.go_work_safely_supply_chain)}" data-doc="work-safely-supply-chain">Grants and the supply chain</a>` : ''}</div>` : ''}${v.nomatch ? h`<p class="nomatch">No page matches “${h.t(v.query)}”. Try a word from a title, like install or manifest.</p>` : ''}</aside
>` : ''}` : h`<button class="o-btn o-btn--outline o-btn--sm" type="button" data-on-click="${on(v.toggleDrawer)}"><ds-icon name="panel-left" size="sm"></ds-icon>Docs</button><span class="t">${h.t(v.curTitle)}</span>`, fns };
      return ds.html`<slot></slot>`;
    }

    rendered() {
      if (this._out) { ds.use('site').mount(this, this._out); return; }
      this.querySelectorAll('[data-spy]').forEach((a) => a.classList.toggle('on', a.getAttribute('href') === '#' + this._spy));
      if (this._scroller && this._shown !== undefined && this._shown !== this._page) this._scroller.scrollTop = 0;
      this._shown = this._page;
    }
  }
  ds.define('site-docs', Docs);
});
