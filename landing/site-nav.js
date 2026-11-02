/* <orr-site-nav>: what the shared landing header does. Its markup is in each page (written by
   scripts/site/site-nav.mjs) and its look in site-nav.css; this adds the behaviour:
   - [scrolled] once the page, or the docs content panel, has scrolled: the bar turns translucent and blurs;
   - the menu button opens and closes the links on a phone ([open]); following a link closes it;
   - [artboard] on a .dc.html artboard, so it keeps the layout its board was drawn at;
   - an ancestor with overflow:hidden becomes overflow:clip (same clipping, no scroll container), so sticky holds.
   The markup belongs to the page (the canvas runtime renders it), so this never writes inside it. */
(() => {
  if (customElements.get('orr-site-nav')) return;
  class SiteNav extends HTMLElement {
    connectedCallback() {
      if (/\.dc\.html$/.test(location.pathname)) this.setAttribute('artboard', '');
      const unclip = () => {
        if (!this.isConnected) return;
        for (let n = this.parentElement; n && n !== document.body; n = n.parentElement) {
          const c = getComputedStyle(n);
          if (c.overflowX === 'hidden' && c.overflowY === 'hidden') n.style.setProperty('overflow', 'clip');
        }
      };
      unclip(); requestAnimationFrame(unclip); setTimeout(unclip, 400);   // the runtime may attach the page after us
      this._onScroll = (e) => {
        const t = e && e.target && e.target !== document ? e.target : null;
        const y = Math.max(window.scrollY || document.documentElement.scrollTop || 0, t && t.scrollTop ? t.scrollTop : 0);
        if ((y > 8) !== this.hasAttribute('scrolled')) this.toggleAttribute('scrolled', y > 8);
      };
      document.addEventListener('scroll', this._onScroll, { passive: true, capture: true });
      this._onScroll();
      this._onClick = (e) => {
        const btn = e.target.closest && e.target.closest('.sn-menu');
        if (btn && this.contains(btn)) {
          const open = !this.hasAttribute('open');
          this.toggleAttribute('open', open);
          btn.setAttribute('aria-expanded', String(open));
        } else if (e.target.closest && e.target.closest('.sn-links a')) {
          this.removeAttribute('open');
        }
      };
      this.addEventListener('click', this._onClick);
    }
    disconnectedCallback() {
      document.removeEventListener('scroll', this._onScroll, { capture: true });
      this.removeEventListener('click', this._onClick);
    }
  }
  customElements.define('orr-site-nav', SiteNav);
})();
