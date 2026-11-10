// <genui-acp-panel name="Agent"> — a generic editor's agent panel. No product brand: the name is the editor's word.
// The pickers are the session's configOptions (mocked here); the thread goes in the default slot.
(self.DS = self.DS || []).push(function (ds) {
  const MODELS = ['Sonnet 5.5', 'Haiku 5.5'];
  const MODES = ['Ask before edits', 'Edit freely', 'Plan only'];

  class Panel extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/acp-panel.css')];
    static attributes = ['name'];

    render() {
      return ds.html`<section class="panel" aria-label="${this.attr('name') || 'Agent'}">
        <header>
          <span class="dot" aria-hidden="true"></span>
          <b>${this.attr('name') || 'Agent'}</b>
          <label class="pick"><span>Model</span><select>${MODELS.map((m) => ds.html`<option>${m}</option>`)}</select></label>
          <label class="pick"><span>Mode</span><select>${MODES.map((m) => ds.html`<option>${m}</option>`)}</select></label>
        </header>
        <div class="body"><slot></slot></div>
        <footer><span class="ph">Ask the agent</span><button type="button" disabled>Send</button></footer>
      </section>`;
    }
  }
  ds.define('genui-acp-panel', Panel);
});
