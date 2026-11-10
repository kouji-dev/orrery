// <ds-choice> — one card inside ds-choices.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, groupItemClass }) {
    ds.define('ds-choice', class extends groupItemClass('ds-choices', 'ds-choice', 'o-choices', 'radiogroup', 'radio', 'aria-checked') {
      static styles = [...styles, ds.css('../design-system/components/choice.css')];
    });
  }
});
