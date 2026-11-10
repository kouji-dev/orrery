// Tag prefix for this app's components: cloudsite-
// Each draws into its own light DOM, so the page's own CSS (its <helmet>) styles what it draws. Paths are page-relative.
(self.DS = self.DS || []).push(function (ds) {
  ds.load([
    'shared/components/changelog.js',
    'shared/components/home.js',
    'shared/components/iso-hero.js',
  ]);
});
