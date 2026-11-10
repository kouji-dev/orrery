// <genui-composer variant="compact"> — the input (.o-composer). A mod's prompt.stage fills it and the person sends;
// for another agent, the model and mode chips come from its ACP config options (decision 0126 §4).
(self.DS = self.DS || []).push(function (ds) {
  class Composer extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/genui.css')];
    static attributes = ['variant', 'session'];

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const s = g.sessions.find((x) => x.id === (this.attr('session') || g.current.value)) || g.sessions[0];
      const staged = g.staged.value;
      return ds.html`<div class="${this.attr('variant') === 'compact' ? '' : 'wrap last'}"><div class="o-composer">
        <div class="o-composer__input">${staged || ds.html`<span class="nr">Message ${s.agent}${s.via ? ' through ACP' : ''}</span>`}</div>
        <div class="o-composer__bar">
          <button type="button" class="o-composer__chip">${s.external ? 'model · from the agent' : s.model}</button>
          <button type="button" class="o-composer__chip">${s.external ? 'mode · Ask before edits' : 'mode · Default'}</button>
          ${[['left', g.leftOpen], ['right', g.rightOpen]].map(([side, open]) => {
            const mods = g.mods.filter((m) => m.place === `pane.${side}`);
            return ds.html`<button type="button" class="o-composer__chip pane-toggle" data-side="${side}" aria-pressed="${open.value ? 'true' : 'false'}"
              title="pane.${side} holds ${mods.map((m) => m.title).join(' and ')}; hidden, its mods keep running">${side === 'left' ? 'Left' : 'Right'} pane · ${mods.length}</button>`;
          })}
          <span class="o-composer__spacer"></span>
          ${staged ? ds.html`<button type="button" class="o-btn o-btn--ghost o-btn--sm clear">Clear</button>` : ''}
          <button type="button" class="o-btn o-btn--sm">Send</button>
        </div>
        <div class="o-composer__foot">${staged
          ? ds.html`<span>Standup put this here · Enter sends it as yours</span>`
          : ds.html`<span>/ for commands · @ for files</span>`}${s.external ? ds.html`<span class="o-composer__also">pickers from ACP config options</span>` : ''}</div>
      </div></div>`;
    }

    rendered() {
      const g = ds.use('genui');
      const c = this.$('.clear');
      if (g && c) c.addEventListener('click', () => { g.staged.value = ''; });
      // The pane toggles (plan 50, built): beside the model, as @getorrery/chat draws them.
      if (g) this.shadowRoot.querySelectorAll('.pane-toggle').forEach((b) => b.addEventListener('click', () => {
        const sig = b.dataset.side === 'left' ? g.leftOpen : g.rightOpen;
        sig.value = !sig.value;
      }));
    }
  }
  ds.define('genui-composer', Composer);
});
