// <genui-consent cid="push" sid="fix-ci"> — Orrery's consent prompt (.o-consent, Tier 1: only the host draws it).
// Another agent's ACP permission request is this same prompt, saying who asks and through what (decision 0126 §5).
(self.DS = self.DS || []).push(function (ds) {
  class Consent extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/genui.css')];
    static attributes = ['cid', 'sid'];

    find(g) {
      return (g.threads[this.attr('sid')] || []).find((x) => x.kind === 'consent' && x.id === this.attr('cid'));
    }

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const it = this.find(g);
      if (!it) return ds.html``;
      const answer = g.consents.value[it.id];
      return ds.html`<div class="o-consent" role="group" aria-label="${it.who} asks">
        <div class="o-consent__head"><span aria-hidden="true">⛨</span>${it.who} asks${it.external
          ? ds.html`<span class="o-badge o-badge--change">through ACP · its own tool</span>` : ''}<span class="o-consent__age">Orrery's prompt</span></div>
        <div class="o-consent__cmd">${it.ask}</div>
        <div class="o-consent__rule">${it.why}</div>
        <div class="o-consent__actions">${answer
          ? ds.html`<span class="o-badge o-badge--add">${answer}</span><span class="o-consent__rule">answered by you</span>
              <button type="button" class="o-btn o-btn--ghost o-btn--sm undo">Ask again</button>`
          : it.options.map((o, k) => ds.html`<button type="button" data-o="${o}"
              class="o-btn o-btn--sm ${k === 0 ? '' : /Refuse/.test(o) ? 'o-btn--ghost' : 'o-btn--outline'}">${o}</button>`)}</div>
      </div>`;
    }

    rendered() {
      const g = ds.use('genui');
      const it = g && this.find(g);
      if (!it) return;
      this.shadowRoot.querySelectorAll('[data-o]').forEach((b) => b.addEventListener('click', () => g.answer(it.id, b.dataset.o)));
      const undo = this.$('.undo');
      if (undo) undo.addEventListener('click', () => {
        const next = { ...g.consents.value };
        delete next[it.id];
        g.consents.value = next;
      });
    }
  }
  ds.define('genui-consent', Consent);
});
