// <ds-cmd-palette> — the command palette: type to filter, arrows to move, Enter to run.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, svgIcon, refreshKids }) {
    /* ═══ ds-cmd-palette / ds-cmd-item ═══ open, placeholder, inline (no scrim). Type to filter, ↑↓ move, Enter run, Esc close. */
    ds.define('ds-cmd-palette', class extends Element {
      static attributes = ['open', 'placeholder', 'inline'];
      static focus = true;
      static watchChildren = true;
      static styles = [...styles, ds.css('../design-system/components/cmd-palette.css')];
      childrenChanged() { const i = this.$('input'); if (i) this.filter(i.value); }
      items() { return Array.from(this.querySelectorAll('ds-cmd-item')); }
      visible() { return this.items().filter((i) => !i.hidden); }
      setActive(it) { this._activeEl = it || null; refreshKids(this, 'ds-cmd-item'); if (it) { const list = this.$('.o-palette__list'); if (list) { const r = it.getBoundingClientRect(), lr = list.getBoundingClientRect(); if (r.top < lr.top) list.scrollTop -= lr.top - r.top; else if (r.bottom > lr.bottom) list.scrollTop += r.bottom - lr.bottom; } } }
      close() { if (emit(this, 'ds-close', {})) this.removeAttribute('open'); }
      run(it) { if (!it) return; if (emit(this, 'ds-select', { value: it.getAttribute('value') || it.textContent.trim() }) && !this.has('inline')) this.close(); }
      filter(q) {
        q = q.trim().toLowerCase();
        this.items().forEach((i) => { i.hidden = !!q && !(i.textContent + ' ' + (i.getAttribute('group') || '') + ' ' + (i.getAttribute('sub') || '')).toLowerCase().includes(q); });
        const v = this.visible(); this.setActive(v[0]);
        this.$('.o-palette__empty').hidden = v.length > 0;
      }
      render() {
        if (!this.has('open')) { this.html(''); return; }
        const local = this.has('inline') || this.closest('.o-sheet-host');
        const pal = '<div class="o-palette" role="dialog" aria-modal="' + !this.has('inline') + '" aria-label="Command palette">' +
          '<div class="o-palette__input">' + svgIcon('search', 'sm') + '<input type="text" role="combobox" aria-expanded="true" aria-label="Search commands" placeholder="' + esc(this.a('placeholder', 'Type a command or search')) + '"></div>' +
          '<div class="o-palette__list" role="listbox"><slot></slot><div class="o-palette__empty" hidden>No matching commands</div></div>' +
          '<div class="o-palette__foot"><span><span class="o-kbd"><kbd class="o-kbd__key">↑</kbd><kbd class="o-kbd__key">↓</kbd></span> move</span><span><span class="o-kbd"><kbd class="o-kbd__key">Enter</kbd></span> run</span><span><span class="o-kbd"><kbd class="o-kbd__key">Esc</kbd></span> close</span></div></div>';
        this.html(this.has('inline') ? pal : '<div class="o-scrim o-scrim--palette' + (local ? ' o-scrim--local' : '') + '">' + pal + '</div>');
        const input = this.$('input');
        input.addEventListener('input', () => this.filter(input.value));
        input.addEventListener('keydown', (e) => {
          const v = this.visible(); const i = v.indexOf(this._activeEl);
          if (e.key === 'ArrowDown') { e.preventDefault(); this.setActive(v[(i + 1) % v.length]); }
          else if (e.key === 'ArrowUp') { e.preventDefault(); this.setActive(v[(i - 1 + v.length) % v.length]); }
          else if (e.key === 'Enter') { e.preventDefault(); this.run(v[i]); }
          else if (e.key === 'Escape') { e.preventDefault(); this.close(); }
        });
        const scrim = this.$('.o-scrim');
        if (scrim) scrim.addEventListener('mousedown', (e) => { if (e.target === scrim) this.close(); });
        this.addEventListener('click', this._click || (this._click = (e) => { const it = e.target.closest('ds-cmd-item'); if (it && this.contains(it)) this.run(it); }));
        this.filter('');
        if (!this.has('inline')) requestAnimationFrame(() => input.focus({ preventScroll: true }));
      }
    });
  }
});
