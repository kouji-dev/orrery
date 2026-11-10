/* design/design-system/dc-proto.js — runs a prototype inside an app component: a template with {{holes}}, <sc-for> and
   <sc-if>, and the `class Component extends DCLogic` that feeds it, drawn the way the Claude Design runtime drew them.
   The prototypes (ade, cloud, phone, harness) were canvas Design Components; this keeps their markup and behaviour
   byte for byte while the pages around them stay static.

   Same rules as the runtime it replaces:
   - an expression is a path (a.b[0].c), a literal, !x or a == / === / != / !== comparison; nothing else runs;
   - a text hole draws as <span class="sc-interp">…</span>; null, booleans and unresolved holes draw nothing;
   - a text node of only newlines and tabs (no space) is dropped, so the template's line breaks never show;
   - attributes, events (onClick, onChange = input, …), value/checked and ref follow React 18's rules;
   - setState merges at once and redraws in a microtask; componentDidMount / DidUpdate / WillUnmount run as before.
   The markup goes in the element's light DOM (the shadow root is one <slot>), so the page's and the prototype's CSS
   draw it, and the logic can reach it as it always did. Redraws patch the DOM in place, keyed by template position,
   so focus, caret and scroll survive.

   Use, in a component file loaded after this one (design-system/components.js lists it first):
     (self.DCProto = self.DCProto || []).push(function (proto, ds) {
       class Component extends proto.DCLogic { renderVals() { … } }
       ds.define('ds-ade-prototype', proto.element({
         template: `<div>{{title}}</div>`,                  // the markup, holes and all
         Logic: Component,
         props: { start: { editor: 'enum', default: 'agent' }, still: { editor: 'boolean', default: false } },
         css: ['../design-system/components/ade-prototype.css'], // page-level CSS the markup needs, page-relative
       }));
     });
   An attribute per prop: <ds-ade-prototype start="ide" still="">; a boolean prop is on when present and not "false". */
