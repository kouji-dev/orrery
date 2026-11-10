// <ds-switch> — an on/off switch.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, toggleClass }) {
    ds.define('ds-switch', class extends toggleClass('ds-switch', 'switch') {
      static styles = [...styles, ds.css('../design-system/components/switch.css')];
    });
  }
});
