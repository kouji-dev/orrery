// <ds-tool-call> — a tool call row with its state, argument, time and output.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, svgIcon }) {
    /* ═══ ds-tool-call ═══ name, state (running|ok|error), arg, time, open; default slot = output */
    ds.define('ds-tool-call', class extends Element {
      static attributes = ['name', 'state', 'arg', 'time', 'open', 'compact', 'meta'];
      static focus = true;
      static styles = [...styles, ds.css('../design-system/components/tool-call.css')];
      render() {
        const st = this.a('state', 'running'), open = this.has('open');
        if (this.has('compact')) {
          const dot = st === 'running' ? 'running' : st === 'error' ? 'blocked' : 'done';
          this.html('<div class="o-tool o-tool--row" data-state="' + esc(st) + '"' + (open ? ' data-open' : '') + '>' +
            '<button type="button" class="o-tool__head" aria-expanded="' + open + '"><span class="o-dot o-dot--sm o-dot--' + dot + (st === 'running' ? ' o-dot--pulse' : '') + '" aria-label="' + esc(st) + '"></span>' +
            '<span class="o-tool__name">' + esc(this.a('name')) + '</span><span class="o-tool__arg">' + esc(this.a('arg')) + '</span>' +
            (this.has('meta') ? '<span class="o-tool__meta">' + esc(this.a('meta')) + '</span>' : '') +
            (this.has('time') ? '<span class="o-tool__meta">' + esc(this.a('time')) + '</span>' : '') + svgIcon('chevron-right', 'xs', 'o-tool__chev') + '</button>' +
            '<div class="o-tool__body"' + (open ? '' : ' hidden') + '><slot></slot></div></div>');
          this.$('.o-tool__head').addEventListener('click', () => { this.toggleAttribute('open'); emit(this, 'ds-change', { value: this.has('open') }); });
          return;
        }
        const ico = st === 'running' ? '<span class="o-spin o-spin--sm"></span>' : svgIcon(st === 'error' ? 'x-circle' : 'check-circle', 'sm');
        this.html('<div class="o-tool" data-state="' + esc(st) + '"' + (open ? ' data-open' : '') + '>' +
          '<button type="button" class="o-tool__head" aria-expanded="' + open + '">' + svgIcon('chevron-right', 'xs', 'o-tool__chev') + '<span class="o-tool__state" aria-label="' + esc(st) + '">' + ico + '</span>' +
          '<span class="o-tool__name">' + esc(this.a('name')) + '</span><span class="o-tool__arg">' + esc(this.a('arg')) + '</span>' +
          (this.has('time') ? '<span class="meta" style="color:var(--ink-4);font-variant-numeric:tabular-nums">' + esc(this.a('time')) + '</span>' : '') + '</button>' +
          '<div class="o-tool__body"' + (open ? '' : ' hidden') + '><slot></slot></div></div>');
        this.$('.o-tool__head').addEventListener('click', () => { this.toggleAttribute('open'); emit(this, 'ds-change', { value: this.has('open') }); });
      }
    });
  }
});
