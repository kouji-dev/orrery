// The design system's shared element base and helpers, provided as ds.use('ds-kit'). Every components/<name>.js
// waits for it (the canvas runs scripts in any order). Element is ds.Base with the contract the elements were written
// against: imperative render() into a .r box, delegatesFocus (static focus), child observation (static watchChildren),
// attrChanged() partial updates, mounted()/unmounted(). Shadow roots adopt components.css (the o-* classes) and
// element.css (the reset); the first render waits until both, and the element's own sheet, have arrived.
(self.DS = self.DS || []).push(function (ds) {
  const esc = (s) => String(s == null ? '' : s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  const emit = (el, name, detail) => el.dispatchEvent(new CustomEvent(name, { detail, bubbles: true, composed: true, cancelable: true }));
  const parseJSON = (s, d) => { if (!s) return d; try { return JSON.parse(s); } catch (e) { console.warn('[orr] bad JSON attribute', e); return d; } };

  /* ── icons: lucide-style stroke set, 24 grid ─────────────────────────── */
  const ICONS = {
    check: '<path d="M20 6 9 17l-5-5"/>',
    x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
    plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
    minus: '<path d="M5 12h14"/>',
    'chevron-down': '<path d="m6 9 6 6 6-6"/>',
    'chevron-up': '<path d="m18 15-6-6-6 6"/>',
    'chevron-left': '<path d="m15 18-6-6 6-6"/>',
    'chevron-right': '<path d="m9 18 6-6-6-6"/>',
    search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
    terminal: '<path d="m4 17 6-6-6-6"/><path d="M12 19h8"/>',
    shield: '<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/>',
    'git-branch': '<path d="M6 3v12"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>',
    'git-commit': '<circle cx="12" cy="12" r="3"/><path d="M3 12h6"/><path d="M15 12h6"/>',
    'git-pull-request': '<circle cx="18" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><path d="M13 6h3a2 2 0 0 1 2 2v7"/><path d="M6 9v12"/>',
    file: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>',
    folder: '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
    'folder-open': '<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>',
    play: '<path d="M6 3l14 9-14 9z"/>',
    pause: '<rect x="14" y="4" width="4" height="16" rx="1"/><rect x="6" y="4" width="4" height="16" rx="1"/>',
    square: '<rect width="18" height="18" x="3" y="3" rx="2"/>',
    stop: '<rect width="14" height="14" x="5" y="5" rx="2"/>',
    bell: '<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>',
    settings: '<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>',
    layers: '<path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/>',
    columns: '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/>',
    message: '<path d="M7.9 20A9 9 0 1 0 4 16.1L2 22Z"/>',
    send: '<path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/>',
    copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
    external: '<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>',
    more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
    user: '<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>',
    cloud: '<path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/>',
    server: '<rect width="20" height="8" x="2" y="2" rx="2"/><rect width="20" height="8" x="2" y="14" rx="2"/><path d="M6 6h.01"/><path d="M6 18h.01"/>',
    relay: '<path d="M4.9 16.1C1 12.2 1 5.8 4.9 1.9"/><path d="M7.8 4.7a6.14 6.14 0 0 0-.8 7.5"/><circle cx="12" cy="9" r="2"/><path d="M16.2 4.8c2 2 2.26 5.11.8 7.47"/><path d="M19.1 1.9a9.96 9.96 0 0 1 0 14.1"/><path d="M9.5 18h5"/><path d="m8 22 4-11 4 11"/>',
    phone: '<rect width="14" height="20" x="5" y="2" rx="2"/><path d="M12 18h.01"/>',
    sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/>',
    moon: '<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>',
    maximize: '<path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/>',
    minimize: '<path d="M8 3v3a2 2 0 0 1-2 2H3"/><path d="M21 8h-3a2 2 0 0 1-2-2V3"/><path d="M3 16h3a2 2 0 0 1 2 2v3"/><path d="M16 21v-3a2 2 0 0 1 2-2h3"/>',
    'arrow-up': '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
    'arrow-down': '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
    'arrow-left': '<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
    'arrow-right': '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
    alert: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
    info: '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>',
    'check-circle': '<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>',
    'x-circle': '<circle cx="12" cy="12" r="10"/><path d="m15 9-6 6"/><path d="m9 9 6 6"/>',
    trash: '<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>',
    edit: '<path d="M21.17 6.81a1 1 0 0 0-3.99-3.99L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/>',
    refresh: '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
    clock: '<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>',
    lock: '<rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
    eye: '<path d="M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0"/><circle cx="12" cy="12" r="3"/>',
    download: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/><path d="M12 15V3"/>',
    upload: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m17 8-5-5-5 5"/><path d="M12 3v12"/>',
    menu: '<path d="M4 6h16"/><path d="M4 12h16"/><path d="M4 18h16"/>',
    filter: '<path d="M22 3H2l8 9.46V19l4 2v-8.54z"/>',
    sparkle: '<path d="M12 3l1.9 5.8L20 11l-6.1 2.2L12 19l-1.9-5.8L4 11l6.1-2.2Z"/>',
    bot: '<path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2"/><path d="M20 14h2"/><path d="M15 13v2"/><path d="M9 13v2"/>',
    cpu: '<rect width="16" height="16" x="4" y="4" rx="2"/><rect width="6" height="6" x="9" y="9" rx="1"/><path d="M15 2v2"/><path d="M15 20v2"/><path d="M2 15h2"/><path d="M2 9h2"/><path d="M20 15h2"/><path d="M20 9h2"/><path d="M9 2v2"/><path d="M9 20v2"/>',
    globe: '<circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/>',
    link: '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
    key: '<circle cx="7.5" cy="15.5" r="5.5"/><path d="m21 2-9.6 9.6"/><path d="m15.5 7.5 3 3L22 7l-3-3"/>',
    help: '<circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>',
    'panel-left': '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>',
    'panel-right': '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M15 3v18"/>',
    home: '<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .71-1.53l7-6a2 2 0 0 1 2.58 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    paperclip: '<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48"/>',
    at: '<circle cx="12" cy="12" r="4"/><path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8"/>',
    zap: '<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>',
    puzzle: '<path d="M15.39 4.39a1 1 0 0 0 1.68-.47 2.5 2.5 0 1 1 3.01 3.01 1 1 0 0 0-.47 1.68l1.68 1.68a2.4 2.4 0 0 1 0 3.42l-1.61 1.61a1 1 0 0 1-1.68-.47 2.5 2.5 0 1 0-3.01 3.01 1 1 0 0 1 .47 1.68l-1.61 1.61a2.4 2.4 0 0 1-3.42 0l-1.68-1.68a1 1 0 0 0-1.68.47 2.5 2.5 0 1 1-3.01-3.01 1 1 0 0 0 .47-1.68l-1.68-1.68a2.4 2.4 0 0 1 0-3.42l1.61-1.61a1 1 0 0 1 1.68.47 2.5 2.5 0 1 0 3.01-3.01 1 1 0 0 1-.47-1.68l1.61-1.61a2.4 2.4 0 0 1 3.42 0z"/>',
    history: '<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>',
    monitor: '<rect width="18" height="11" x="3" y="5" rx="1.5"/><path d="M8 20h8"/><path d="M12 16v4"/>',
    repo: '<path d="M6 3h11a1 1 0 0 1 1 1v16l-3-2-3 2-3-2-3 2V4a1 1 0 0 1 1-1z"/><path d="M9 7h6"/>',
    grip: '<circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/>'
  };
  const ICON_SIZES = { xs: 12, sm: 14, md: 16, lg: 20, xl: 24 };
  function svgIcon(name, size, extra) {
    const body = ICONS[name];
    if (!body && name) console.warn('[orr] unknown icon "' + name + '". Known: ' + Object.keys(ICONS).join(', '));
    const px = ICON_SIZES[size] || (parseFloat(size) || 16);
    return '<svg class="o-icon-svg ' + (extra || '') + '" width="' + px + '" height="' + px + '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + (body || ICONS.square) + '</svg>';
  }

  const styles = [ds.css('../design-system/components.css'), ds.css('../design-system/element.css')];
  // ds.css fills its sheet when the file arrives; an element that measures itself on its first render (ds-session
  // sizes its composer) must see its styles, as it did when they were embedded. One poll per stylesheet set.
  const waits = new WeakMap();
  const filled = (sheets) => sheets.every((s) => s.cssRules.length > 0);
  function whenStyled(sheets) {
    if (!waits.has(sheets)) waits.set(sheets, new Promise((done) => { let n = 0; const t = () => (filled(sheets) || ++n > 300 ? done() : setTimeout(t, 10)); t(); }));
    return waits.get(sheets);
  }

  class Element extends ds.Base {
    static styles = styles;
    attachShadow(init) { return super.attachShadow(Object.assign({}, init, { delegatesFocus: !!this.constructor.focus })); }
    constructor() {
      super();
      this.shadowRoot.innerHTML = '<div class="r"></div>';
      this._r = this.shadowRoot.lastChild;
      this._ready = false;
    }
    connectedCallback() {
      const turn = this._turn = {};
      const go = () => {
        if (this._turn !== turn || !this.isConnected) return;
        this._ready = true;
        this.render();
        if (this.constructor.watchChildren && !this._mo) {
          this._mo = new MutationObserver(() => this.childrenChanged ? this.childrenChanged() : this.render());
          this._mo.observe(this, { childList: true, subtree: true, characterData: true });
        }
        if (this.mounted) this.mounted();
      };
      const sheets = this.constructor.styles;
      if (filled(sheets)) go(); else whenStyled(sheets).then(go);
    }
    disconnectedCallback() { this._turn = null; if (this._mo) { this._mo.disconnect(); this._mo = null; } if (this.unmounted) this.unmounted(); }
    attributeChangedCallback(name, oldV, newV) {
      if (!this._ready || oldV === newV) return;
      if (this.attrChanged && this.attrChanged(name, newV)) return;
      this.render();
    }
    a(n, d) { const v = this.getAttribute(n); return v == null ? (d === undefined ? '' : d) : v; }
    has(n) { return this.hasAttribute(n); }
    $$(sel) { return Array.from(this.shadowRoot.querySelectorAll(sel)); }
    html(s) { this._r.innerHTML = s; }
    render() {}
  }

  /* selection inside a group is derived, never written onto the children: the canvas runtime (React) owns
     light-DOM attributes and drops ones it did not set. A child is selected when it has `selected` itself, or when
     its group's `value` equals its `value`; with no value anywhere, `firstDefault` groups select their first child. */
  function groupSelected(child, groupTag, childTag, firstDefault) {
    if (child.hasAttribute('selected')) return true;
    const g = child.parentElement && child.parentElement.closest(groupTag);
    if (!g) return false;
    if (g.hasAttribute('value')) return g.getAttribute('value') === child.getAttribute('value');
    if (!firstDefault) return false;
    const kids = Array.from(g.querySelectorAll(childTag));
    return !kids.some((k) => k.hasAttribute('selected')) && kids[0] === child;
  }
  function refreshKids(group, childTag) {
    group.querySelectorAll(childTag).forEach((k) => { if (k._ready) k.render(); });
  }

  /* shared: roving selection for groups of child elements (tabs, seg, list) */
  function groupKeys(host, childSel, e, horizontal) {
    const items = Array.from(host.querySelectorAll(childSel)).filter((c) => !c.hasAttribute('disabled') && !c.hidden);
    if (!items.length) return;
    const cur = items.findIndex((c) => c === document.activeElement || c.contains(document.activeElement) || c.matches(':focus-within'));
    const next = horizontal ? ['ArrowRight', 'ArrowLeft'] : ['ArrowDown', 'ArrowUp'];
    let i = cur;
    if (e.key === next[0]) i = cur < 0 ? 0 : (cur + 1) % items.length;
    else if (e.key === next[1]) i = cur <= 0 ? items.length - 1 : cur - 1;
    else if (e.key === 'Home') i = 0;
    else if (e.key === 'End') i = items.length - 1;
    else return null;
    e.preventDefault();
    items[i].focus();
    return items[i];
  }

  /* overlay base: ds-dialog, ds-sheet (their css: components/dialog.css, sheet.css) */
  class Overlay extends Element {
    static focus = true;
    get local() { return !!(this.has('inline') || this.closest('.o-sheet-host')); }
    close(reason) {
      if (emit(this, 'ds-close', { reason })) this.removeAttribute('open');
    }
    wire() {
      const scrim = this.$('.o-scrim');
      if (!scrim) return;
      scrim.addEventListener('mousedown', (e) => { if (e.target === scrim && !this.has('persistent')) this.close('scrim'); });
      this.$$('[data-close]').forEach((b) => b.addEventListener('click', () => this.close('button')));
      const panel = this.$('[role="dialog"]');
      panel.addEventListener('keydown', (e) => {
        if (e.key === 'Escape' && !this.has('persistent')) { e.stopPropagation(); this.close('escape'); }
        if (e.key === 'Tab') this.trap(e, panel);
      });
      this.$$('slot').forEach((s) => {
        const sync = () => { const box = s.closest('[data-slotbox]'); if (box) box.hidden = !s.assignedNodes({ flatten: true }).some((n) => n.nodeType === 1 || n.textContent.trim()); };
        s.addEventListener('slotchange', sync); sync();
      });
      if (!this.has('nofocus')) requestAnimationFrame(() => { const f = this.focusables(panel)[0]; (f || panel).focus({ preventScroll: true }); });
    }
    focusables(panel) {
      const sel = 'button:not([disabled]),[href],input:not([disabled]),select,textarea,[tabindex]:not([tabindex="-1"]),ds-button:not([disabled]),ds-input,ds-textarea,ds-select,ds-switch,ds-checkbox';
      const inner = Array.from(panel.querySelectorAll('[data-close]'));
      const light = Array.from(this.querySelectorAll(sel)).filter((el) => !el.closest('[hidden]'));
      return light.concat(inner);
    }
    trap(e, panel) {
      const f = this.focusables(panel); if (!f.length) return;
      const act = this.shadowRoot.activeElement || document.activeElement;
      const i = f.findIndex((el) => el === act || el.contains(act));
      if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0].focus(); }
    }
  }

  /* selectable groups: ds-tabs/ds-tab, ds-seg/ds-seg-opt, ds-choices/ds-choice */
  function groupClass(tag, childTag, wrapCls, role, childRole, selAttr) {
    return class extends Element {
      static attributes = ['value', 'block', 'size', 'label', 'card', 'columns'];
      mounted() {
        this.addEventListener('click', (e) => {
          const c = e.target.closest(childTag);
          if (!c || !this.contains(c) || c.hasAttribute('disabled')) return;
          this.select(c.getAttribute('value'), true);
        });
        this.addEventListener('keydown', (e) => {
          const c = groupKeys(this, childTag, e, true);
          if (c && wrapCls === 'o-seg') this.select(c.getAttribute('value'), true);
          if (c && wrapCls === 'o-tabs') this.select(c.getAttribute('value'), true);
        });
        this._mo2 = new MutationObserver(() => this.sync());
        this._mo2.observe(this, { childList: true });
      }
      unmounted() { if (this._mo2) this._mo2.disconnect(); }
      get value() { return this.getAttribute('value'); }
      set value(v) { this.setAttribute('value', v); }
      select(v, user) {
        if (v == null) return;
        const changed = v !== this.getAttribute('value');
        this.setAttribute('value', v);
        if (user && changed) emit(this, 'ds-change', { value: v });
      }
      sync() { refreshKids(this, childTag); }
      render() {
        const s = this.a('size');
        this.html('<div class="' + wrapCls + (this.has('block') ? ' ' + wrapCls + '--block' : '') + (s === 'tap' ? ' ' + wrapCls + '--tap' : '') + (this.has('card') ? ' ' + wrapCls + '--card' : '') + '" role="' + role + '"' + (this.has('columns') ? ' style="--n:' + esc(this.a('columns')) + '"' : '') + (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + '><slot></slot></div>');
        this.sync();
      }
    };
  }
  function groupItemClass(tag, childTag, wrapCls, role, childRole, selAttr) {
    return class extends Element {
      static attributes = ['selected', 'disabled', 'icon', 'value', 'count'];
      static focus = true;
      render() {
        const on = groupSelected(this, tag, childTag, true);
        const card = wrapCls === 'o-choices' && !!this.closest(tag) && this.closest(tag).hasAttribute('card');
        this.html('<button type="button" class="' + (wrapCls === 'o-tabs' ? 'o-tab' : wrapCls === 'o-choices' ? 'o-choice' + (card ? ' o-choice--card' : '') : 'o-seg__opt') + '" style="width:100%" role="' + childRole + '" ' + selAttr + '="' + on + '" tabindex="' + (on ? '0' : '-1') + '"' + (this.has('disabled') ? ' disabled' : '') + '>' +
          (this.has('icon') ? svgIcon(this.a('icon'), 'sm') : '') + '<slot></slot>' + (this.has('count') ? '<span class="o-badge o-badge--neutral">' + esc(this.a('count')) + '</span>' : '') + '</button>');
      }
    };
  }

  /* form fields: ds-input, ds-textarea, ds-select */
  class Field extends Element {
    static focus = true;
    get value() { const c = this.$('.ctl'); return c ? c.value : this.a('value'); }
    set value(v) { this.setAttribute('value', v); }
    attrChanged(name, v) {
      if (name === 'value') { const c = this.$('.ctl'); if (c && c.value !== (v || '')) c.value = v || ''; return true; }
      return false;
    }
    shell(control) {
      const id = 'f', err = this.a('error'), hint = this.a('hint');
      return '<label class="o-field' + (err ? ' o-field--error' : '') + '" for="' + id + '">' +
        (this.has('label') ? '<span class="o-label">' + esc(this.a('label')) + '</span>' : '') + control +
        (err ? '<span class="o-error" id="m">' + svgIcon('alert', 'xs') + esc(err) + '</span>' : hint ? '<span class="o-hint" id="m">' + esc(hint) + '</span>' : '') + '</label>';
    }
    common() {
      return ' id="f" class="ctl ' + this.ctlClass() + '"' + (this.has('placeholder') ? ' placeholder="' + esc(this.a('placeholder')) + '"' : '') +
        (this.has('disabled') ? ' disabled' : '') + (this.has('readonly') ? ' readonly' : '') + (this.has('required') ? ' required' : '') +
        (this.has('name') ? ' name="' + esc(this.a('name')) + '"' : '') + (this.a('error') ? ' aria-invalid="true"' : '') +
        ((this.a('error') || this.a('hint')) ? ' aria-describedby="m"' : '') + (!this.has('label') && this.has('aria-label') ? ' aria-label="' + esc(this.a('aria-label')) + '"' : '');
    }
    wire() {
      const c = this.$('.ctl');
      c.addEventListener('input', () => emit(this, 'ds-change', { value: c.value }));
    }
  }

  /* ds-switch / ds-checkbox */
  function toggleClass(tag, kind) {
    return class extends Element {
      static attributes = ['checked', 'disabled', 'label', 'indeterminate'];
      static focus = true;
      get checked() { return this.has('checked'); }
      set checked(v) { this.toggleAttribute('checked', !!v); }
      render() {
        const on = this.has('checked'), mixed = kind === 'check' && this.has('indeterminate');
        const box = kind === 'switch' ? '<span class="o-switch__track"></span>' :
          '<span class="o-check__box">' + (mixed ? '<svg viewBox="0 0 24 24" style="opacity:1"><path d="M6 12h12"/></svg>' : '<svg viewBox="0 0 24 24"><path d="M20 6 9 17l-5-5"/></svg>') + '</span>';
        this.html('<button type="button" class="o-' + kind + '" role="' + (kind === 'switch' ? 'switch' : 'checkbox') + '" aria-checked="' + (mixed ? 'mixed' : on) + '"' +
          (this.has('disabled') ? ' disabled aria-disabled="true"' : '') + ' style="background:none;border:0;padding:0;text-align:left">' + box +
          '<span><slot>' + esc(this.a('label')) + '</slot></span></button>');
        this.$('button').addEventListener('click', () => {
          if (this.has('disabled')) return;
          this.removeAttribute('indeterminate');
          this.toggleAttribute('checked', !on);
          emit(this, 'ds-change', { value: !on });
        });
      }
    };
  }

  /* ds-toast / ds-banner */
  const TONE_ICON = { info: 'info', ok: 'check-circle', warn: 'alert', attn: 'alert', error: 'x-circle', accent: 'sparkle' };

  // the old global, kept for exported HTML that reads it
  window.OrrerySystem = { icons: Object.keys(ICONS), version: '1.0.0', kit: { OrrElement: Element, def: ds.define, esc: esc, emit: emit, svgIcon: svgIcon } };
  ds.provide('ds-kit', { Element, styles, esc, emit, parseJSON, svgIcon, ICONS, groupSelected, refreshKids, groupKeys, Overlay, Field, groupClass, groupItemClass, toggleClass, TONE_ICON });
});
