/* <ds-site-nav>: what the shared landing header does. Its markup is in each page (written by
   scripts/site/site-nav.mjs) and its look in site-nav.css; this adds the behaviour:
   - [scrolled] once the page, or the docs content panel, has scrolled: the bar turns translucent and blurs;
   - the menu button opens and closes the links on a phone ([open]); following a link closes it;
   - [artboard] on a .dc.html artboard, so it keeps the layout its board was drawn at;
   - an ancestor with overflow:hidden becomes overflow:clip (same clipping, no scroll container), so sticky holds.
   The markup belongs to the page (the canvas runtime renders it), so this never writes inside it. */
(self.DS = self.DS || []).push(function (ds) {
  class SiteNav extends ds.Base {
    connectedCallback() {
      super.connectedCallback();   // ds.Base renders a bare <slot>: the page's own markup shows through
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
      // site-motion.css: its parallax runs only where the page itself scrolls ([data-scrolls]); its reveal marks every
      // block below the hero and lets it in the first time it is on screen, however the page is scrolled
      const root = document.documentElement;
      this._fits = () => root.toggleAttribute('data-scrolls', root.scrollHeight > innerHeight + 40);
      this._fits(); addEventListener('resize', this._fits);
      try { this._ro = new ResizeObserver(this._fits); this._ro.observe(document.body); } catch (e) {}
      const GRID = '.grid, .tgrid, .prices, .tiers';
      const BLOCKS = `main > section:not(:first-child) > .wrap > :not(${GRID}), main > section:not(:first-child) > .wrap > :is(${GRID}) > *`;
      const reveal = () => {
        if (!this.isConnected || !('IntersectionObserver' in window)) return;
        if (!getComputedStyle(root).getPropertyValue('--sm').trim()) return;   // no site-motion.css, or reduced motion
        this._io = this._io || new IntersectionObserver((es) => {
          for (const e of es) if (e.isIntersecting) { e.target.setAttribute('data-sm-in', ''); this._io.unobserve(e.target); }
        });
        root.setAttribute('data-sm', '');
        document.querySelectorAll(BLOCKS).forEach((el) => {
          if (el.hasAttribute('data-sm-el')) return;
          if (el.parentElement.matches(GRID)) el.style.setProperty('--sm-d', Math.min(Array.prototype.indexOf.call(el.parentElement.children, el), 4) * 90 + 'ms');
          el.setAttribute('data-sm-el', ''); this._io.observe(el);
        });
      };
      reveal(); requestAnimationFrame(reveal); setTimeout(reveal, 400);   // the runtime may render the page after us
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
      super.disconnectedCallback();
      document.removeEventListener('scroll', this._onScroll, { capture: true });
      removeEventListener('resize', this._fits); if (this._ro) this._ro.disconnect(); if (this._io) this._io.disconnect();
      this.removeEventListener('click', this._onClick);
    }
  }
  ds.define('ds-site-nav', SiteNav);
});
