// <ds-message> — one chat message: user, agent, tool or system.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, svgIcon }) {
    /* ═══ ds-message ═══ kind = user | agent | tool | system */
    ds.define('ds-message', class extends Element {
      static attributes = ['kind', 'author', 'time', 'tone'];
      static styles = [...styles, ds.css('../design-system/components/message.css')];
      render() {
        const k = this.a('kind', 'agent');
        const head = (this.has('author') || this.has('time')) && k !== 'system';
        const who = this.a('author');
        this.html('<article class="o-msg o-msg--' + esc(k) + '">' +
          (head ? '<header class="o-msg__head">' + (k === 'agent' && who ? '<span class="o-avatar o-avatar--sm o-avatar--sq o-avatar--1" aria-hidden="true">' + esc(who[0]) + '</span>' : '') +
            (who ? '<span class="o-msg__author">' + esc(who) + '</span>' : '') + (this.has('time') ? '<span class="o-msg__time">' + esc(this.a('time')) + '</span>' : '') + '</header>' : '') +
          '<div class="o-msg__body">' + (k === 'system' ? svgIcon('info', 'xs') : '') + '<slot></slot></div></article>');
      }
    });
  }
});
