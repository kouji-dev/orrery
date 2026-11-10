// <ds-choices> — radio cards for a choice (run on, instance size).
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, groupClass }) {
    ds.define('ds-choices', class extends groupClass('ds-choices', 'ds-choice', 'o-choices', 'radiogroup', 'radio', 'aria-checked') {
      static styles = [...styles, ds.css('../design-system/components/choices.css')];
    });
  }
});
