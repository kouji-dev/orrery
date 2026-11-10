// <genui-new-session open=""> — New session's Agent step (platform decision 0035): Orrery or an installed ACP agent.
// An .o-dialog over the frame; opened by the rail's button, or always shown with `open`.
(self.DS = self.DS || []).push(function (ds) {
  const AGENTS = [
    { id: 'orrery', name: 'Orrery', sub: "Orrery's own loop, your providers, Orrery's rules", ext: false },
    { id: 'claude-agent-acp', name: 'Claude Code', sub: 'Through ACP · signs in with its own login', ext: true },
    { id: 'pi-acp', name: 'Pi', sub: 'Through ACP · does not report its cost', ext: true },
  ];

  class NewSession extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/genui.css')];
    static attributes = ['open'];

    render() {
      const g = ds.use('genui');
      if (!g || !(this.flag('open') || g.newOpen.value)) return ds.html``;
      const pick = g.newAgent.value;
      const chosen = AGENTS.find((a) => a.id === pick);
      return ds.html`<div class="o-scrim"><div class="o-dialog o-dialog--md" role="dialog" aria-modal="true" aria-label="New session">
        <div class="o-dialog__head"><span class="o-dialog__title">New session</span>
          <button type="button" class="o-btn o-btn--ghost o-btn--icon o-btn--sm o-dialog__close close" aria-label="Close">×</button></div>
        <div class="o-dialog__body">
          <div class="steps-line"><span class="o-pill o-pill--done">Machine · this PC</span><span class="o-pill o-pill--done">Repository · kouji-dev/orrery</span>
            <span class="o-pill o-pill--running">Agent</span><span class="o-pill o-pill--idle">${chosen.ext ? 'Provider · skipped' : 'Provider'}</span><span class="o-pill o-pill--idle">First message</span></div>
          <div class="choices" role="radiogroup" aria-label="Agent">${AGENTS.map((a) => ds.html`<button type="button" class="o-choice" role="radio"
            aria-checked="${a.id === pick ? 'true' : 'false'}" data-id="${a.id}">
            <span class="o-choice__text"><span class="o-choice__title">${a.name} ${a.ext ? ds.html`<span class="o-badge o-badge--change">ACP · external</span>` : ''}</span>
              <span class="o-choice__sub">${a.sub}</span></span></button>`)}
            <button type="button" class="o-btn o-btn--link o-btn--sm">Install an agent from the ACP registry</button></div>
          ${chosen.ext ? ds.html`<div class="o-consent__rule">${chosen.name}'s own tools run outside Orrery's rules. Orrery sees what it asks and what it hands over, and its sign-in and models are its own.</div>` : ''}
        </div>
        <div class="o-dialog__foot"><button type="button" class="o-btn o-btn--outline o-btn--sm close">Back</button>
          <button type="button" class="o-btn o-btn--sm close">Next</button></div>
      </div></div>`;
    }

    rendered() {
      const g = ds.use('genui');
      if (!g) return;
      this.shadowRoot.querySelectorAll('[role="radio"]').forEach((b) => b.addEventListener('click', () => { g.newAgent.value = b.dataset.id; }));
      // Shown on its own (open=""): the dialog sits in its container instead of over the page.
      if (this.flag('open')) Object.assign(this.style, { display: 'block', position: 'relative', height: '100%', width: '100%', minWidth: '0' });
      if (!this.flag('open')) this.shadowRoot.querySelectorAll('.close').forEach((b) => b.addEventListener('click', () => { g.newOpen.value = false; }));
    }
  }
  ds.define('genui-new-session', NewSession);
});
