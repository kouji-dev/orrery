/* Home: install tabs, the replaying hero terminal, the levels picker.
   Data and the terminal frame come from home.data.js (generated from the design). */
(function () {
  "use strict";
  var esc = function (s) { return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;"); };

  // install tabs
  var tabs = document.querySelectorAll("[data-os]");
  var panels = document.querySelectorAll("[data-os-panel]");
  tabs.forEach(function (t) {
    t.addEventListener("click", function () {
      tabs.forEach(function (x) { x.setAttribute("aria-selected", String(x === t)); });
      panels.forEach(function (p) { p.hidden = p.getAttribute("data-os-panel") !== t.getAttribute("data-os"); });
    });
  });
  var install = document.getElementById("install");
  if (install) install.querySelectorAll("[data-copy]").forEach(function (b) {
    b.addEventListener("click", function () {
      window.orreryCopy(b, b.closest("[data-os-panel]").querySelector("code").textContent);
    });
  });

  // hero terminal: a 15.5 s loop; one still frame under reduced motion
  var pre = document.getElementById("tui");
  var narrow = window.matchMedia("(max-width:820px)");
  var last = "";
  function draw(t) {
    var lines = window.ORRERY_TUI(t, narrow.matches ? 27 : 47);
    var h = lines.map(function (l) {
      return '<span class="' + l.k + '">' + l.s.map(function (g) { return '<span class="' + g.c + '">' + esc(g.t) + "</span>"; }).join("") + "</span>";
    }).join("");
    if (h !== last) { pre.innerHTML = h; last = h; }
  }
  if (pre) {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) draw(11500);
    else {
      var t0 = Date.now();
      draw(0);
      setInterval(function () { if (!document.hidden) draw((Date.now() - t0) % 15500); }, 45);
    }
  }

  // levels
  var L = window.ORRERY_LEVELS;
  var list = document.getElementById("lv-list");
  if (list) {
    var detail = document.getElementById("lv-detail");
    var cur = 0;
    var ic = function (n, px) { return '<span class="o-icon" style="width:auto;height:auto;display:inline-flex;line-height:0">' + window.ORRERY_ICON(n, px) + "</span>"; };
    var badge = '<span class="o-badge o-badge--accent">target</span>';
    var show = function (i) {
      cur = i;
      var l = L[i];
      list.innerHTML = L.map(function (x, k) {
        return '<button type="button" role="tab" class="lv-item' + (k === i ? " on" : "") + '" aria-selected="' + (k === i) + '" data-i="' + k + '">' + ic(x.icon, 14) + "<span>" + esc(x.name) + "</span>" + (x.target ? badge : "") + "</button>";
      }).join("");
      detail.className = "lv-detail" + (l.target ? " loop" : "");
      document.getElementById("lv-h").innerHTML = ic(l.icon, 16) + esc(l.name) + (l.target ? badge : "");
      document.getElementById("lv-what").textContent = l.what;
      document.getElementById("lv-code").innerHTML = l.lines.map(function (x) { return '<span class="' + x.cls + '">' + esc(x.text) + "</span>"; }).join("");
      document.getElementById("lv-cmds").innerHTML = l.cmds.map(function (c) { return "<code>" + esc(c.text) + "</code>"; }).join("");
      document.getElementById("lv-note").textContent = l.note;
    };
    list.addEventListener("click", function (e) { var b = e.target.closest("[data-i]"); if (b) show(+b.getAttribute("data-i")); });
    detail.querySelector("[data-copy]").addEventListener("click", function (e) {
      window.orreryCopy(e.currentTarget, L[cur].lines.map(function (x) { return x.text.trim(); }).join("\n"));
    });
    show(0);
  }
})();
