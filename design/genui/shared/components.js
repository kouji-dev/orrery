// Tag prefix for this app's components: genui-
// The shared parts compose the design system (../design-system/components.css, the canvas copy of @getorrery/styles) and the
// TUI sheet (../harness/shared/tui-sheet*.js); the page is one <genui-studio>. Paths are page-relative.
(self.DS = self.DS || []).push(function (ds) {
  ds.load([
    // a session and its parts
    'shared/components/thread.js',
    'shared/components/consent.js',
    'shared/components/rail.js',
    'shared/components/topbar.js',
    'shared/components/pane.js',
    'shared/components/mod.js',
    'shared/components/band.js',
    'shared/components/composer.js',
    'shared/components/status.js',
    'shared/components/new-session.js',
    // the three clients, and an editor for orrery acp
    'shared/components/ade.js',
    'shared/components/tui-frame.js',
    'shared/components/phone-frame.js',
    'shared/components/phone-session.js',
    'shared/components/acp-panel.js',
    // the page
    'shared/components/studio.js',
    'shared/components/log.js',
  ]);
});
