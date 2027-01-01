// The one script that runs in a web page (decision 0225), sent whole with each question (`pick.ts`, `script`). A string and
// not a function turned into text: the bundle need not keep a function's source. It runs in the page's own world, where the
// page can read it and change what it calls, so nothing secret is in it and its answer is only a claim.
//
// `q`: { n, o, op, w, … }: the question's number, the origin it is for, what is asked, the pane's width. An answer is
// { n, href, w, … } through `nsh.postMessage`, `w` the page's own width; boxes are in the page's points.
//
// It leaves nothing in the page but what `marks` follows with, which the next `marks` takes out.

/** No backtick and no `${` in it: the text is the program. */
export const SCRIPT = String.raw`function (q) {
  if (location.origin !== q.o) return;
  var KEY = Symbol.for("orrery.marks");
  var view = window.visualViewport;
  var scale = view ? view.scale : 1, left = view ? view.offsetLeft : 0, top = view ? view.offsetTop : 0;

  function send(more) {
    var out = { n: q.n, href: location.href, w: window.innerWidth };
    for (var k in more) out[k] = more[k];
    return window.nsh.postMessage(JSON.stringify(out));
  }
  function one(text, max) {
    var s = String(text || "").slice(0, 4000).replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\s]+/gu, " ").trim();
    return Array.from(s).slice(0, max).join("").trim();
  }
  function shown(el) { return el.innerText === undefined ? el.textContent : el.innerText; }
  function isField(el) { return /^(input|select|textarea)$/.test(el.localName); }
  // A field's value is never its words.
  function words(el) {
    var named = el.getAttribute("aria-label") || el.getAttribute("alt");
    if (!named && isField(el)) named = (el.labels && el.labels[0] && shown(el.labels[0])) || el.getAttribute("placeholder");
    else if (!named) named = shown(el);
    return one(named, 200) || one(el.getAttribute("title"), 200);
  }
  function up(el) {
    if (el.parentElement) return el.parentElement;
    var root = el.getRootNode();
    return root && root.host ? root.host : null;
  }
  function near(el) {
    var own = isField(el) ? "" : one(shown(el), 200);
    for (var p = up(el); p; p = up(p)) {
      var said = one(shown(p), 200);
      if (said.length > own.length) return one(said, 80);
    }
    return "";
  }

  // An id or a class a tool made changes with the next build.
  function tidy(name) {
    return /^[A-Za-z][\w-]{0,39}$/.test(name) && !/\d{3}|^(css|sc|jsx|svelte|ng|radix|ember)-|__|[-_](?=[A-Za-z]*\d)(?=\d*[A-Za-z])[A-Za-z0-9]{5,}$/.test(name);
  }
  function all(root, path) {
    try { return root.querySelectorAll(path); } catch (e) { return []; }
  }
  function step(el, root) {
    var tag = el.localName, test = el.getAttribute("data-testid") || "", id = el.id;
    if (typeof id === "string" && tidy(id) && all(root, "#" + id).length === 1) return { path: "#" + id, named: true };
    var path = tag, named = false;
    if (/^[\w .:-]{1,60}$/.test(test)) { path += '[data-testid="' + test + '"]'; named = true; }
    else {
      var classes = Array.from(el.classList).filter(tidy).slice(0, 2);
      if (classes.length) { path += "." + classes.join("."); named = true; }
    }
    var around = Array.from(el.parentNode ? el.parentNode.children : []);
    var same = around.filter(function (x) { return x.matches(path); });
    if (same.length > 1) path += ":nth-of-type(" + (around.filter(function (x) { return x.localName === tag; }).indexOf(el) + 1) + ")";
    return { path: path, named: named };
  }
  function pathIn(el, root) {
    var path = "", named = false;
    for (var e = el; e; e = e.parentElement) {
      var s = e === document.body ? { path: "body", named: false } : step(e, root);
      path = path ? s.path + " > " + path : s.path;
      named = named || s.named;
      if (named && all(root, path).length === 1) return path;
      if (e === document.body) break;
    }
    return all(root, path).length === 1 ? path : "";
  }
  function find(el) {
    var out = "";
    try {
      for (var e = el; e; ) {
        var root = e.getRootNode(), path = pathIn(e, root);
        if (!path) return "";
        out = out ? path + " >>> " + out : path;
        e = root.host || null;
      }
    } catch (e) { return ""; }
    return out.length > 300 ? "" : out;
  }
  // The root the path reaches, and what its last step fits there.
  function reach(path) {
    var root = document, steps = path ? path.split(" >>> ") : [];
    for (var i = 0; i < steps.length; i++) {
      var fits = all(root, steps[i]);
      if (i === steps.length - 1) return { root: root, fits: fits };
      if (fits.length !== 1 || !fits[0].shadowRoot) return { root: null, fits: [] };
      root = fits[0].shadowRoot;
    }
    return { root: root, fits: [] };
  }
  // A generator: each part looked at is a place to stop, so a long look is cut in slices.
  function* locate(mark) {
    var got = reach(mark.find), el = got.fits.length === 1 ? got.fits[0] : null;
    if (!mark.tag) return el ? { as: "same", el: el } : { as: "gone" };
    var counted = mark.find.indexOf(":nth-of-type(") >= 0;
    if (el && el.localName !== mark.tag) el = null;
    if (el && !counted && words(el) === mark.text) return { as: "same", el: el };
    var parts = got.root && (mark.text || counted) ? all(got.root, mark.tag) : [];
    if (parts.length > 2000) {
      if (counted && el && words(el) === mark.text && near(el) === mark.near) return { as: "same", el: el };
    } else {
      var same = [];
      for (var i = 0; i < parts.length; i++) {
        if (words(parts[i]) === mark.text) same.push(parts[i]);
        yield;
      }
      // Found by a place in a list, or there twice: only the words around it tell it from the next row's.
      if (counted || same.length > 1) same = same.filter(function (x) { return near(x) === mark.near; });
      if (same.length === 1) return { as: same[0] === el ? "same" : "moved", el: same[0] };
    }
    return el && !counted ? { as: "changed", el: el } : { as: "gone" };
  }
  function now(mark) {
    var run = locate(mark), r = run.next();
    while (!r.done) r = run.next();
    return r.value;
  }

  // What of it is in sight: cut by each box around it that scrolls or hides.
  function box(el) {
    var r = el.getBoundingClientRect();
    var b = { l: Math.max(0, r.left), t: Math.max(0, r.top), r: Math.min(window.innerWidth, r.right), b: Math.min(window.innerHeight, r.bottom) };
    for (var p = el; p && getComputedStyle(p).position !== "fixed" && (p = up(p)); ) {
      if (p === document.body || p === document.documentElement || !/auto|scroll|hidden|clip/.test(getComputedStyle(p).overflow)) continue;
      var c = p.getBoundingClientRect();
      b = { l: Math.max(b.l, c.left), t: Math.max(b.t, c.top), r: Math.min(b.r, c.right), b: Math.min(b.b, c.bottom) };
    }
    if (b.r - b.l < 1 || b.b - b.t < 1) return null;
    return { x: (b.l - left) * scale, y: (b.t - top) * scale, w: (b.r - b.l) * scale, h: (b.b - b.t) * scale };
  }
  function stand(found) {
    var b = found.el && found.el.isConnected ? box(found.el) : null;
    return { as: found.el && !b ? "hidden" : found.as, box: b };
  }

  function under(cx, cy) {
    var el = document.elementFromPoint(cx, cy);
    while (el && el.shadowRoot) {
      var inner = el.shadowRoot.elementFromPoint(cx, cy);
      if (!inner || inner === el) break;
      el = inner;
    }
    return el;
  }
  function partAt(cx, cy) {
    var el = under(cx, cy);
    if (!el) return null;
    var control = el.closest("a, button, select, [role=button]") || el.closest("svg");
    el = control || el;
    var r = el.getBoundingClientRect(), b = box(el);
    if (!b) return null;
    var spot = function (v, from, size) { return Math.max(0, Math.min(100, Math.round(size ? ((v - from) / size) * 100 : 0))); };
    return { tag: el.localName, text: words(el), find: find(el), near: near(el), box: b, spot: [spot(cx, r.left, r.width), spot(cy, r.top, r.height)], holds: !control && el.childElementCount > 0 };
  }
  function scrollAt(cx, cy, dx, dy) {
    var by = { left: dx, top: dy, behavior: "instant" };
    for (var el = under(cx, cy); el && el !== document.body && el !== document.documentElement; el = up(el)) {
      var s = getComputedStyle(el);
      var tall = dy && /auto|scroll/.test(s.overflowY) && (dy < 0 ? el.scrollTop > 0 : el.scrollTop + el.clientHeight < el.scrollHeight - 1);
      var wide = dx && /auto|scroll/.test(s.overflowX) && (dx < 0 ? el.scrollLeft > 0 : el.scrollLeft + el.clientWidth < el.scrollWidth - 1);
      if (tall || wide) return el.scrollBy(by);
    }
    window.scrollBy(by);
  }

  function follow(marks) {
    var found = null, run = null, frame = 0, wait = 0, cost = 0, last = "", over = false;
    var roots = [document];
    marks.forEach(function (m) {
      var r = m.find.indexOf(" >>> ") > 0 ? reach(m.find).root : null;
      if (r && roots.indexOf(r) < 0) roots.push(r);
    });
    function report() {
      var out = { marks: found.map(stand) }, text = JSON.stringify(out) + location.href + window.innerWidth;
      if (text !== last) { last = text; send(out); }
    }
    function* look() {
      var out = [];
      for (var i = 0; i < marks.length; i++) { out.push(yield* locate(marks[i])); yield; }
      found = out;
    }
    function slice() {
      frame = 0;
      if (over) return;
      view = window.visualViewport;
      if (view) { scale = view.scale; left = view.offsetLeft; top = view.offsetTop; }
      if (run) {
        var from = Date.now(), r = run.next();
        while (!r.done && Date.now() - from < 8) r = run.next();
        cost += Date.now() - from;
        if (!r.done) return again();
        run = null;
      }
      if (found) report();
    }
    function again() { if (!frame && !over) frame = requestAnimationFrame(slice); }
    function begin() { wait = 0; cost = 0; run = look(); again(); }
    function changed() { if (!wait && !over) wait = setTimeout(begin, Math.max(250, 20 * cost)); }
    var heard = [[window, "resize", again], [window, "popstate", changed], [window, "hashchange", changed]];
    if (view) heard.push([view, "scroll", again], [view, "resize", again]);
    var watch = new MutationObserver(changed);
    roots.forEach(function (r) {
      heard.push([r, "scroll", again], [r, "load", again]);
      watch.observe(r,{ subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["class", "id", "style", "hidden", "open", "title", "alt", "aria-label", "data-testid"] });
    });
    heard.forEach(function (h) { h[0].addEventListener(h[1], h[2], { capture: true, passive: true }); });
    begin();
    return function () {
      over = true;
      watch.disconnect();
      clearTimeout(wait);
      if (frame) cancelAnimationFrame(frame);
      heard.forEach(function (h) { h[0].removeEventListener(h[1], h[2], { capture: true }); });
    };
  }

  function secret(el) {
    if (/^(password|hidden|file)$/.test(el.type)) return true;
    if (/(^|\s)(cc-\S*|one-time-code|\S*-password)(\s|$)/i.test(el.getAttribute("autocomplete") || "")) return true;
    return /pass|pwd|token|secret|code|card|cvc|cvv|otp|auth|csrf|xsrf|api.?key|(^|[^a-z])pin([^a-z]|$)/i.test([el.name, el.id, words(el)].join(" "));
  }
  function readAll() {
    var roots = [document], text = document.body ? shown(document.body) || "" : "", cut = false;
    for (var i = 0; i < roots.length && i < 200; i++) {
      var inside = roots[i].querySelectorAll("*");
      for (var j = 0; j < inside.length && j < 20000; j++) {
        var r = inside[j].shadowRoot;
        if (!r) continue;
        roots.push(r);
        text += "\n" + Array.from(r.children).filter(function (x) { return !/^(style|script|template)$/.test(x.localName); }).map(shown).join("\n");
      }
    }
    function seen(path) {
      var out = [];
      roots.forEach(function (root) {
        Array.from(root.querySelectorAll(path)).forEach(function (el) {
          if (el.type === "hidden") return out.push(el);
          if (getComputedStyle(el).visibility !== "hidden" && getComputedStyle(el).display !== "none") out.push(el);
        });
      });
      if (out.length > 200) cut = true;
      return out.slice(0, 200);
    }
    var headings = seen("h1, h2, h3, h4, h5, h6, [role=heading]").map(function (el) {
      var level = Number(/^h[1-6]$/.test(el.localName) ? el.localName[1] : el.getAttribute("aria-level"));
      return { level: level >= 1 && level <= 9 ? Math.round(level) : 2, text: words(el), find: find(el) };
    });
    var fields = seen("input:not([type=button]):not([type=submit]):not([type=reset]):not([type=image]), select, textarea").map(function (el) {
      var tick = /^(checkbox|radio)$/.test(el.type);
      var out = { label: words(el), type: el.type || el.localName, filled: tick ? el.checked : !!el.value, find: find(el) };
      if (!tick && !secret(el)) out.value = one(el.value, 200);
      return out;
    });
    if (text.length > 50000) { cut = true; text = text.slice(0, 50000); }
    var out = { text: text, headings: headings, fields: fields, cut: cut };
    while (JSON.stringify(out).length > 190000) {
      out = { text: out.text.slice(0, out.text.length >> 1), headings: out.headings.slice(0, out.headings.length >> 1), fields: out.fields.slice(0, out.fields.length >> 1), cut: true };
    }
    return out;
  }

  if (q.op === "part" || q.op === "wheel") {
    var k = window.innerWidth / q.w / scale, cx = q.x * k + left, cy = q.y * k + top;
    if (q.op === "wheel") scrollAt(cx, cy, q.dx, q.dy);
    return send({ part: partAt(cx, cy) });
  }
  if (q.op === "read") return send({ read: readAll() });
  if (q.op === "show") {
    var found = now(q.mark);
    if (found.el) found.el.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
    return send({ mark: stand(found) });
  }
  if (q.op === "marks") {
    if (window[KEY]) window[KEY]();
    delete window[KEY];
    if (q.n) Object.defineProperty(window, KEY, { value: follow(q.marks), configurable: true });
  }
}`;
