/* Home: install tabs, the isometric hero, the levels picker.
   Level data comes from home.data.js (generated from the design). */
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
  // Start on the visitor's OS; the other tab stays one click away.
  if (window.orreryPlatform && window.orreryPlatform.detectOs(navigator) === "win") {
    var winTab = document.querySelector('[data-os="win"]');
    if (winTab) winTab.click();
  }
  var install = document.getElementById("install");
  if (install) install.querySelectorAll("[data-copy]").forEach(function (b) {
    b.addEventListener("click", function () {
      window.orreryCopy(b, b.closest("[data-os-panel]").querySelector("code").textContent);
    });
  });

  // isometric hero: all levels, then each one (blink, then hold), extensions, any language; a pick jumps there
  var stack = document.getElementById("iso-stack");
  if (stack) {
    var sec = stack.closest(".isoh");
    var fit = stack.querySelector(".isoh-fit");
    var scaler = fit.querySelector(".isoh-scale");
    var stage = fit.querySelector(".oi-iso-stage");
    var phone = window.matchMedia("(max-width:820px)");
    var still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    var timer;
    var go = function (lv, ph) {
      clearTimeout(timer);
      stack.className = "oi-iso-lv oi-lv-" + lv + " oi-p" + ph;
      var next = lv === "all" ? [0, "b", 6400] : lv === "ext" ? ["lang", "b", 8000] : lv === "lang" ? ["all", "b", 8500]
        : ph === "b" ? [lv, "y", 3400] : [lv === 8 ? "ext" : lv + 1, "b", 4600];
      if (!still) timer = setTimeout(function () { go(next[0], next[1]); }, next[2]);
    };
    stack.addEventListener("click", function (e) {
      var b = e.target.closest("[data-iso-pick]");
      if (b) { var k = b.getAttribute("data-iso-pick"); go(/^\d$/.test(k) ? +k : k, "b"); }
    });
    stage.addEventListener("mousemove", function (e) {
      var r = stage.getBoundingClientRect();
      stage.style.setProperty("--mx", ((e.clientX - r.left) / r.width - 0.5) * 2);
      stage.style.setProperty("--my", ((e.clientY - r.top) / r.height - 0.5) * 2);
    });
    stage.addEventListener("mouseleave", function () { stage.style.setProperty("--mx", 0); stage.style.setProperty("--my", 0); });
    // the stage is drawn at 1400 x 690; the phone shows the design's 358 x 481 crop of it, scaled to the width
    var size = function () {
      sec.classList.toggle("isoh--ph", phone.matches);
      var W = stack.clientWidth, k;
      if (phone.matches) {
        k = W / 358;
        fit.style.cssText = "width:" + W + "px;height:" + 481 * k + "px";
        scaler.style.transform = "translate(" + -314.3 * k + "px," + 4.2 * k + "px) scale(" + 0.7047 * k + ")";
      } else {
        W = Math.min(W, 1400); k = W / 1400;
        fit.style.cssText = "width:" + W + "px;height:" + 690 * k + "px";
        scaler.style.transform = "scale(" + k + ")";
      }
    };
    new ResizeObserver(size).observe(stack);
    size();
    go("all", "b");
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
