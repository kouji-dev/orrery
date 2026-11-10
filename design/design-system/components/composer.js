// <ds-composer> — the message box: Enter sends, Shift+Enter breaks a line, busy shows Stop.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, svgIcon }) {
    /* ═══ ds-composer ═══ Enter sends (ds-submit {value}), Shift+Enter = newline; `busy` swaps Send for Stop (ds-stop). Slots: tools, meta. */
    ds.define('ds-composer', class extends Element {
      static attributes = ['busy', 'placeholder', 'value', 'disabled'];
      static focus = true;
      static styles = [...styles, ds.css('../design-system/components/composer.css')];
      get value() { const t = this.$('textarea'); return t ? t.value : this.a('value'); }
      set value(v) { this.setAttribute('value', v); }
      attrChanged(n, v) {
        if (n === 'value') { const t = this.$('textarea'); if (t && t.value !== (v || '')) t.value = v || ''; return true; }
        if (n === 'busy') { this.paintBusy(); return true; }
        return false;
      }
      paintBusy() {
        const busy = this.has('busy');
        const box = this.$('.o-composer'); if (!box) return;
        box.setAttribute('aria-busy', String(busy));
        this.$('[data-send]').hidden = busy; this.$('[data-stop]').hidden = !busy;
      }
      render() {
        this.html('<div class="o-composer"><textarea class="o-composer__input" rows="2" aria-label="Message" placeholder="' + esc(this.a('placeholder', 'Ask, or type / for commands')) + '"' + (this.has('disabled') ? ' disabled' : '') + '>' + esc(this.a('value')) + '</textarea>' +
          '<div class="o-composer__bar"><slot name="tools"></slot><span class="o-composer__spacer"></span><slot name="meta"></slot>' +
          '<button class="o-btn o-btn--sm" type="button" data-send aria-label="Send">' + svgIcon('send', 'sm') + 'Send</button>' +
          '<button class="o-btn o-btn--outline o-btn--sm" type="button" data-stop aria-label="Stop">' + svgIcon('stop', 'sm') + 'Stop</button></div></div>');
        const t = this.$('textarea');
        const send = () => { const v = t.value; if (!v.trim() || this.has('busy')) return; if (emit(this, 'ds-submit', { value: v })) { t.value = ''; emit(this, 'ds-change', { value: '' }); } };
        t.addEventListener('keydown', (e) => {
          if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); send(); }
          if (e.key === 'Escape' && this.has('busy')) { e.preventDefault(); emit(this, 'ds-stop', {}); }
        });
        t.addEventListener('input', () => { t.style.height = 'auto'; t.style.height = Math.min(t.scrollHeight, 240) + 'px'; emit(this, 'ds-change', { value: t.value }); });
        this.$('[data-send]').addEventListener('click', send);
        this.$('[data-stop]').addEventListener('click', () => emit(this, 'ds-stop', {}));
        this.paintBusy();
      }
    });
  }
});
