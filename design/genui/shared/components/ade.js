// <genui-ade session="fix-ci" tab="standup" ltab="tickets" focus="pane.right" band-open="" ci-open="" height="780"> —
// the ADE's Agent mode, whole: rail, top bar, thread, band, composer, panes and status line, from the design
// system's layout (.o-app) and the shared genui parts. With no `session` it follows the rail (the ADE page); with
// one it shows that session for an example page, its pane tabs and the place in `focus` ringed.
(self.DS = self.DS || []).push(function (ds) {
  const on = (cond, attr) => (cond ? ds.raw(attr) : '');

  class Ade extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('../design-system/layout.css'), ds.css('shared/components/genui.css')];
    static attributes = ['session', 'tab', 'ltab', 'focus', 'band-open', 'ci-open', 'height'];

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const pinned = this.attr('session');
      const sid = pinned || g.current.value;
      const f = this.attr('focus') || '';
      const ltab = this.attr('ltab');
      const right = g.rightOpen.value || this.attr('tab'); // an example page pins its tab, so its pane shows
      return ds.html`<div class="o-app o-app--right ade-frame ${right ? '' : 'no-right'}" style="height: ${this.attr('height') || '860'}px">
        <genui-rail class="o-sidebar" ${on(pinned, `current="${sid}"`)}></genui-rail>
        <genui-topbar session="${sid}"></genui-topbar>
        <main class="o-main">
          ${ltab ? ds.html`<genui-pane side="left" open="" tab="${ltab}" ${on(f === 'pane.left', 'focus=""')}></genui-pane>`
            : on(!pinned, '<genui-pane side="left"></genui-pane>')}
          <div class="col">
            <genui-thread session="${sid}" focus="${f}"></genui-thread>
            <genui-band ${on(this.flag('band-open'), 'open=""')} ${on(f === 'band', 'focus=""')}></genui-band>
            <genui-composer session="${sid}"></genui-composer>
          </div>
        </main>
        ${right ? ds.html`<genui-pane side="right" class="o-right" ${on(this.attr('tab'), `tab="${this.attr('tab')}"`)} ${on(f === 'pane.right', 'focus=""')}></genui-pane>` : ''}
        <genui-status session="${sid}" ${on(f === 'footer', 'focus=""')} ${on(this.flag('ci-open'), 'open=""')}></genui-status>
        ${on(!pinned, '<genui-new-session></genui-new-session>')}
      </div>`;
    }
  }
  ds.define('genui-ade', Ade);
});
