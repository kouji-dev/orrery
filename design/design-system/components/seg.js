// <ds-seg> — a segmented control; selects a ds-seg-opt by value.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, groupClass }) {
    ds.define('ds-seg', class extends groupClass('ds-seg', 'ds-seg-opt', 'o-seg', 'radiogroup', 'radio', 'aria-checked') {
      static styles = [...styles, ds.css('../design-system/components/seg.css')];
    });
  }
});
