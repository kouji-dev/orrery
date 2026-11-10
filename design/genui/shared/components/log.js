// <genui-log mod="pr-board"> — what travels for one example, newest first: A2UI messages between the host and the
// client (createSurface, updateDataModel, action), ACP messages with another agent or an editor, what the host does
// with an action, and what stays in the client. Its own element, so its ticking never redraws the screen above.
(self.DS = self.DS || []).push(function (ds) {
  const TONE = { createSurface: 'o-badge--accent', updateDataModel: 'o-badge--live', action: 'o-badge--attn', ACP: 'o-badge--change',
    'runs it': 'o-badge--add', consent: 'o-badge--attn', 'stays here': 'o-badge--neutral' };

  class Log extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('shared/components/genui.css'), ds.css('shared/components/log.css')];
    static attributes = ['mod'];

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const mod = this.attr('mod');
      const rows = g.log.value.filter((r) => r.mod === mod || (r.mod === 'session' && !['claude-code', 'pi', 'editor'].includes(mod))).slice(0, 14);
      if (!rows.length) return ds.html`<p class="empty">Nothing yet. A feed updates every few seconds; clicks in the screen above (Review, a tab, Draft, Keep, a consent answer) show here.</p>`;
      return ds.html`<ol class="log">${rows.map((r) => ds.html`<li>
        <span class="dir">${r.dir}</span><span class="o-badge ${TONE[r.kind] || 'o-badge--neutral'}">${r.kind}</span><span class="txt">${r.text}</span>
        <span class="at">${Math.max(0, Math.round((g.now.value - r.at) / 1000))} s</span></li>`)}</ol>`;
    }
  }
  ds.define('genui-log', Log);
});
