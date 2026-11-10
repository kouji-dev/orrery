// <ds-input> — a labelled text field with hint, error and icon.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, esc, emit, svgIcon, Field }) {
    ds.define('ds-input', class extends Field {
      static styles = [...styles, ds.css('../design-system/components/input.css')];
      static attributes = ['label', 'placeholder', 'value', 'error', 'hint', 'mono', 'type', 'disabled', 'readonly', 'size', 'icon', 'name', 'required'];
      ctlClass() { return 'o-input' + (this.has('mono') ? ' o-input--mono' : '') + (this.a('size') === 'lg' ? ' o-input--lg' : this.a('size') === 'tap' ? ' o-input--tap' : ''); }
      render() {
        const input = '<input type="' + esc(this.a('type', 'text')) + '" value="' + esc(this.a('value')) + '"' + this.common() + '>';
        this.html(this.shell(this.has('icon') ? '<span class="o-input-wrap"><span class="o-icon" style="width:auto;height:auto">' + svgIcon(this.a('icon'), 'sm') + '</span>' + input + '</span>' : input));
        this.wire();
        this.$('.ctl').addEventListener('keydown', (e) => { if (e.key === 'Enter') emit(this, 'ds-submit', { value: e.target.value }); });
      }
    });
  }
});
