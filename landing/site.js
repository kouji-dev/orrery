/* Shared by every page: the phone menu and the copy buttons. */
(function () {
  "use strict";
  var btn = document.querySelector(".menu-btn");
  var nav = document.getElementById("mnav");
  function setMenu(open) {
    nav.hidden = !open;
    btn.setAttribute("aria-expanded", String(open));
    btn.querySelector(".i-menu").hidden = open;
    btn.querySelector(".i-x").hidden = !open;
  }
  if (btn && nav) {
    btn.addEventListener("click", function () { setMenu(nav.hidden); });
    nav.addEventListener("click", function (e) { if (e.target.closest("a")) setMenu(false); });
    document.addEventListener("keydown", function (e) { if (e.key === "Escape") setMenu(false); });
  }

  /* orreryCopy(button, text): copy, then show "Copied" for 1.5 s. */
  window.orreryCopy = function (b, text) {
    try { navigator.clipboard && navigator.clipboard.writeText(text).catch(function () {}); } catch (e) {}
    var ico = b.querySelector(".o-icon");
    var lbl = b.querySelector(".lbl");
    var old = ico && ico.innerHTML;
    if (ico && window.ORRERY_ICON) ico.innerHTML = window.ORRERY_ICON("check", 14);
    if (lbl) lbl.textContent = "Copied";
    clearTimeout(b._t);
    b._t = setTimeout(function () {
      if (ico && old) ico.innerHTML = old;
      if (lbl) lbl.textContent = "Copy";
    }, 1500);
  };
})();
