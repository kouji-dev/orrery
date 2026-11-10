// design/cloud-landing/shared/components/iso-hero.js — <cloudsite-iso-hero prefix="oi-">: the isometric hero of the
// Cloud pages. It wraps the hero's static markup and tells its story chapter by chapter, every 6.5 s: the session
// runs, is asked, answered, … A click on a chapter (data-go="0-5") jumps there and the story carries on from it; the
// stage (data-tilt) tilts with the pointer. Inside, it keeps in step: the hero's class (data-hero), the chip's dot
// (data-chip-dot) and words (data-chip) and the core's logo state (data-core). prefix is the class prefix the
// page's CSS uses ("oi-" on the home page, "" on the hero board).
(self.DS = self.DS || []).push(function (ds) {
  class IsoHero extends ds.Base {
    static styles = [ds.css('shared/components/iso-hero.css')];
    static attributes = ['prefix'];
    constructor() { super(); this._c = ds.signal(0); }

    connectedCallback() {
      super.connectedCallback();
      this.go(0);
      if (this._wired) return;
      this._wired = true;
      this.addEventListener('click', (e) => {
        const b = e.target.closest('[data-go]');
        if (b && this.contains(b)) this.go(Number(b.dataset.go));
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

    go(c) { clearTimeout(this._t); this._c.value = c; this._t = setTimeout(() => this.go((c + 1) % 6), 6500); }

    render() {
      const c = this._c.value, p = this.attr('prefix') ?? 'oi-', ask = c === 3, ok = c === 4;
      this._at = {
        hero: p + 'iso-hero ' + p + 'c' + c,
        core: ask ? 'waiting' : ok ? 'done' : 'running',
        chip: ask ? 'needs you' : ok ? 'answered' : c === 5 ? 'running · you are away' : 'running',
        dot: ask ? p + 'ask' : ok ? p + 'ok' : '',
      };
      return ds.html`<slot></slot>`;
    }

    rendered() {
      const a = this._at;
      this.querySelectorAll('[data-hero]').forEach((n) => { n.className = a.hero; });
      this.querySelectorAll('[data-core]').forEach((n) => n.setAttribute('state', a.core));
      this.querySelectorAll('[data-chip]').forEach((n) => { n.textContent = a.chip; });
      this.querySelectorAll('[data-chip-dot]').forEach((n) => { n.className = a.dot; });
    }

    disconnectedCallback() { super.disconnectedCallback(); clearTimeout(this._t); }
  }
  ds.define('cloudsite-iso-hero', IsoHero);
});
