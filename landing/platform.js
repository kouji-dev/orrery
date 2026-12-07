/* Orrery landing: which desktop the visitor is on, and which Orrery Desktop download that means.
 * No DOM, so scripts/site/platform.test.mjs runs it as it is. Limits:
 *  - A browser cannot reliably tell an Intel Mac from Apple silicon, so a Mac is
 *    offered the one build there is and the label names the chip.
 *  - An iPad reports itself as a Mac; touch points give it away.
 *  - Nothing is downloadable on a phone, and Orrery Desktop has no Linux build: both get the
 *    list of downloads rather than a Windows installer. */
(function (root) {
  "use strict";
  var LATEST = "https://github.com/kouji-dev/orrery-releases/releases/latest";
  var RELEASES = "https://github.com/kouji-dev/orrery-releases/releases";
  var HOW_TO_OPEN = "/docs/start/install/#open-the-ade-on-a-mac";

  /** "win", "mac", "linux" or "phone". */
  function detectOs(nav) {
    var ua = (nav && nav.userAgent) || "";
    var name = (nav && ((nav.userAgentData && nav.userAgentData.platform) || nav.platform)) || "";
    var both = name + " " + ua;
    if (/iPhone|iPad|iPod|Android/i.test(both)) return "phone";
    if (/Mac/i.test(both)) return nav && nav.maxTouchPoints > 1 ? "phone" : "mac";
    if (/Win/i.test(both)) return "win";
    if (/Linux|X11|CrOS/i.test(both)) return "linux";
    return "phone";
  }

  /** The button for this visitor. `data`: {exe, msi, dmg}, installer URLs from the
   *  latest release, any of them missing. Items: {icon, label, sub, href, soon}. */
  function chooseDownload(os, data) {
    var d = data || {};
    var win = { icon: "win", label: "Download for Windows", href: d.exe || LATEST, direct: !!d.exe };
    var mac = { icon: "mac", label: "Download for Mac", sub: "Apple silicon", href: d.dmg, direct: true };
    var all = { icon: "gh", label: "All releases on GitHub", href: RELEASES, blank: true };
    var primary = os === "mac" ? (d.dmg ? mac : { icon: "mac", label: "Mac build coming soon", href: LATEST })
      : os === "win" ? win
      : { icon: "gh", label: "All downloads", href: RELEASES };

    var items = [];
    if (primary !== win) items.push({ icon: "win", label: "Windows", sub: "Windows 10/11", href: win.href, direct: win.direct });
    if (d.msi) items.push({ icon: "win", label: ".msi installer", sub: "per-machine", href: d.msi, direct: true });
    if (primary !== mac) items.push(d.dmg
      ? { icon: "mac", label: "macOS", sub: "Apple silicon", href: d.dmg, direct: true }
      : { icon: "mac", label: "macOS", sub: "coming soon", soon: true });
    if (d.dmg) items.push({ icon: "mac", label: "How to open it on a Mac", sub: "unsigned", href: HOW_TO_OPEN });
    if (primary.icon !== "gh") items.push(all);
    return { primary: primary, items: items };
  }

  /** What Orrery Desktop runs on, in words. */
  function platformsLine(data) {
    return data && data.dmg ? "Windows 10/11 · macOS on Apple silicon" : "Windows 10/11 · macOS coming soon";
  }

  root.orreryPlatform = { detectOs: detectOs, chooseDownload: chooseDownload, platformsLine: platformsLine };
})(typeof window !== "undefined" ? window : globalThis);
