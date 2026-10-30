/* Compare: the feature table. Wide: all five tools, filtered by group. Narrow: Orrery beside one rival.
   Data comes from compare.data.js (generated from the design). */
(function () {
  "use strict";
  var D = window.ORRERY_COMPARE;
  var esc = function (s) { return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;"); };
  var G = { y: "✓", p: "~", n: "–", "": "" };
  var narrow = window.matchMedia("(max-width:820px)");
  var group = "all", rival = 1;
  var wins = D.TOOLS.map(function (_, i) {
    return D.GROUPS.reduce(function (n, g) { return n + g.rows.filter(function (r) { return r.w.indexOf(i) >= 0; }).length; }, 0);
  });
  var tabsEl = document.getElementById("cmp-tabs");
  var tbl = document.getElementById("cmp-tbl");

  function head(k) {
    var name = D.TOOLS[k], l = D.LOGO[name], pic = "";
    if (k === 0) pic = D.MARK;
    else if (/\.svg$/.test(l)) pic = '<img class="hl" src="' + l + '" alt="" width="16" height="16">';
    else if (l) pic = '<span class="hl hk ' + esc(l) + '" aria-hidden="true"></span>';   // hk-*: a one-colour mark, drawn as a mask
    return '<div class="' + (k === 0 ? "us" : "") + '" role="columnheader"><span class="hn">' + pic + esc(name) + '</span><span class="wins">' + wins[k] + " best</span></div>";
  }
  function render() {
    var cols = narrow.matches ? [0, rival] : [0, 1, 2, 3, 4];
    var groups = narrow.matches ? D.GROUPS : D.GROUPS.filter(function (g) { return group === "all" || g.id === group; });
    var items = narrow.matches
      ? D.TOOLS.slice(1).map(function (n, i) { return { id: i + 1, name: n, sel: rival === i + 1 }; })
      : [{ id: "all", name: "All" }].concat(D.GROUPS.map(function (g) { return { id: g.id, name: g.name }; })).map(function (t) { t.sel = group === t.id; return t; });
    tabsEl.setAttribute("aria-label", narrow.matches ? "Compare Orrery with" : "Filter features");
    tabsEl.innerHTML = items.map(function (t) { return '<button class="o-tab" type="button" role="tab" aria-selected="' + t.sel + '" data-id="' + t.id + '">' + esc(t.name) + "</button>"; }).join("");
    var h = '<div class="tr th" role="row"><div class="feat" role="columnheader">Feature</div>' + cols.map(head).join("") + "</div>";
    groups.forEach(function (g) {
      h += '<div class="tg" role="row"><span role="cell">' + esc(g.name) + "</span></div>";
      g.rows.forEach(function (r) {
        h += '<div class="tr" role="row"><div class="feat" role="rowheader">' + esc(r.f) + "</div>" + cols.map(function (k, i) {
          var c = r.c[k], cls = (i === 0 ? "us" : "") + (r.w.indexOf(k) >= 0 ? " win" : "");
          return '<div class="' + cls + '" role="cell"><div class="cell"><span class="mk mk-' + c.m + '" aria-hidden="true">' + G[c.m] + "</span><span>" + esc(c.t) + "</span></div></div>";
        }).join("") + "</div>";
      });
    });
    tbl.innerHTML = h;
  }
  tabsEl.addEventListener("click", function (e) {
    var b = e.target.closest("[data-id]");
    if (!b) return;
    if (narrow.matches) rival = +b.getAttribute("data-id"); else group = b.getAttribute("data-id");
    render();
  });
  narrow.addEventListener("change", render);
  render();
})();
