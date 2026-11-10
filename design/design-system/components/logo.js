/* <ds-logo> — the Orrery mark, in every agent state, as vector or pixel art.
     <ds-logo state="running" type="pixel" size="24"></ds-logo>
   Which mark is drawn comes from the DOM, not from the element: the nearest ancestor with data-logo (the body,
   a board, a section…) picks monogram | eccentric | rings | parallel | stencil. With none, OrrLogo.fallback is
   used — one line to change for the whole design. Light surfaces come from the nearest data-theme="paper".
     state     static (default) · idle · thinking · running · needs-you · waiting · done · error · offline ·
               loading (app splash) · loader (in place of a spinner). Aliases: blocked, executing, boot, queued.
     type      default (vector) · pixel (20 × 20 grid, stepped frames)
     size      px of the mark (default 24), or fill to take the host's CSS size. With `wordmark`, the font size.
     wordmark  draw the name: the mark stands in for the O of "orrery".
     plate     the mark on the dark app-icon plate.
     color     any CSS colour (a var() too) for the brand states: the band becomes a two-tone of it (plans, tags).
     shader    the extensions finish: the mark is painted with the colour field the landing uses for extensions —
               every level's colour under the light-streak texture, drifting slowly (still under reduced motion).
               With `color`, the field is that colour instead. Any state; vector only (pixel ignores it).
               <ds-logo shader size="48"></ds-logo>   <ds-logo shader color="#57c98a"></ds-logo>
   Colours are the state tokens (--st-running, --st-blocked, …) so themes recolour it; motion stops under
   prefers-reduced-motion. Native SVG + CSS keyframes inside the shadow root, no JavaScript animation. */
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'), X = ds.use('ds-logo-art'); if (K && X && !done) { done = true; ds.untracked(() => define(K, X)); } });
  function define({ Element, styles, esc }, OrrLogo) {
    const logoLive = new Set();
    ds.define('ds-logo', class extends Element {
      static attributes = ['state', 'type', 'size', 'wordmark', 'plate', 'label', 'color', 'shader', 'grid'];
      static styles = [...styles, ds.css('../design-system/components/logo.css')];
      mounted() { logoLive.add(this); }
      unmounted() { logoLive.delete(this); }
      render() {
        const logo = OrrLogo.resolve(this), state = OrrLogo.state(this.a('state')), light = OrrLogo.light(this);
        let type = (this.a('type', 'default') || 'default').toLowerCase();
        if (type !== 'default' && type !== 'pixel') { console.warn('[ds-logo] type="' + type + '" is unknown. Use default or pixel.'); type = 'default'; }
        const label = this.a('label') || ('Orrery' + (state === 'static' ? '' : ' · ' + state));
        this._key = [logo, state, type, light, this.a('color'), this.has('shader')].join('/');
        const fill = this.a('size') === 'fill', size = fill ? 0 : (parseFloat(this.a('size', '24')) || 24);
        if (fill) this.style.display = this.style.display || 'inline-block';
        const box = (k) => fill ? 'width:' + (k * 100) + '%;height:' + (k * 100) + '%' : 'width:' + (size * k).toFixed(1) + 'px;height:' + (size * k).toFixed(1) + 'px';
        if (this.has('wordmark')) {
          if (this.has('size')) this.style.fontSize = size + 'px';
          if (type === 'pixel') {
            const w = OrrLogo.word(logo, state, light, this.a('color')), u = .053;          // one font pixel = 0.053em, so the O is one x-height
            this.html('<style>' + w.css + '</style><span class="pw" role="img" aria-label="' + esc(label) + '" style="width:' + (w.W * u).toFixed(3) + 'em;height:' + (w.H * u).toFixed(3) + 'em"><svg viewBox="0 0 ' + w.W + ' ' + w.H + '" width="100%" height="100%">' + w.svg + '</svg></span>');
            return;
          }
          const d = OrrLogo.draw(logo, state, type, light, this.a('color'), this.has('shader'));
          this.html('<style>' + d.css + '</style><span class="w" role="img" aria-label="' + esc(label) + '"><span class="m"><svg viewBox="26 26 148 148" fill="none"><defs>' + d.defs + '</defs>' + d.body + '</svg></span><span aria-hidden="true">rrery</span></span>'); this.syncMotion();
          return;
        }
        const d = OrrLogo.draw(logo, state, type, light, this.a('color'), this.has('shader'), parseInt(this.a('grid'), 10) || undefined);
        const svg = '<svg viewBox="0 0 200 200" fill="none" role="img" aria-label="' + esc(label) + '"><defs>' + d.defs + '</defs>' + d.body + '</svg>';
        const inner = this.has('plate')
          ? '<span class="m plate" style="' + box(1) + '"><span class="m" style="' + box(.78) + '">' + svg + '</span></span>'
          : '<span class="m" style="' + box(1) + '">' + svg + '</span>';
        this.html('<style>' + d.css + '</style>' + inner);
        this.syncMotion();
      }
      // A mask's content animates on its own clock in Chrome, so a planet and the gap cut around it drift apart.
      // Give every animation in the mark one start time, two frames after render, once the mask's have started too.
      syncMotion() {
        const root = this.shadowRoot || this;
        if (!root.getAnimations || !document.timeline) return;
        requestAnimationFrame(() => requestAnimationFrame(() => {
          const t0 = document.timeline.currentTime;
          root.getAnimations().forEach((a) => { try { a.startTime = t0; } catch (e) {} });
        }));
      }
      refresh() { const k = [OrrLogo.resolve(this), OrrLogo.state(this.a('state')), (this.a('type', 'default') || 'default').toLowerCase(), OrrLogo.light(this), this.a('color'), this.has('shader')].join('/'); if (k !== this._key) this.render(); }
    });
    // data-logo / data-theme can change anywhere above an element: re-check every live logo when they do
    try {
      new MutationObserver(() => logoLive.forEach((el) => el.refresh())).observe(document.documentElement, { attributes: true, subtree: true, attributeFilter: ['data-logo', 'data-theme'] });
    } catch (e) {}
  }
});
