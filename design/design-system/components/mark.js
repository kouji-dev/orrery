// <ds-mark> — kept so older markup keeps working; it is <ds-logo> with the static state. Prefer <ds-logo>.
(self.DS = self.DS || []).push(function (ds) {
  customElements.whenDefined('ds-logo').then(() => ds.define('ds-mark', class extends customElements.get('ds-logo') {}));
});
