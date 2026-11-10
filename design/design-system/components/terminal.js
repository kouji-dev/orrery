// <ds-terminal> — terminal output lines with an optional prompt and cursor.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    /* ═══ ds-terminal ═══ slotted lines (block children; .o-term__line--err/warn/sys/ok); `prompt` + `cursor` add a live input line */
    ds.define('ds-terminal', class extends Element {
      static attributes = ['prompt', 'cursor', 'flat', 'label'];
      static styles = [...styles, ds.css('../design-system/components/terminal.css')];
      render() {
        this.html('<div class="o-term' + (this.has('flat') ? ' o-term--flat' : '') + '" role="log" aria-label="' + esc(this.a('label', 'Terminal')) + '"><slot></slot>' +
          (this.has('prompt') || this.has('cursor') ? '<div class="o-term__input"><span class="o-term__prompt">' + esc(this.a('prompt', '$')) + '</span><slot name="input"></slot>' + (this.has('cursor') ? '<span class="o-term__cursor"></span>' : '') + '</div>' : '') + '</div>');
      }
    });
  }
});