(self.DS = self.DS || []).push(function (ds) {
  'use strict';
  if (self.DCProto && self.DCProto.element) return;

  // ── expressions (the runtime's own evaluator) ───────────────────────────────────────────────────────────────
  const ID = /^[A-Za-z_$][A-Za-z0-9_$]*/, NUM = /^-?\d+(\.\d+)?$/;
  function wrapped(t) { let n = 0; for (let e = 0; e < t.length - 1; e++) if (t[e] === '(') n++; else if (t[e] === ')' && (n--, n === 0)) return false; return true; }
  function findEq(t) {
    let n = 0;
    for (let e = 0; e < t.length; e++) {
      const r = t[e];
      if (r === '[' || r === '(') n++;
      else if (r === ']' || r === ')') n--;
      else if (n === 0 && (r === '=' || r === '!') && t[e + 1] === '=') {
        if ((e > 0 && (t[e - 1] === '=' || t[e - 1] === '!')) || !t.slice(0, e).trim()) continue;
        return { index: e, op: t[e + 2] === '=' ? r + '==' : r + '=' };
      }
    }
    return null;
  }
  function path(t, n) {
    const e = n.match(ID); if (!e) return;
    let r = t == null ? undefined : t[e[0]], o = e[0].length;
    while (o < n.length) {
      if (n[o] === '.') { const s = n.slice(o + 1).match(ID) || n.slice(o + 1).match(/^\d+/); if (!s) return; r = r == null ? undefined : r[s[0]]; o += 1 + s[0].length; }
      else if (n[o] === '[') {
        let s = 1, i = o + 1;
        for (; i < n.length && s > 0; i++) { if (n[i] === '[') s++; else if (n[i] === ']' && (s--, s === 0)) break; }
        if (s !== 0) return;
        const l = evalx(t, n.slice(o + 1, i)); r = r == null ? undefined : r[l]; o = i + 1;
      } else return;
    }
    return r;
  }
  function evalx(t, n) {
    const e = String(n).trim(); if (!e) return;
    if (e[0] === '(' && e[e.length - 1] === ')' && wrapped(e)) return evalx(t, e.slice(1, -1));
    const r = findEq(e);
    if (r) {
      const o = evalx(t, e.slice(0, r.index)), s = evalx(t, e.slice(r.index + r.op.length));
      switch (r.op) { case '===': return o === s; case '!==': return o !== s; case '==': return o == s; default: return o != s; }
    }
    if (e[0] === '!') return !evalx(t, e.slice(1));
    if (e === 'true') return true; if (e === 'false') return false; if (e === 'null') return null;
    if (e === 'undefined') return undefined;
    if (NUM.test(e)) return Number(e);
    if (e.length >= 2 && (e[0] === '"' || e[0] === "'") && e[e.length - 1] === e[0]) return e.slice(1, -1);
    return path(t, e);
  }
  function getter(t) {
    const n = t.match(/^\s*\{\{([\s\S]+?)\}\}\s*$/);
    if (n) { const e = n[1]; return (s) => evalx(s, e); }
    if (t.includes('{{')) { const e = t.split(/\{\{([\s\S]+?)\}\}/g); return (s) => e.map((o, i) => (i & 1 ? (evalx(s, o) ?? '') : o)).join(''); }
    return () => t;
  }

  // ── template parsing (the runtime's preprocessing, then the browser's parser) ────────────────────────────────
  const CAMEL_PREFIX = 'sc-camel-';
  const ATTRS = `(?:=\\s*"[^"]*"|=\\s*'[^']*'|=(?!\\s*["'])|[^>=])*`;
  const TAGS = new RegExp('(<!---?>|<!--[\\s\\S]*?--!?>)|(<(script|style|textarea|title)(?=[\\s/>])' + ATTRS + '>)([\\s\\S]*?<\\/\\3(?=[\\s/>])[^>]*>)|<[a-zA-Z][^\\s/>]*(?=[\\s/>])' + ATTRS + '>', 'gi');
  const CAMEL = /=\s*"[^"]*"|=\s*'[^']*'|(\s)([a-z]+[A-Z][A-Za-z0-9]*)(?=\s*=)/g;
  // table and select parts are renamed while parsing, so <sc-for> may sit anywhere inside them
  const RAW = { select: 'sc-raw-select', table: 'sc-raw-table', tbody: 'sc-raw-tbody', thead: 'sc-raw-thead', tfoot: 'sc-raw-tfoot', tr: 'sc-raw-tr', td: 'sc-raw-td', th: 'sc-raw-th', caption: 'sc-raw-caption' };
  const UNRAW = Object.fromEntries(Object.entries(RAW).map(([a, b]) => [b, a]));
  const camelize = (t) => t.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
  function prep(t) {
    const fix = (e) => e.replace(CAMEL, (r, o, s) => (s === undefined ? r : o + CAMEL_PREFIX + s.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase())));
    t = t.replace(TAGS, (e, comment, open, _tag, rest) => (comment !== undefined ? e : open ? fix(open) + rest : fix(e)));
    for (const [n, e] of Object.entries(RAW)) t = t.replace(new RegExp('(</?)' + n + '(?=[\\s>])', 'gi'), '$1' + e);
    return t;
  }

  // React 18's attribute rules, for the names these templates use
  const BOOL_LITERAL = new Set('allowFullScreen async autoFocus autoPlay checked controls default defer disabled disablePictureInPicture disableRemotePlayback formNoValidate hidden itemScope loop multiple muted noModule noValidate open playsInline readOnly required reversed scoped seamless selected'.split(' '));
  const BOOLEAN = new Set('allowFullScreen async autoFocus autoPlay controls default defer disabled disablePictureInPicture disableRemotePlayback formNoValidate hidden loop noModule noValidate open playsInline readOnly required reversed scoped seamless itemScope'.split(' '));
  const BOOLISH = new Set('contentEditable draggable spellCheck autoReverse externalResourcesRequired focusable preserveAlpha'.split(' '));
  const PROPERTY = new Set(['checked', 'multiple', 'muted', 'selected']);
  const EVENT = { DoubleClick: ['dblclick'], Focus: ['focusin'], Blur: ['focusout'], Select: ['select', 'keyup', 'mouseup'] };
  const PASSIVE = new Set(['wheel', 'touchstart', 'touchmove']);
  const ON = { onclick: 'onClick', onchange: 'onChange', oninput: 'onInput', onkeydown: 'onKeyDown', onkeyup: 'onKeyUp', onmousedown: 'onMouseDown', onmouseup: 'onMouseUp', onmouseenter: 'onMouseEnter', onmouseleave: 'onMouseLeave', onfocus: 'onFocus', onblur: 'onBlur', ondoubleclick: 'onDoubleClick', oncontextmenu: 'onContextMenu', onmousemove: 'onMouseMove', onpointerdown: 'onPointerDown', onpointerup: 'onPointerUp', onpointermove: 'onPointerMove', onpointerenter: 'onPointerEnter', onpointerleave: 'onPointerLeave', onpointercancel: 'onPointerCancel', onlostpointercapture: 'onLostPointerCapture', ondragstart: 'onDragStart', ondragend: 'onDragEnd', ondragover: 'onDragOver' };
  function eventTypes(react, tag, type) {
    const n = react.slice(2);
    if (EVENT[n]) return EVENT[n];
    if (n === 'Change') return tag === 'select' || type === 'checkbox' || type === 'radio' || type === 'file' ? ['change'] : tag === 'input' || tag === 'textarea' ? ['input'] : ['change'];
    return [n.toLowerCase()];
  }

  const warned = new Set();
  const warn = (m) => { if (!warned.has(m)) { warned.add(m); console.warn('[dc-proto] ' + m); } };

  // compile: every template node becomes fn(scope, out, key) that pushes virtual nodes onto out
  function compileKids(node) {
    const out = [];
    node.childNodes.forEach((c) => { const f = compileNode(c); if (f) out.push(f); });
    return out;
  }
  const runKids = (kids, s, out, k) => kids.forEach((f, i) => f(s, out, k + '.' + i));
  function compileNode(n) {
    if (n.nodeType === 3) {
      const t = n.nodeValue || '';
      if (!t.includes('{{')) return !t.trim() && !t.includes(' ') ? null : (s, out, k) => out.push({ k, text: t });
      const parts = t.split(/\{\{([\s\S]+?)\}\}/g);
      return (s, out, k) => parts.forEach((p, i) => {
        const kk = k + ':' + i;
        if (!(i & 1)) { if (p) out.push({ k: kk, text: p }); return; }
        const v = evalx(s, p);
        if (v === undefined) { warn('{{ ' + p.trim() + ' }} never resolved, drawn as empty'); return; }
        if (v === null || typeof v === 'boolean') return;
        if (Array.isArray(v)) { v.forEach((x, j) => { if (x != null && typeof x !== 'boolean' && x !== '') out.push({ k: kk + ':' + j, text: String(x) }); }); return; }
        out.push({ k: kk, tag: 'span', ns: HTML, props: { class: 'sc-interp' }, kids: [{ k: kk + '.0', text: String(v) }] });
      });
    }
    if (n.nodeType !== 1) return null;
    const tag = n.localName;
    if (tag === 'sc-for') {
      const list = getter(n.getAttribute('list') || ''), as = n.getAttribute('as') || 'item', kids = compileKids(n), src = n.getAttribute('list');
      return (s, out, k) => {
        let l = list(s);
        if (!Array.isArray(l)) { if (l != null) warn('sc-for list="' + src + '" is not an array'); l = []; }
        l.forEach((item, u) => runKids(kids, Object.assign({}, s, { [as]: item, $index: u }), out, k + '/' + u));
      };
    }
    if (tag === 'sc-if') {
      const v = getter(n.getAttribute('value') || ''), kids = compileKids(n);
      return (s, out, k) => { if (v(s)) runKids(kids, s, out, k); };
    }
    const real = UNRAW[tag] || tag, ns = n.namespaceURI, custom = real.includes('-');
    const attrs = [];
    let type = null, defaultChecked = false;
    for (const { name, value } of [...n.attributes]) {
      let a = name.startsWith(CAMEL_PREFIX) ? camelize(name.slice(CAMEL_PREFIX.length)) : name;
      if (a === 'hint-size' || a === 'hint-placeholder-val' || a === 'sc-name' || a === 'data-dc-tpl') continue;
      if (a === 'type') type = value;
      if (/^on/i.test(a)) {
        const react = ON[a] || ON[a.toLowerCase()] || 'on' + a[2].toUpperCase() + a.slice(3);
        attrs.push({ ev: react, get: getter(value) });
        continue;
      }
      if (a === 'checked' && real === 'input' && !value.includes('{{')) { defaultChecked = true; continue; }
      if (a === 'ref') { attrs.push({ ref: true, get: getter(value) }); continue; }
      const lit = !value.includes('{{');
      attrs.push({ name: a, get: lit && value === '' && BOOL_LITERAL.has(a) ? () => true : getter(value) });
    }
    attrs.forEach((x) => { if (x.ev) x.types = eventTypes(x.ev, real, type); });
    const kids = compileKids(n.content || n);
    return (s, out, k) => {
      const v = { k, tag: real, ns, custom, props: {}, ev: null, ref: null, kids: [], dc: defaultChecked };
      for (const x of attrs) {
        const val = x.get(s);
        if (x.ev) { if (typeof val === 'function') { v.ev = v.ev || {}; x.types.forEach((t) => { (v.ev[t] = v.ev[t] || []).push(val); }); } }
        else if (x.ref) v.ref = typeof val === 'function' ? val : null;
        else v.props[x.name] = val;
      }
      runKids(kids, s, v.kids, k);
      out.push(v);
    };
  }

  // ── patching the light DOM ─────────────────────────────────────────────────────────────────────────────────
  const HTML = 'http://www.w3.org/1999/xhtml';
  function fire(e) {
    const fs = this.__dc_ev && this.__dc_ev[e.type];
    if (!fs) return;
    if (!('nativeEvent' in e)) { e.nativeEvent = e; e.persist = () => {}; }
    fs.forEach((f) => f(e));
  }
  function setProp(el, v, name, val) {
    const tag = v.tag;
    if (name === 'style') {
      if (val == null || val === false) { el.removeAttribute('style'); return; }
      const css = typeof val === 'object' ? Object.entries(val).map(([p, x]) => (p.startsWith('--') ? p : p.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase())) + ':' + x).join(';') : String(val);
      if (el.getAttribute('style') !== css) el.setAttribute('style', css);
      return;
    }
    if (name === 'value' && (tag === 'input' || tag === 'textarea' || tag === 'select')) return; // set after the children, below
    if (name === 'checked' && tag === 'input') { const c = !!val; if (el.checked !== c) el.checked = c; return; }
    if (!v.custom && PROPERTY.has(name)) { const c = !!val; if (el[name] !== c) el[name] = c; return; }
    let out;
    if (val == null || typeof val === 'function' || typeof val === 'symbol') out = null;
    else if (v.custom) out = String(val);
    else if (BOOLEAN.has(name)) out = val ? '' : null;
    else if (BOOLISH.has(name)) out = String(val);
    else if (typeof val === 'boolean') out = /^(data|aria)-/i.test(name) ? String(val) : null;
    else out = String(val);
    const attr = name === 'className' ? 'class' : name === 'htmlFor' ? 'for' : name;
    if (out === null) { if (el.hasAttribute(attr)) el.removeAttribute(attr); }
    else if (el.getAttribute(attr) !== out) el.setAttribute(attr, out);
  }
  function update(el, v, refs) {
    const old = el.__dc_p || {};
    for (const name in old) if (!(name in v.props)) setProp(el, v, name, null);
    for (const name in v.props) if (old[name] !== v.props[name] || name === 'checked' || PROPERTY.has(name)) setProp(el, v, name, v.props[name]);
    el.__dc_p = v.props;
    el.__dc_ev = v.ev;
    if (v.ev) {
      const on = el.__dc_on || (el.__dc_on = new Set());
      for (const t in v.ev) if (!on.has(t)) { on.add(t); el.addEventListener(t, fire, PASSIVE.has(t) ? { passive: true } : false); }
    }
    patch(el, v.kids, refs);
    if ('value' in v.props && (v.tag === 'input' || v.tag === 'textarea' || v.tag === 'select')) {
      const val = v.props.value == null ? '' : String(v.props.value);
      if (el.value !== val) el.value = val;
      if (v.tag === 'input' && el.getAttribute('value') !== val) el.setAttribute('value', val); // React keeps the attribute in step
    }
    if (v.ref !== el.__dc_ref) refs.push([el, v.ref]);
  }
  function create(v, refs) {
    if (v.text !== undefined) { const t = document.createTextNode(v.text); t.__dc_k = v.k; return t; }
    const el = document.createElementNS(v.ns || HTML, v.tag);
    el.__dc_k = v.k;
    if (v.dc || (v.tag === 'input' && v.props.checked)) el.defaultChecked = true; // React mirrors the first checked into the attribute
    if (v.tag === 'textarea' && v.props.value != null) el.defaultValue = String(v.props.value); // React's initial text
    update(el, v, refs);
    return el;
  }
  function detach(n) {
    if (n.nodeType !== 1) return;
    if (n.__dc_ref) { try { n.__dc_ref(null); } catch (e) { console.error(e); } n.__dc_ref = null; }
    for (let c = n.firstChild; c; c = c.nextSibling) detach(c);
  }
  function patch(parent, kids, refs) {
    const old = new Map();
    for (let n = parent.firstChild; n; n = n.nextSibling) if (n.__dc_k !== undefined) old.set(n.__dc_k, n);
    let cur = parent.firstChild;
    while (cur && cur.__dc_k === undefined) cur = cur.nextSibling;
    for (const v of kids) {
      let n = old.get(v.k);
      if (n && (v.text !== undefined ? n.nodeType !== 3 : n.nodeType !== 1 || n.localName !== v.tag || n.namespaceURI !== (v.ns || HTML))) n = null;
      if (n) { old.delete(v.k); if (v.text !== undefined) { if (n.data !== v.text) n.data = v.text; } else update(n, v, refs); }
      else n = create(v, refs);
      if (n === cur) { cur = cur.nextSibling; while (cur && cur.__dc_k === undefined) cur = cur.nextSibling; }
      else parent.insertBefore(n, cur);
    }
    for (const n of old.values()) { detach(n); n.remove(); }
  }

  // ── the logic's base class: the runtime's DCLogic ───────────────────────────────────────────────────────────
  class DCLogic {
    constructor(props) { this.props = props || {}; this.state = {}; this.__host = null; }
    setState(u, cb) { if (this.__host) this.__host.__setLogicState(u, cb); }
    forceUpdate() { if (this.__host) this.__host.__schedule(); }
    componentDidMount() {}
    componentDidUpdate() {}
    componentWillUnmount() {}
    renderVals() { return {}; }
  }

  // page-level CSS a prototype's markup needs (it lives in light DOM): fetched once, appended to <head> as <style>
  const pageCss = {};
  function addPageCss(href, id) {
    if (pageCss[href]) return;
    const el = pageCss[href] = document.createElement('style');
    if (id) el.id = id;
    el.setAttribute('data-dc-proto', href);
    document.head.appendChild(el);
    fetch(ds.url(href))
      .then((r) => { if (!r.ok) throw new Error('HTTP ' + r.status); return r.text(); })
      .then((t) => { el.textContent = t; })
      .catch((e) => console.error('[dc-proto] css "' + href + '" failed: ' + e.message + '. The path is relative to the page.'));
  }

  const SLOT = ds.css('../design-system/dc-proto.css');
  function element(def) {
    const meta = def.props || {};
    const names = Object.keys(meta).filter((k) => k[0] !== '$');
    let compiled = null;
    const compile = () => {
      if (compiled) return compiled;
      const t = document.createElement('template');
      t.innerHTML = prep(def.template);
      compiled = compileKids(t.content);
      return compiled;
    };
    return class extends ds.Base {
      static styles = [SLOT];
      static attributes = names;
      constructor() { super(); this.shadowRoot.innerHTML = '<slot></slot>'; this._dc = null; this._q = false; this._cbs = []; }
      __props() {
        const p = {};
        for (const k of names) {
          const a = this.getAttribute(k), m = meta[k] || {};
          p[k] = m.editor === 'boolean' ? (a === null ? !!m.default : a !== 'false') : (a === null ? m.default : a);
        }
        return p;
      }
      connectedCallback() {
        (def.css || []).forEach((c) => (typeof c === 'string' ? addPageCss(c) : addPageCss(c.href, c.id)));
        if (this._dc) return;
        const logic = this._dc = new def.Logic(this.__props());
        if (!logic.state) logic.state = {};
        logic.__host = this;
        this._mounted = false;
        this.__render();
      }
      disconnectedCallback() {
        const logic = this._dc; if (!logic) return;
        this._dc = null;
        try { logic.componentWillUnmount(); } catch (e) { console.error(e); }
        logic.__host = null;
        for (let c = this.firstChild; c; c = c.nextSibling) detach(c);
        this.replaceChildren();
      }
      attributeChangedCallback() {
        if (!this._dc) return;
        this._prev = this._dc.props;
        this._dc.props = this.__props();
        this.__schedule();
      }
      __setLogicState(u, cb) {
        const logic = this._dc; if (!logic) return;
        const s = logic.state || {};
        logic.state = Object.assign({}, s, typeof u === 'function' ? u(s, logic.props) : u);
        if (cb) this._cbs.push(cb);
        this.__schedule();
      }
      __schedule() {
        if (this._q) return;
        this._q = true;
        queueMicrotask(() => { this._q = false; if (this._dc) this.__render(); });
      }
      __render() {
        const logic = this._dc;
        let vals;
        try { vals = logic.renderVals() || {}; } catch (e) { console.error('[dc-proto] <' + this.localName + '> renderVals:', e); return; }
        const out = [], refs = [];
        try { compile().forEach((f, i) => f(vals, out, String(i))); patch(this, out, refs); }
        catch (e) { console.error('[dc-proto] <' + this.localName + '> render:', e); return; }
        for (const [el, ref] of refs) {
          const old = el.__dc_ref; el.__dc_ref = ref;
          try { if (old) old(null); if (ref) ref(el); } catch (e) { console.error(e); }
        }
        const prev = this._prev || logic.props; this._prev = null;
        try { if (!this._mounted) { this._mounted = true; logic.componentDidMount(); } else logic.componentDidUpdate(prev); } catch (e) { console.error(e); }
        const cbs = this._cbs.splice(0); cbs.forEach((f) => { try { f(); } catch (e) { console.error(e); } });
      }
    };
  }

  const api = { DCLogic, element, evalx };
  const queue = Array.isArray(self.DCProto) ? self.DCProto : [];
  self.DCProto = Object.assign(api, { push(fn) { fn(api, ds); } });
  queue.forEach((fn) => fn(api, ds));
});
