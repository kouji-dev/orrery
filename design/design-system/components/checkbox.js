// <ds-checkbox> — a checkbox, with the mixed state.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, toggleClass }) {
    ds.define('ds-checkbox', class extends toggleClass('ds-checkbox', 'check') {
      static styles = [...styles, ds.css('../design-system/components/checkbox.css')];
    });
  }
});
