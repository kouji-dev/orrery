// <ds-textarea> — a labelled multi-line field.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, esc, Field }) {
    ds.define('ds-textarea', class extends Field {
      static styles = [...styles, ds.css('../design-system/components/textarea.css')];
      static attributes = ['label', 'placeholder', 'value', 'error', 'hint', 'mono', 'rows', 'disabled', 'readonly', 'name', 'required'];
      ctlClass() { return 'o-textarea' + (this.has('mono') ? ' o-textarea--mono' : ''); }
      render() {
        this.html(this.shell('<textarea rows="' + esc(this.a('rows', '3')) + '"' + this.common() + '>' + esc(this.a('value')) + '</textarea>'));
        this.wire();
      }
    });
  }
});
