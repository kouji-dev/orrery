// design/landing/shared/components/iso-stack.js — <site-iso-stack>: the isometric harness stack on the home page.
// It wraps the stack's static markup and brings it to life: the levels light up in turn (all, each level, the
// extensions, the languages), a pill or a segment picks one, and the stage tilts with the pointer.
// Inside, data-pick="<0-8|all|ext|lang>" picks a level and data-tilt marks the stage. prefix="oi-" (the default)
// is the class prefix the page's CSS uses.
(self.DS = self.DS || []).push(function (ds) {
  class IsoStack extends ds.Base {
    static styles = [ds.css('shared/components/iso-stack.css')];
    static attributes = ['prefix'];
    constructor() { super(); this._at = ds.signal({ lv: 'all', ph: 'b' }); }

    connectedCallback() {
      super.connectedCallback();
      this.go('all', 'b');
      if (this._wired) return;
      this._wired = true;
      this.addEventListener('click', (e) => {
        const p = e.target.closest('[data-pick]');
        if (p && this.contains(p)) { const k = p.dataset.pick; this.go(/^\d$/.test(k) ? Number(k) : k, 'b'); }
      });
      this.addEventListener('mousemove', (e) => {
        const el = e.target.closest('[data-tilt]'); if (!el) return;
        const r = el.getBoundingClientRect();
        el.style.setProperty('--mx', (((e.clientX - r.left) / r.width) - 0.5) * 2);
        el.style.setProperty('--my', (((e.clientY - r.top) / r.height) - 0.5) * 2);
      });
      this.addEventListener('mouseout', (e) => {
        const el = e.target.closest('[data-tilt]');
        if (el && !el.contains(e.relatedTarget)) { el.style.setProperty('--mx', 0); el.style.setProperty('--my', 0); }
      });
    }

    // the cycle: all → 0 → 0 lit → 1 → … → 8 lit → the extensions → the languages → all
    go(lv, ph) {
      clearTimeout(this._t);
      this._at.value = { lv, ph };
      const next = lv === 'all' ? [0, 'b', 6400] : lv === 'ext' ? ['lang', 'b', 8000] : lv === 'lang' ? ['all', 'b', 8500]
        : ph === 'b' ? [lv, 'y', 3400] : [lv === 8 ? 'ext' : lv + 1, 'b', 4600];
      this._t = setTimeout(() => this.go(next[0], next[1]), next[2]);
    }

    render() {
      const { lv, ph } = this._at.value, p = this.attr('prefix') ?? 'oi-';
      this._cls = p + 'iso-lv ' + p + 'lv-' + lv + ' ' + p + 'p' + ph;
      return ds.html`<slot></slot>`;
    }

    rendered() { const stack = this.firstElementChild; if (stack) stack.className = this._cls; }
    disconnectedCallback() { super.disconnectedCallback(); clearTimeout(this._t); }
  }
  ds.define('site-iso-stack', IsoStack);
});
