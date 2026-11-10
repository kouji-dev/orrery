// <ds-consent> — asks to run a command: allow once, always, or deny (y / a / n).
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, svgIcon }) {
    /* ═══ ds-consent ═══ command, rule, age, heading. Buttons Allow once / Always / Deny; keys y / a / n (Esc = deny) while focus is inside.
       ds-select {value: "once" | "always" | "deny"}; sets `decided`. */
    ds.define('ds-consent', class extends Element {
      static attributes = ['command', 'rule', 'age', 'heading', 'decided', 'tool'];
      static focus = true;
      static styles = [...styles, ds.css('../design-system/components/consent.css')];
      mounted() {
        this.addEventListener('keydown', (e) => {
          if (this.has('decided') || e.ctrlKey || e.metaKey || e.altKey) return;
          const k = e.key.toLowerCase();
          const v = k === 'y' ? 'once' : k === 'a' ? 'always' : (k === 'n' || k === 'escape') ? 'deny' : null;
          if (v) { e.preventDefault(); this.decide(v); }
        });
      }
      decide(v) { if (emit(this, 'ds-select', { value: v })) this.setAttribute('decided', v); }
      render() {
        const d = this.a('decided');
        const lab = { once: 'Allowed once', always: 'Always allowed', deny: 'Denied' };
        this.html('<section class="o-consent" role="group" aria-label="Permission request">' +
          '<div class="o-consent__head">' + svgIcon('shield', 'md') + '<span>' + esc(this.a('heading', 'Run this command?')) + '</span>' +
          (this.has('tool') ? '<span class="o-badge o-badge--neutral">' + esc(this.a('tool')) + '</span>' : '') +
          (this.has('age') ? '<span class="o-consent__age">' + esc(this.a('age')) + '</span>' : '') + '</div>' +
          '<div class="o-consent__cmd">' + esc(this.a('command')) + '</div>' +
          (this.has('rule') ? '<div class="o-consent__rule">Always adds the rule <code>' + esc(this.a('rule')) + '</code></div>' : '') +
          '<slot></slot>' +
          (d ? '<div class="o-consent__actions"><span class="o-pill o-pill--' + (d === 'deny' ? 'blocked' : 'done') + '">' + esc(lab[d] || d) + '</span></div>' :
            '<div class="o-consent__actions">' +
            '<button class="o-btn" type="button" data-v="once">Allow once<span class="o-kbd"><kbd class="o-kbd__key">Y</kbd></span></button>' +
            '<button class="o-btn o-btn--outline" type="button" data-v="always">Always<span class="o-kbd"><kbd class="o-kbd__key">A</kbd></span></button>' +
            '<button class="o-btn o-btn--ghost" type="button" data-v="deny">Deny<span class="o-kbd"><kbd class="o-kbd__key">N</kbd></span></button></div>') + '</section>');
        this.$$('[data-v]').forEach((b) => b.addEventListener('click', () => this.decide(b.dataset.v)));
      }
    });
  }
});
