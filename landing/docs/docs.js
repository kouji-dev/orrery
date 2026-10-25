/* Docs: sidebar search (over search.json), the phone drawer and menu, "On this page", and the scrollspy.
   Committed by hand; build-docs.mjs keeps it beside the generated pages. */
(function () {
  "use strict";
  var $ = function (id) { return document.getElementById(id); };
  var root = document.querySelector(".lp.site.app");
  var phone = window.matchMedia("(max-width:860px)");

  // phone: site menu, docs drawer, "On this page"
  var burger = $("docs-burger"), menu = $("docs-menu");
  burger.addEventListener("click", function () {
    menu.hidden = !menu.hidden;
    burger.setAttribute("aria-expanded", String(!menu.hidden));
  });
  var drawer = function (open) { root.classList.toggle("drawer-open", open); };
  $("docs-open").addEventListener("click", function () { drawer(true); });
  $("docs-scrim").addEventListener("click", function () { drawer(false); });
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") { drawer(false); menu.hidden = true; } });
  var onpage = $("docs-onpage"), list = $("docs-toclist");
  if (onpage) onpage.addEventListener("click", function () {
    list.hidden = !list.hidden;
    onpage.setAttribute("aria-expanded", String(!list.hidden));
  });
  if (list) list.addEventListener("click", function () { list.hidden = true; onpage.setAttribute("aria-expanded", "false"); });

  // search: filter the sidebar by title, headings and text
  var q = $("docs-q"), none = $("docs-none");
  var index = null;
  var links = [].slice.call(document.querySelectorAll(".dsec a"));
  var secs = [].slice.call(document.querySelectorAll(".dsec"));
  function filter() {
    var term = q.value.trim().toLowerCase();
    var hits = 0;
    links.forEach(function (a) {
      var e = index && index.filter(function (x) { return x.url === a.getAttribute("href"); })[0];
      var hay = (a.textContent + " " + (e ? e.headings.join(" ") + " " + e.text : "")).toLowerCase();
      var ok = !term || hay.indexOf(term) >= 0;
      a.hidden = !ok;
      if (ok) hits++;
    });
    secs.forEach(function (s) { s.hidden = !s.querySelector("a:not([hidden])"); });
    none.hidden = hits > 0;
    none.textContent = "No page matches “" + q.value.trim() + "”. Try a word from a title, like install or manifest.";
  }
  q.addEventListener("focus", function () {
    if (index !== null) return;
    index = [];
    fetch("/docs/search.json").then(function (r) { return r.json(); }).then(function (d) { index = d; filter(); }).catch(function () {});
  }, { once: true });
  q.addEventListener("input", filter);
  document.addEventListener("keydown", function (e) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") { e.preventDefault(); drawer(true); q.focus(); }
  });

  // scrollspy: the index marks the last heading that has reached the top of the article
  var toc = [].slice.call(document.querySelectorAll(".toc a, .toclist a"));
  if (!toc.length) return;
  var ids = [].slice.call(document.querySelectorAll(".toc a")).map(function (a) { return a.getAttribute("href").slice(1); });
  function spy() {
    var sc = document.querySelector(phone.matches ? ".docs" : ".dmain");
    var top = sc.getBoundingClientRect().top;
    var cur = ids[0];
    ids.forEach(function (id) {
      var h = document.getElementById(id);
      if (h && h.getBoundingClientRect().top - top <= Math.min(160, sc.clientHeight * 0.3)) cur = id;
    });
    if (sc.scrollTop + sc.clientHeight >= sc.scrollHeight - 4) cur = ids[ids.length - 1];
    toc.forEach(function (a) { a.classList.toggle("on", a.getAttribute("href") === "#" + cur); });
  }
  [".docs", ".dmain"].forEach(function (s) { document.querySelector(s).addEventListener("scroll", spy, { passive: true }); });
  phone.addEventListener("change", spy);
  spy();
})();
