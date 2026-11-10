// <genui-pane side="right" tab="standup" variant="compact" open="" focus=""> — pane.left or pane.right. Several mods in
// one pane are tabs (.o-tabs), each named after its mod; the pane reopens on the last tab used (decision 0124 §4).
// `tab` pins the first tab shown (an example page) and then switches locally; `open` shows pane.left without the
// ADE's toggle; `focus` rings the pane.
(self.DS = self.DS || []).push(function (ds) {
  class Pane extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/genui.css')];
    static attributes = ['side', 'variant', 'open', 'tab', 'focus'];

    constructor() {
      super();
      this.picked = ds.signal(null); // a tab chosen in this pane, when `tab` pins it
    }

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const side = this.attr('side') || 'right';
      if (side === 'left' && !this.flag('open') && !g.leftOpen.value) return ds.html``;
      const mods = g.mods.filter((m) => m.place === `pane.${side}`);
      const want = this.picked.value || this.attr('tab') || g.paneTab.value[side];
      const active = mods.some((m) => m.id === want) ? want : mods[0].id;
      return ds.html`<section class="pane ${this.flag('focus') ? 'ring' : ''}" aria-label="pane.${side}">
        <div class="o-tabs" role="tablist" aria-label="Mods in pane.${side}">
          ${mods.map((m) => ds.html`<button type="button" class="o-tab" role="tab" data-id="${m.id}"
            aria-selected="${m.id === active ? 'true' : 'false'}" tabindex="${m.id === active ? '0' : '-1'}">${m.title}</button>`)}
          <span class="where">pane.${side}</span>
        </div>
        <div class="pane-body" role="tabpanel"><genui-mod mod="${active}" variant="${this.attr('variant') || ''}"></genui-mod></div>
      </section>`;
    }

    rendered() {
      const g = ds.use('genui');
      if (!g) return;
      const side = this.attr('side') || 'right';
      // a closed pane.left takes no room in the frame
      this.style.display = side === 'left' && !this.flag('open') && !g.leftOpen.value ? 'none' : '';
      const pick = (id) => { if (this.attr('tab') !== null) this.picked.value = id; else g.openTab(side, id); };
      const tabs = [...this.shadowRoot.querySelectorAll('[role="tab"]')];
      tabs.forEach((t, i) => {
        t.addEventListener('click', () => pick(t.dataset.id));
        t.addEventListener('keydown', (e) => {
          const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
          if (step) pick(tabs[(i + step + tabs.length) % tabs.length].dataset.id);
        });
      });
    }
  }
  ds.define('genui-pane', Pane);
});
