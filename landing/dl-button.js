/* Orrery landing — <orrery-download>: Orrery Desktop's download button, a split button and a list.
 *
 * Native custom element, light DOM, so the page's .lp-btn and .dl-* styles apply. Its
 * default is the visitor's platform and the others are in the list (landing/platform.js
 * chooses; it needs loading first). version.js calls update({tag, exe, msi, dmg}) on every
 * instance once it knows the latest release, so a Mac release needs no change here: the Mac
 * default appears with the first .dmg.
 *
 * Limits: without JS the anchor inside the element stands, pointing at the releases page. It
 * offers Windows and macOS only, since those are what Orrery Desktop publishes. */
(function () {
  "use strict";

  var ICONS = {
    win: '<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor"><path d="M3 5.5 10.2 4.5V11H3V5.5ZM10.2 12v6.5L3 17.5V12h7.2ZM11.4 4.3 21 3v8.5h-9.6V4.3ZM21 12.5V21l-9.6-1.3V12.5H21Z"/></svg>',
    mac: '<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor"><path d="M17.05 20.28c-.98.95-2.05.8-3.08.35-1.09-.46-2.09-.48-3.24 0-1.44.62-2.2.44-3.06-.35C2.79 15.25 3.51 7.59 9.05 7.31c1.35.07 2.29.74 3.08.8 1.18-.24 2.31-.93 3.57-.84 1.51.12 2.65.72 3.4 1.8-3.12 1.87-2.38 5.98.48 7.13-.57 1.5-1.31 2.99-2.53 4.09ZM12.03 7.25c-.15-2.23 1.66-4.07 3.74-4.25.29 2.58-2.34 4.5-3.74 4.25Z"/></svg>',
    gh: '<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor"><path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.11.79-.25.79-.56 0-.27-.01-1.17-.02-2.12-3.2.7-3.87-1.36-3.87-1.36-.52-1.33-1.28-1.68-1.28-1.68-1.04-.71.08-.7.08-.7 1.15.08 1.76 1.18 1.76 1.18 1.03 1.76 2.69 1.25 3.35.96.1-.75.4-1.25.72-1.54-2.55-.29-5.23-1.28-5.23-5.68 0-1.26.45-2.28 1.18-3.09-.12-.29-.51-1.46.11-3.05 0 0 .96-.31 3.15 1.18.92-.26 1.9-.38 2.88-.39.98 0 1.96.13 2.88.39 2.19-1.49 3.15-1.18 3.15-1.18.62 1.59.23 2.76.11 3.05.73.81 1.18 1.83 1.18 3.09 0 4.42-2.69 5.39-5.25 5.67.41.36.78 1.06.78 2.14 0 1.54-.01 2.79-.01 3.17 0 .31.21.67.8.56A10.51 10.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z"/></svg>'
  };

  function row(item) {
    var el = document.createElement(item.soon ? "span" : "a");
    el.className = "dl-item" + (item.soon ? " soon" : "");
    if (item.soon) el.setAttribute("aria-disabled", "true");
    el.innerHTML = ICONS[item.icon]; // fixed markup: labels are attached as text below
    el.appendChild(document.createTextNode(item.label));
    if (item.sub) {
      var sub = document.createElement("span");
      sub.className = "dl-item-sub";
      sub.textContent = item.sub;
      el.appendChild(sub);
    }
    if (!item.soon) {
      el.href = item.href;
      if (item.blank) { el.target = "_blank"; el.rel = "noopener"; }
    }
    return el;
  }

  function closeAll() {
    document.querySelectorAll(".dl-split.open").forEach(function (open) {
      open.classList.remove("open");
      var b = open.querySelector(".js-dl-arrow");
      if (b) b.setAttribute("aria-expanded", "false");
    });
  }
  document.addEventListener("click", closeAll);
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") closeAll(); });

  class OrreryDownload extends HTMLElement {
    connectedCallback() {
      if (this.dataset.rendered) return;
      this.dataset.rendered = "1";
      var split = (this._split = document.createElement("div"));
      split.className = "dl-split";
      split.innerHTML =
        '<a class="lp-btn lp-btn--fill js-dl"></a>' +
        '<button class="lp-btn lp-btn--fill dl-arrow js-dl-arrow" type="button" aria-haspopup="menu" aria-expanded="false" aria-label="Other downloads">' +
        '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg></button>' +
        '<div class="dl-menu js-dl-menu" role="menu"></div>';
      var arrow = split.querySelector(".js-dl-arrow");
      arrow.addEventListener("click", function (e) {
        e.stopPropagation();
        var willOpen = !split.classList.contains("open");
        closeAll();
        if (willOpen) {
          split.classList.add("open");
          arrow.setAttribute("aria-expanded", "true");
        }
      });
      this.textContent = "";
      this.appendChild(split);
      this.update({});
    }

    /** data: {tag, exe, msi, dmg}: installer URLs from the latest release. */
    update(data) {
      if (!this._split) return;
      var choice = window.orreryPlatform.chooseDownload(window.orreryPlatform.detectOs(navigator), data);
      var cta = this._split.querySelector(".js-dl");
      cta.innerHTML = ICONS[choice.primary.icon];
      cta.appendChild(document.createTextNode(choice.primary.label));
      if (choice.primary.sub) {
        var sub = document.createElement("span");
        sub.className = "dl-sub";
        sub.textContent = choice.primary.sub;
        cta.appendChild(sub);
      }
      cta.href = choice.primary.href;
      // A direct download leaves the page where it is; a page opens beside it.
      if (choice.primary.direct) { cta.removeAttribute("target"); cta.removeAttribute("rel"); }
      else { cta.target = "_blank"; cta.rel = "noopener"; }

      var menu = this._split.querySelector(".js-dl-menu");
      menu.textContent = "";
      choice.items.forEach(function (item) { menu.appendChild(row(item)); });

      var line = window.orreryPlatform.platformsLine(data);
      document.querySelectorAll(".js-platforms").forEach(function (el) { el.textContent = line; });
    }
  }
  customElements.define("orrery-download", OrreryDownload);
})();
