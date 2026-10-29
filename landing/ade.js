/* ADE: the IDE / Agent mode tabs switch between the two screenshots. */
(function () {
  "use strict";
  var tabs = document.querySelectorAll("[data-mode]");
  var imgs = document.querySelectorAll("[data-mode-panel]");
  tabs.forEach(function (t) {
    t.addEventListener("click", function () {
      tabs.forEach(function (x) { x.setAttribute("aria-selected", String(x === t)); });
      imgs.forEach(function (i) { i.hidden = i.getAttribute("data-mode-panel") !== t.getAttribute("data-mode"); });
    });
  });
})();
