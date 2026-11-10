// <genui-status session="fix-ci" focus="" open=""> — the status bar (.o-status): the session on the left, footer mods
// on the right, each named (CI). Clicking the CI chip lists the last runs above the bar; `open` shows them at once,
// `focus` rings the chip.
(self.DS = self.DS || []).push(function (ds) {
  const RUN = { run: ['o-badge--live', '● running'], fail: ['o-badge--del', '✗ failed'], pass: ['o-badge--add', '✓ passed'] };

  class Status extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/genui.css')];
    static attributes = ['session', 'focus', 'open'];

    constructor() {
      super();
      this.runs = ds.signal(null); // null: follow `open`; true or false once the chip is clicked
    }

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const s = g.sessions.find((x) => x.id === (this.attr('session') || g.current.value)) || g.sessions[0];
      const open = this.runs.value === null ? this.flag('open') : this.runs.value;
      return ds.html`<div class="statuswrap">${open ? ds.html`<div class="popover o-card" role="dialog" aria-label="CI runs">
          <div class="mod-sum"><span><b>CI</b> · the last runs</span><span>updated ${g.ago(g.feedAt.value.ci)}</span></div>
          <ul class="mod-rows">${g.ciRuns.map((r) => ds.html`<li><span class="o-badge ${RUN[r.state][0]}">${RUN[r.state][1]}</span>
            <span class="t">${r.name}</span><span class="sub">${r.time}</span></li>`)}</ul></div>` : ''}
        <div class="o-status">
          <span class="o-status__item">${s.agent}${s.via ? ` · ${s.via}` : ''}</span>
          <span class="o-status__item">${s.external ? 'model from the agent' : s.model}</span>
          <span class="o-status__item">context ${s.context}</span>
          <span class="o-status__item ${s.cost === 'not reported' ? 'nr' : ''}">${s.cost}</span>
          <span class="o-status__item">${s.machine}</span>
          <span class="o-status__spacer"></span>
          <button type="button" class="o-status__item chip ${this.flag('focus') ? 'ring' : ''}" aria-expanded="${open ? 'true' : 'false'}"
            title="CI · a footer mod, updated ${g.ago(g.feedAt.value.ci)}"><genui-mod mod="ci"></genui-mod></button>
        </div></div>`;
    }

    rendered() {
      const chip = this.$('.chip');
      if (chip) chip.addEventListener('click', () => {
        const open = this.runs.value === null ? this.flag('open') : this.runs.value;
        this.runs.value = !open;
      });
    }
  }
  ds.define('genui-status', Status);
});
