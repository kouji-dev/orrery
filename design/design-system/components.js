// Every design-system script (tag prefix ds-). Paths are relative to the page, and every page sits one level under
// design/, so '../design-system/…' works from the design system's own pages and from every app. Order does not matter:
// each component waits for element.js (the shared base), and ds-code, ds-diff and ds-logo for syntax.js and logo-art.js.
// sessions.js (the shared agent sessions and <ds-session>) and site-nav.js (<ds-site-nav>) are loaded by the pages that use them.
(self.DS = self.DS || []).push(function (ds) {
  ds.load([
    '../design-system/element.js',      // the shared base and helpers
    '../design-system/syntax.js',       // window.OrrSyntax
    '../design-system/logo-art.js',     // window.OrrLogo
    '../design-system/dc-proto.js',     // runs the three app prototypes below (window.DCProto)
    '../design-system/components/icon.js',
    '../design-system/components/button.js',
    '../design-system/components/button-group.js',
    '../design-system/components/dot.js',
    '../design-system/components/pill.js',
    '../design-system/components/chip.js',
    '../design-system/components/kbd.js',
    '../design-system/components/badge.js',
    '../design-system/components/dialog.js',
    '../design-system/components/sheet.js',
    '../design-system/components/input.js',
    '../design-system/components/textarea.js',
    '../design-system/components/select.js',
    '../design-system/components/menu.js',
    '../design-system/components/menu-item.js',
    '../design-system/components/menu-sep.js',
    '../design-system/components/menu-label.js',
    '../design-system/components/tooltip.js',
    '../design-system/components/toast.js',
    '../design-system/components/banner.js',
    '../design-system/components/skeleton.js',
    '../design-system/components/spinner.js',
    '../design-system/components/empty.js',
    '../design-system/components/card.js',
    '../design-system/components/row.js',
    '../design-system/components/set-group.js',
    '../design-system/components/list.js',
    '../design-system/components/item.js',
    '../design-system/components/avatar.js',
    '../design-system/components/logo.js',
    '../design-system/components/meter.js',
    '../design-system/components/filetree.js',
    '../design-system/components/diff.js',
    '../design-system/components/code.js',
    '../design-system/components/terminal.js',
    '../design-system/components/composer.js',
    '../design-system/components/message.js',
    '../design-system/components/tool-call.js',
    '../design-system/components/consent.js',
    '../design-system/components/statusbar.js',
    '../design-system/components/cmd-palette.js',
    '../design-system/components/cmd-item.js',
    '../design-system/components/tabbar.js',
    '../design-system/components/tabbar-item.js',
    '../design-system/components/tabs.js',
    '../design-system/components/tab.js',
    '../design-system/components/seg.js',
    '../design-system/components/seg-opt.js',
    '../design-system/components/choices.js',
    '../design-system/components/choice.js',
    '../design-system/components/switch.js',
    '../design-system/components/checkbox.js',
    '../design-system/components/mark.js',
    '../design-system/components/swatch.js',        // documentation: the colours page
    '../design-system/components/theme-toggle.js',  // documentation: the colours page
    '../design-system/components/token.js',         // documentation: the foundation pages
    // the app prototypes, each the canvas board's markup and logic on dc-proto.js (the landing sites embed them)
    '../design-system/components/ade-prototype.js',
    '../design-system/components/cloud-prototype.js',
    '../design-system/components/phone-prototype.js',
  ]);
});
