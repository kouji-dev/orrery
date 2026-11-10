// <ds-select> — a labelled select drawn from its <option> children.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, esc, emit, Field }) {
    ds.define('ds-select', class extends Field {
      static styles = [...styles, ds.css('../design-system/components/select.css')];
      static attributes = ['label', 'value', 'error', 'hint', 'disabled', 'name'];
      static watchChildren = true;
      ctlClass() { return 'o-select'; }
      render() {
        const v = this.a('value');
        const opts = Array.from(this.querySelectorAll('option')).map((o) => {
          const val = o.hasAttribute('value') ? o.getAttribute('value') : o.textContent;
          return '<option value="' + esc(val) + '"' + ((v ? val === v : o.hasAttribute('selected')) ? ' selected' : '') + (o.disabled ? ' disabled' : '') + '>' + esc(o.textContent) + '</option>';
        }).join('');
        this.html(this.shell('<select' + this.common() + '>' + opts + '</select>'));
        const c = this.$('.ctl');
        c.addEventListener('change', () => { this.setAttribute('value', c.value); emit(this, 'ds-change', { value: c.value }); });
      }
    });
  }
});
