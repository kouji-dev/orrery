// <ds-site-nav>, the shared site header: its look is site-nav.css (and site-motion.css), its behaviour
// components/site-nav.js. Pages with the header load this file after base.js. scripts/site/site-nav.mjs
// copies the element to landing/site-nav.js as a self-contained <orr-site-nav> (no design kit there).
(self.DS = self.DS || []).push(function (ds) {
  ds.load(['../design-system/components/site-nav.js']);
});
