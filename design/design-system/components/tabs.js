// <ds-tabs> — a tab strip; selects a ds-tab by value.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, groupClass }) {
    ds.define('ds-tabs', class extends groupClass('ds-tabs', 'ds-tab', 'o-tabs', 'tablist', 'tab', 'aria-selected') {
      static styles = [...styles, ds.css('../design-system/components/tabs.css')];
    });
  }
});
