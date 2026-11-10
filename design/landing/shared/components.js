// Tag prefix for this app's components: site-
// Each draws into its own light DOM, so the page's own CSS (its <helmet>) styles what it draws. Paths are page-relative.
(self.DS = self.DS || []).push(function (ds) {
  ds.load([
    'shared/components/choice.js',
    'shared/components/compare.js',
    'shared/components/copy.js',
    'shared/components/docs.js',
    'shared/components/extension.js',
    'shared/components/extensions.js',
    'shared/components/install.js',
    'shared/components/iso-stack.js',
    'shared/components/levels.js',
    'shared/components/pane.js',
  ]);
});
