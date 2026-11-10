/* Docs: sidebar search (over search.json), the phone drawer and menu, "On this page", and the scrollspy.
   Committed by hand; build-docs.mjs keeps it beside the generated pages. */
(function () {
  "use strict";
  var $ = function (id) { return document.getElementById(id); };
  var root = document.querySelector(".lp.site.app");
  var phone = window.matchMedia("(max-width:860px)");

  // phone: docs drawer, "On this page" (the site menu is <orr-site-nav>'s own)
  var drawer = function (open) { root.classList.toggle("drawer-open", open); };
  $("docs-open").addEventListener("click", function () { drawer(true); });
  $("docs-scrim").addEventListener("click", function () { drawer(false); });
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") drawer(false); });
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

// Docs clips (decisions 0035 and 0037): play muted while on screen, never under reduced motion (then the poster stays,
// with the browser's controls, which have their own volume). Each clip has a voice: its Sound button, beside the
// caption, turns it on, starts the clip over so the first line is heard, and turns every other clip's sound off.
(function () {
  var clips = document.querySelectorAll("video[data-clip]");
  if (!clips.length) return;
  var still = window.matchMedia("(prefers-reduced-motion: reduce)");
  if (still.matches || !("IntersectionObserver" in window)) {
    clips.forEach(function (v) { v.controls = true; });
    return;
  }
  var ICON = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">'
    + '<path d="M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"/>'
    + '<g class="off"><path d="M22 9l-6 6"/><path d="M16 9l6 6"/></g><g class="on"><path d="M16 9a5 5 0 0 1 0 6"/><path d="M19.364 18.364a9 9 0 0 0 0-12.728"/></g></svg>';
  function sound(v, on) {
    v.muted = !on;
    v._sound.setAttribute("aria-pressed", on ? "true" : "false");
  }
  clips.forEach(function (v) {
    var cap = v.closest("figure").querySelector("figcaption");
    var b = document.createElement("button");
    b.type = "button";
    b.className = "o-btn o-btn--outline o-btn--sm clip-sound";
    b.setAttribute("aria-pressed", "false");
    b.innerHTML = ICON + "<span>Sound</span>";
    b.addEventListener("click", function () {
      var on = v.muted;
      clips.forEach(function (o) { if (o !== v) sound(o, false); });
      sound(v, on);
      if (on) { v.currentTime = 0; v.play().catch(function () { v.controls = true; }); }
    });
    v._sound = b;
    cap.appendChild(b);
  });
  var seen = new IntersectionObserver(function (entries) {
    entries.forEach(function (e) {
      if (e.isIntersecting) { e.target.preload = "auto"; e.target.play().catch(function () { e.target.controls = true; }); }
      else e.target.pause();
    });
  }, { threshold: 0.4 });
  clips.forEach(function (v) { seen.observe(v); });
})();
