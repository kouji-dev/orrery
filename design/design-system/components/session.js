// <ds-session sid="stripe-retry"> — one agent conversation and its composer, drawn from window.OrrSessions
// (sessions.js, which loads this file). Attributes, slots and events: see the header of sessions.js.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done && window.OrrSessions) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, svgIcon }) {
    const OrrSessions = window.OrrSessions;
    const ICO = (n, s) => svgIcon(n, s || 'sm');
    const md = (t) => esc(t).replace(/`([^`]+)`/g, '<code>$1</code>');
    const harnessChip = (h) => '<span class="gl" style="color:' + h.ink + ';border-color:color-mix(in oklch,' + h.ink + ',transparent 64%);background:color-mix(in oklch,' + h.ink + ',transparent 84%)">' + (h.logo ? '<ds-logo size="12"></ds-logo>' : h.glyph) + '</span>';
    const CMDS = [['/extensions', 'browse, install and manage extensions'], ['/model', 'switch the model or the harness'], ['/compact', 'summarize the history to free context'], ['/cost', 'tokens and cost for this session'], ['/review', 'open the changes'], ['/clear', 'a fresh conversation, same model'], ['/help', 'what you can type']];

    ds.define('ds-session', class extends Element {
      static attributes = ['sid', 'still', 'readonly', 'ro-text'];
      static styles = [...styles, ds.css('../design-system/components/session.css')];
      attrChanged(n) {
        if (n === 'sid') { this.saveDraft(); this.cache = {}; this.menu = null; this.stick = true; if (this.$('.col')) { this.$('.col').innerHTML = ''; this.paint(); this.loadDraft(); } return true; }
        if (n === 'still') return true;
        if (this.$('.cmp')) { this.paint(); return true; }
        return false;
      }
      get sid() { return this.a('sid', 'stripe-retry'); }
      mounted() {
        this.unsub = OrrSessions.subscribe((e) => { if (e.id === this.sid) this.schedule(); });
      }
      unmounted() { if (this.unsub) this.unsub(); this.unsub = null; }
      schedule() { if (this.raf) return; this.raf = requestAnimationFrame(() => { this.raf = 0; this.paint(); }); }
      render() {
        this.cache = {}; this.stick = true;
        this.html('<div class="thread" part="thread"><div class="col" role="log" aria-live="polite" aria-relevant="additions"></div></div>' +
          '<slot name="dock" class="dock"></slot><div class="queue" aria-label="Queued messages"></div>' +
          '<div class="cwrap"><div class="cmp"><div class="pop" hidden role="listbox"></div>' +
          '<textarea class="ta" rows="1" aria-label="Message"></textarea><div class="bar"></div></div></div>');
        const th = this.$('.thread'), ta = this.$('.ta');
        th.addEventListener('scroll', () => { this.stick = th.scrollHeight - th.scrollTop - th.clientHeight < 48; });
        // the dock or the composer can grow after a paint: a thread that followed the end keeps following it
        try { this._ro = new ResizeObserver(() => { if (this.stick) th.scrollTop = th.scrollHeight; }); this._ro.observe(th); this._ro.observe(this.$('.col')); } catch (e) {}
        th.addEventListener('click', (e) => this.onThreadClick(e));
        th.addEventListener('input', (e) => this.onThreadInput(e));
        th.addEventListener('keydown', (e) => this.onThreadKey(e));
        ta.addEventListener('input', () => { this.grow(); OrrSessions.setDraft(this.sid, ta.value); this.updatePop(); this.paintBar(); });
        ta.addEventListener('keydown', (e) => this.onKey(e));
        ta.addEventListener('blur', () => setTimeout(() => { if (!this.shadowRoot.activeElement || !this.$('.pop').contains(this.shadowRoot.activeElement)) { if (this.menu && this.menu.auto) this.closePop(); } }, 120));
        this.$('.bar').addEventListener('click', (e) => this.onBar(e));
        this.$('.pop').addEventListener('mousedown', (e) => e.preventDefault());
        this.$('.pop').addEventListener('click', (e) => this.onPop(e));
        this.$('.queue').addEventListener('click', (e) => { const b = e.target.closest('[data-unq]'); if (b) OrrSessions.unqueue(this.sid, +b.dataset.unq); });
        this.addEventListener('keydown', (e) => { if (e.key === 'Escape' && this.menu) { e.preventDefault(); this.closePop(); this.$('.ta').focus(); } });
        this.loadDraft();
        this.paint();
      }
      saveDraft() { const t = this.$('.ta'); if (t) OrrSessions.setDraft(this.sid, t.value); }
      loadDraft() { const t = this.$('.ta'); if (t) { t.value = OrrSessions.draft(this.sid); this.grow(); } }
      grow() { const t = this.$('.ta'); t.style.height = 'auto'; t.style.height = Math.min(t.scrollHeight, 220) + 'px'; }

      // ── thread ──
      paint() {
        const col = this.$('.col'); if (!col) return;
        const id = this.sid; const a = OrrSessions.agent(id); if (!a) { col.innerHTML = '<div class="ev">no session ' + esc(id) + '</div>'; return; }
        const tx = OrrSessions.items(id); const st = OrrSessions.state(id);
        const th = this.$('.thread'); const stick = this.stick;
        const parts = tx.map((x) => [x._k, this.item(x, a)]);
        const streaming = tx.some((x) => x.streaming); const runTool = tx.filter((x) => x.k === 'tool' && x.state === 'running').pop();
        if (st === 'running' && !streaming && !tx.some((x) => x.k === 'consent')) parts.push(['_work', '<div class="working"><span class="spin" aria-hidden="true"></span>' + esc(runTool ? runTool.label + ' · ' + runTool.cmd : 'thinking') + '</div>']);
        if (tx.every((x) => x.k === 'meta') && !this.has('readonly')) parts.push(['_empty', this.emptyHtml(a)]);
        // keyed patch: only changed items are rebuilt, so inputs inside cards keep focus and scroll stays put
        const have = new Map(); Array.from(col.children).forEach((n) => have.set(n.dataset.k, n));
        let prev = null;
        parts.forEach(([k, html]) => {
          let n = have.get(k);
          if (!n || this.cache[k] !== html) {
            const tmp = document.createElement('div'); tmp.dataset.k = k; tmp.innerHTML = html;
            if (n) {
              const f = this.shadowRoot.activeElement; const inside = f && n.contains(f);
              const sel = inside && f.dataset ? (f.dataset.val ? '[data-val="' + f.dataset.val + '"]' : f.dataset.fval ? '[data-fval="' + f.dataset.fval + '"][data-f="' + f.dataset.f + '"]' : '') : '';
              const pos = inside && f.selectionStart != null ? f.selectionStart : null;
              n.replaceWith(tmp); n = tmp;
              if (sel) { const g = n.querySelector(sel); if (g) { g.focus(); if (pos != null) try { g.setSelectionRange(pos, pos); } catch (er) {} } }
            } else n = tmp;
            this.cache[k] = html;
          }
          have.delete(k);
          const want = prev ? prev.nextSibling : col.firstChild;
          if (want !== n) col.insertBefore(n, want);
          prev = n;
        });
        have.forEach((n, k) => { n.remove(); delete this.cache[k]; });
        if (stick) th.scrollTop = th.scrollHeight;
        const q = OrrSessions.queue(id);
        this.$('.queue').innerHTML = q.map((t, i) => '<span class="qchip" title="Runs after this turn">' + ICO('clock', 'xs') + '<span>' + esc(t) + '</span><button class="ib" data-unq="' + i + '" aria-label="Remove from the queue">' + ICO('x', 'xs') + '</button></span>').join('');
        this.paintBar();
      }
      emptyHtml(a) {
        const S = ['Pick up the work on ' + a.branch + ': what is left to do?', 'Explain how ' + (OrrSessions.files(a.id)[0] || { path: 'this project' }).path + ' works', 'Run the tests and fix what fails'];
        return '<div class="empty"><h3>' + esc(a.task) + '</h3>' + S.map((s, i) => '<button class="sugg" data-sugg="' + esc(s) + '"><span class="n">' + (i + 1) + '</span>' + esc(s) + '</button>').join('') + '</div>';
      }
      item(x, a) {
        const H = OrrSessions.HARNESS[a.prov] || OrrSessions.HARNESS.claude;
        if (x.k === 'meta') return '<div class="meta">── session: ' + esc(a.wt + ' · ' + a.branch + ' · ' + H.name + ' · ' + a.model) + ' ──</div>';
        if (x.k === 'user') return '<div class="msg user"><div class="who"><span class="you">you</span><span>' + esc(x.time) + '</span><span class="acts"><button class="ib" data-act="edit" data-k="' + x._k + '" title="Edit and resend">' + ICO('edit', 'xs') + '</button><button class="ib" data-act="copy" data-k="' + x._k + '" title="Copy">' + ICO('copy', 'xs') + '</button></span></div><div class="box">' + md(x.text) + '</div></div>';
        if (x.k === 'agent') {
          const txt = x.streaming ? x.text.slice(0, x.shown || 0) : x.text;
          return '<div class="msg agent"><div class="who">' + harnessChip(H) + '<span>' + esc(x.time) + '</span><span class="acts"><button class="ib" data-act="copy" data-k="' + x._k + '" title="Copy">' + ICO('copy', 'xs') + '</button><button class="ib" data-act="retry" data-k="' + x._k + '" title="Retry this answer">' + ICO('refresh', 'xs') + '</button></span></div><div class="box">' + md(txt) + (x.streaming ? '<span class="caret" aria-hidden="true"></span>' : '') + '</div></div>';
        }
        if (x.k === 'reason') return '<div><button class="fold" data-tog="' + x._k + '" aria-expanded="' + !!x.open + '"><span class="s">✻</span>Thought for ' + esc(x.secs) + 's ' + (x.open ? '▾' : '▸') + '</button>' + (x.open ? '<div class="rbody">' + md(x.text) + '</div>' : '') + '</div>';
        if (x.k === 'event') return '<div class="ev ' + (x.tone || '') + '"><span class="i">⟡</span><span>' + esc(x.text) + '</span></div>';
        if (x.k === 'tool') {
          const has = !!(x.out && x.out.length);
          return '<div class="tool"><button class="row" data-tog="' + x._k + '" aria-expanded="' + (!!x.open && has) + '"' + (has ? '' : ' aria-disabled="true"') + '><span class="d ' + esc(x.state) + '"></span><span class="lb">' + esc(x.label) + '</span><span class="cmd">' + esc(x.cmd) + '</span><span class="mt' + (x.state === 'error' ? ' err' : '') + '">' + esc([x.tok, x.lines].filter(Boolean).join(' · ')) + '</span>' + (has ? '<span class="ch">' + ICO('chevron-down', 'xs') + '</span>' : '') + '</button>' +
            (x.open && has ? '<div class="out">' + x.out.map((l) => '<div class="' + (/^✗|Error|failed/.test(l) ? 'e' : /^✓|passed/.test(l) ? 'o' : '') + '">' + esc(l) + '</div>').join('') + '</div>' : '') + '</div>';
        }
        if (x.k === 'ext') {
          const open = x.state !== 'done' || !!x.open;
          return '<div class="tool ext"><button class="row" data-tog="' + x._k + '" aria-expanded="' + open + '"><span class="d ' + (x.state === 'error' ? 'error' : x.state === 'running' ? 'running' : '') + '"></span><span class="lb">' + esc(x.ext) + ' · model</span><span class="cmd">' + esc(x.prompt) + '</span><span class="mt' + (x.state === 'error' ? ' err' : '') + '">' + esc((x.tok || '') + ' · ' + ({ running: 'running', done: 'done', error: 'failed' }[x.state])) + '</span><span class="ch">' + ICO('chevron-down', 'xs') + '</span></button>' +
            (open ? '<div class="out"><div class="' + (x.state === 'error' ? 'e' : '') + '">' + esc(x.state === 'error' ? x.error : x.answer) + (x.state === 'running' ? ' …' : '') + '</div>' + (x.state === 'done' && x.usage ? '<div class="u">' + esc(x.usage) + '</div>' : '') + '</div>' : '') + '</div>';
        }
        if (x.k === 'edits') {
          const fs = OrrSessions.files(a.id); const add = fs.reduce((n, f) => n + f.add, 0), del = fs.reduce((n, f) => n + f.del, 0);
          if (!fs.length) return '<div class="ev"><span class="i">⟡</span><span>no file changes yet</span></div>';
          return '<div class="card"><div class="hd">' + ICO('git-commit', 'sm') + '<span class="t">edited ' + fs.length + (fs.length === 1 ? ' file' : ' files') + '</span><span class="mono add">+' + add + '</span><span class="mono del">−' + del + '</span><span class="r"><button class="lnk" data-open="">open changes →</button></span></div>' +
            '<div class="bd"><div class="chips">' + fs.slice(0, 4).map((f) => '<button class="fchip" data-open="' + esc(f.path) + '" title="' + esc(f.path) + '">' + esc(f.name) + ' <span class="add">+' + f.add + '</span>' + (f.del ? '<span class="del">−' + f.del + '</span>' : '') + '</button>').join('') + (fs.length > 4 ? '<button class="fchip" data-open="">show all ' + fs.length + '</button>' : '') + '</div></div></div>';
        }
        if (x.k === 'consent') {
          return '<section class="card consent" aria-label="Permission request"><div class="hd">' + ICO('zap', 'sm') + '<span class="t">' + esc(x.title) + '</span><span class="r">' + esc(x.time || 'now') + '</span></div><div class="bd"><div class="cmdbox">$ ' + esc(x.cmd) + '</div>' +
            '<div class="btns"><button class="o-btn o-btn--sm" data-ans="once">Allow once<span class="o-kbd"><kbd class="o-kbd__key">Y</kbd></span></button><button class="o-btn o-btn--outline o-btn--sm" data-ans="always">Always<span class="o-kbd"><kbd class="o-kbd__key">A</kbd></span></button><button class="o-btn o-btn--ghost o-btn--sm" data-ans="deny">Deny<span class="o-kbd"><kbd class="o-kbd__key">N</kbd></span></button></div></div></section>';
        }
        if (x.k === 'ask') return this.askHtml(x);
        return '';
      }
      askHtml(x) {
        const k = x._k; let body = '';
        if (x.kind === 'choose') {
          const sel = x.sel || (x.many ? [] : '');
          body += '<div class="opts" role="' + (x.many ? 'group' : 'radiogroup') + '">' + (x.choices || []).map((c) => { const on = x.many ? sel.indexOf(c) >= 0 : sel === c; return '<button class="opt" data-pick="' + esc(c) + '" data-ak="' + k + '" aria-pressed="' + on + '">' + (x.many ? (on ? '☑' : '☐') + ' ' : '') + esc(c) + (c === x.dflt ? '<span class="sub">default</span>' : '') + '</button>'; }).join('') + '</div>';
        } else if (x.kind === 'text') {
          body += x.multiline ? '<textarea class="inp' + (x.err ? ' bad' : '') + '" data-val="' + k + '" placeholder="' + esc(x.placeholder || '') + '">' + esc(x.val || '') + '</textarea>' : '<input class="inp' + (x.err ? ' bad' : '') + '" data-val="' + k + '" placeholder="' + esc(x.placeholder || '') + '" value="' + esc(x.val || '') + '">';
        } else if (x.kind === 'form') {
          body += '<div class="grid2">' + (x.fields || []).map((f) => { const e = (x.errs || {})[f.name]; return '<div class="fld"><label>' + esc(f.label + (f.required ? ' *' : '')) + '</label><input class="inp' + (e ? ' bad' : '') + '" data-fval="' + k + '" data-f="' + esc(f.name) + '" placeholder="' + esc(f.placeholder || '') + '" value="' + esc((x.vals || {})[f.name] || '') + '">' + (e ? '<div class="err">' + esc(e) + '</div>' : '') + '</div>'; }).join('') + '</div>';
        }
        if (x.err) body += '<div class="err">' + esc(x.err) + '</div>';
        const btns = x.kind === 'confirm'
          ? '<button class="o-btn o-btn--sm" data-yes="' + k + '">Yes<span class="o-kbd"><kbd class="o-kbd__key">Y</kbd></span></button><button class="o-btn o-btn--outline o-btn--sm" data-no="' + k + '">No<span class="o-kbd"><kbd class="o-kbd__key">N</kbd></span></button>'
          : '<button class="o-btn o-btn--sm" data-submit="' + k + '">' + (x.kind === 'form' ? 'Submit' : 'Answer') + '</button><button class="o-btn o-btn--ghost o-btn--sm" data-skip="' + k + '">Skip</button>' + (x.kind === 'text' && x.multiline ? '<span class="hint">↵ answers · ⇧↵ new line</span>' : '');
        return '<section class="card ask" aria-label="' + esc(x.ext) + ' asks"><div class="hd">' + ICO('help', 'sm') + '<span class="t">' + esc(x.ext) + ' asks</span><span class="r">' + esc(x.time || 'now') + '</span></div><div class="bd"><div class="q">' + md(x.q) + '</div>' + (x.detail ? '<div class="det">' + esc(x.detail) + '</div>' : '') + body + '<div class="btns">' + btns + '</div></div></section>';
      }
      onThreadClick(e) {
        const id = this.sid; const t = e.target.closest('button'); if (!t) return;
        const d = t.dataset;
        if (d.tog) { const x = OrrSessions.items(id).find((y) => y._k === d.tog); if (x && (x.k !== 'tool' || (x.out && x.out.length))) OrrSessions.patch(id, d.tog, { open: !(x.k === 'ext' ? (x.state !== 'done' || x.open) : x.open) }); return; }
        if (d.open !== undefined) { emit(this, 'ds-open-changes', { sid: id, path: d.open || '' }); return; }
        if (d.ans) { OrrSessions.answer(id, d.ans); return; }
        if (d.sugg) { this.$('.ta').value = d.sugg; this.grow(); this.$('.ta').focus(); this.paintBar(); return; }
        if (d.pick) { const x = OrrSessions.items(id).find((y) => y._k === d.ak); if (!x) return; const sel = x.sel || (x.many ? [] : ''); OrrSessions.patch(id, x._k, { err: '', sel: x.many ? (sel.indexOf(d.pick) >= 0 ? sel.filter((q) => q !== d.pick) : sel.concat([d.pick])) : d.pick }); return; }
        if (d.submit) { OrrSessions.askSubmit(id, d.submit); return; }
        if (d.skip) { OrrSessions.askDone(id, d.skip, null); return; }
        if (d.yes) { OrrSessions.askDone(id, d.yes, 'Yes'); return; }
        if (d.no) { OrrSessions.askDone(id, d.no, 'No'); return; }
        if (d.act) {
          const x = OrrSessions.items(id).find((y) => y._k === d.k); if (!x) return;
          if (d.act === 'copy') { try { navigator.clipboard.writeText(x.text); } catch (er) {} t.innerHTML = ICO('check', 'xs'); setTimeout(() => { t.innerHTML = ICO('copy', 'xs'); }, 1200); }
          if (d.act === 'edit') { this.$('.ta').value = x.text; this.grow(); this.$('.ta').focus(); this.paintBar(); }
          if (d.act === 'retry' && OrrSessions.state(id) !== 'running') OrrSessions.restream(id, x._k);
        }
      }
      onThreadInput(e) {
        const id = this.sid; const t = e.target; const d = t.dataset;
        if (d.val) { const x = OrrSessions.items(id).find((y) => y._k === d.val); if (x) { x.val = t.value; if (x.err) { x.err = ''; t.classList.remove('bad'); } } }
        if (d.fval) { const x = OrrSessions.items(id).find((y) => y._k === d.fval); if (x) { x.vals = Object.assign({}, x.vals); x.vals[d.f] = t.value; } }
      }
      onThreadKey(e) {
        const t = e.target; const id = this.sid;
        if (t.dataset && t.dataset.val && e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); OrrSessions.askSubmit(id, t.dataset.val); return; }
        if (t.dataset && t.dataset.fval && e.key === 'Enter') { e.preventDefault(); OrrSessions.askSubmit(id, t.dataset.fval); return; }
        if (/^(INPUT|TEXTAREA)$/.test(t.tagName) || e.ctrlKey || e.metaKey || e.altKey) return;
        const k = e.key.toLowerCase(); const tx = OrrSessions.items(id);
        if (tx.some((x) => x.k === 'consent') && ['y', 'a', 'n'].indexOf(k) >= 0) { e.preventDefault(); OrrSessions.answer(id, { y: 'once', a: 'always', n: 'deny' }[k]); return; }
        const cf = tx.find((x) => x.k === 'ask' && x.kind === 'confirm');
        if (cf && (k === 'y' || k === 'n')) { e.preventDefault(); OrrSessions.askDone(id, cf._k, k === 'y' ? 'Yes' : 'No'); }
      }

      // ── composer ──
      paintBar() {
        const bar = this.$('.bar'); if (!bar) return;
        const id = this.sid; const a = OrrSessions.agent(id); if (!a) return;
        const H = OrrSessions.HARNESS[a.prov] || OrrSessions.HARNESS.claude; const busy = OrrSessions.state(id) === 'running'; const ro = this.has('readonly');
        const ta = this.$('.ta'); const has = !!ta.value.trim();
        ta.disabled = ro; ta.placeholder = ro ? this.a('ro-text', 'read-only') : 'Message ' + id + ' · @ file · / command · ↵ send · ⇧↵ newline';
        this.$('.cmp').classList.toggle('busy', busy); this.$('.cmp').classList.toggle('ro', ro);
        const html = '<button class="ib" data-bar="attach" title="Attach a file · @ also works" aria-label="Attach"' + (ro ? ' disabled' : '') + '>' + ICO('paperclip', 'sm') + '</button>' +
          '<button class="chip" data-bar="harness" aria-haspopup="listbox" aria-expanded="' + (this.menu && this.menu.kind === 'harness') + '" title="Harness · the agent loop that runs this session"' + (ro ? ' disabled' : '') + '>' + harnessChip(H) + esc(H.name) + ICO('chevron-down', 'xs') + '</button>' +
          '<button class="chip" data-bar="model" aria-haspopup="listbox" aria-expanded="' + (this.menu && this.menu.kind === 'model') + '" title="Model · ' + esc(OrrSessions.provOf(a.model)) + '"' + (ro ? ' disabled' : '') + '>' + ICO('sparkle', 'xs') + '<span class="m">' + esc(a.model) + '</span>' + ICO('chevron-down', 'xs') + '</button>' +
          '<span class="use" title="this session">' + esc(a.tok + ' tok · ' + a.cost + ' · ctx ' + a.ctx) + '</span><span class="sp"></span>' +
          '<button class="o-btn o-btn--outline o-btn--sm" data-bar="stop"' + (busy ? '' : ' disabled') + ' title="Stop the turn · Esc">' + ICO('stop', 'xs') + 'Stop</button>' +
          '<button class="o-btn o-btn--sm send" data-bar="send"' + (has && !ro ? '' : ' disabled') + ' title="' + (busy ? 'Queue · runs after this turn' : 'Send · ↵') + '">' + ICO('send', 'xs') + (busy && has ? 'Queue' : 'Send') + '</button>';
        if (bar._h !== html) { bar.innerHTML = html; bar._h = html; }
      }
      onBar(e) {
        const b = e.target.closest('[data-bar]'); if (!b || b.disabled) return;
        const k = b.dataset.bar; const ta = this.$('.ta');
        if (k === 'send') this.submit();
        else if (k === 'stop') OrrSessions.stop(this.sid);
        else if (k === 'attach') { const v = ta.value; ta.value = v + (v && !/\s$/.test(v) ? ' ' : '') + '@'; ta.focus(); this.grow(); this.updatePop(); }
        else if (k === 'harness' || k === 'model') { if (this.menu && this.menu.kind === k) this.closePop(); else this.openMenu(k); }
      }
      submit() {
        const ta = this.$('.ta'); const v = ta.value.trim(); if (!v || this.has('readonly')) return;
        const id = this.sid;
        if (v[0] === '/') {
          const name = v.split(/\s+/)[0];
          if (name === '/model') { ta.value = ''; this.grow(); this.openMenu('model'); return; }
          if (name === '/review') { ta.value = ''; this.grow(); emit(this, 'ds-open-changes', { sid: id, path: '' }); this.paintBar(); return; }
          if (OrrSessions.command(id, v)) { ta.value = ''; OrrSessions.setDraft(id, ''); this.grow(); this.closePop(); this.paintBar(); return; }
        }
        if (!emit(this, 'ds-session-send', { sid: id, text: v })) return;
        OrrSessions.send(id, v); ta.value = ''; OrrSessions.setDraft(id, ''); this.grow(); this.closePop(); this.stick = true; this.paint();
      }
      onKey(e) {
        const m = this.menu;
        if (m && m.items && m.items.length && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); m.sel = (m.sel + (e.key === 'ArrowDown' ? 1 : m.items.length - 1)) % m.items.length; this.drawPop(); return; }
        if (m && m.items && m.items.length && (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey && m.auto))) { e.preventDefault(); this.choose(m.items[m.sel]); return; }
        if (m && m.items && m.items.length && e.key === 'Enter' && !e.shiftKey && !m.auto) { e.preventDefault(); this.choose(m.items[m.sel]); return; }
        if (e.key === 'Escape') { if (m) { e.preventDefault(); this.closePop(); return; } if (OrrSessions.state(this.sid) === 'running') { e.preventDefault(); OrrSessions.stop(this.sid); } return; }
        if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); this.submit(); }
      }
      // pop-ups: / commands and @ files open while typing; harness and model open from the chips
      updatePop() {
        const ta = this.$('.ta'); const before = ta.value.slice(0, ta.selectionStart);
        const at = /(^|\s)@([^\s@]*)$/.exec(before); const sl = /^\/(\S*)$/.exec(before);
        if (sl) { const q = '/' + sl[1]; const items = CMDS.filter((c) => c[0].startsWith(q)).map((c) => ({ t: 'cmd', v: c[0], sub: c[1] })); this.menu = items.length ? { kind: 'cmd', auto: true, items: items, sel: 0 } : null; }
        else if (at) {
          const q = at[2].toLowerCase(); const fs = OrrSessions.files(this.sid).map((f) => f.path);
          const items = fs.concat(['README.md', 'package.json']).filter((p, i, arr) => arr.indexOf(p) === i && p.toLowerCase().indexOf(q) >= 0).slice(0, 8).map((p) => ({ t: 'file', v: p, sub: fs.indexOf(p) >= 0 ? 'changed' : '' }));
          this.menu = items.length ? { kind: 'file', auto: true, items: items, sel: 0, q: at[2] } : null;
        } else if (this.menu && this.menu.auto) this.menu = null;
        this.drawPop();
      }
      openMenu(kind) {
        const a = OrrSessions.agent(this.sid); const items = [];
        if (kind === 'harness') Object.keys(OrrSessions.HARNESS).forEach((h) => items.push({ t: 'harness', v: h }));
        else {
          const H = OrrSessions.HARNESS[a.prov];
          OrrSessions.PROVIDERS.forEach((p) => p.models.forEach((m) => items.push({ t: 'model', v: m[0], prov: p.id, ok: H.provs.indexOf(p.id) >= 0, sub: m[1] })));
        }
        const sel = Math.max(0, items.findIndex((x) => (kind === 'harness' ? x.v === a.prov : x.v === a.model)));
        this.menu = { kind: kind, items: items.filter((x) => x.ok !== false), all: items, sel: 0, auto: false };
        this.menu.sel = Math.max(0, this.menu.items.findIndex((x) => x === items[sel]));
        this.drawPop(); this.paintBar(); this.$('.ta').focus();
      }
      drawPop() {
        const pop = this.$('.pop'); const m = this.menu;
        if (!m) { pop.hidden = true; pop.innerHTML = ''; return; }
        const a = OrrSessions.agent(this.sid); let h = ''; let i = 0;
        const row = (x, inner, extra) => '<button class="mi" role="option" data-i="' + (i++) + '" aria-selected="' + (m.items[m.sel] === x) + '"' + (extra || '') + '>' + inner + '</button>';
        if (m.kind === 'cmd') h = '<div class="gh">Commands</div>' + m.items.map((x) => row(x, '<span class="k">' + esc(x.v) + '</span><span class="sub">' + esc(x.sub) + '</span>')).join('');
        if (m.kind === 'file') h = '<div class="gh">Files<span>Tab adds</span></div>' + m.items.map((x) => row(x, ICO('file', 'xs') + '<span class="k">' + esc(x.v) + '</span><span class="sub">' + esc(x.sub) + '</span>')).join('');
        if (m.kind === 'harness') h = '<div class="gh">Harness<span>the loop that runs the agent</span></div>' + m.items.map((x) => { const H = OrrSessions.HARNESS[x.v]; return row(x, '<span class="ck">' + (a.prov === x.v ? '✓' : '') + '</span>' + harnessChip(H) + esc(H.name) + '<span class="sub">' + esc(H.provs.join(' · ')) + '</span>'); }).join('');
        if (m.kind === 'model') {
          const H = OrrSessions.HARNESS[a.prov];
          OrrSessions.PROVIDERS.forEach((p) => {
            const ok = H.provs.indexOf(p.id) >= 0; const rows = m.items.filter((x) => x.prov === p.id);
            h += '<div class="gh">' + esc(p.name) + '<span>' + esc(ok ? p.auth : 'not with ' + H.name) + '</span></div>';
            if (!ok) h += '<button class="mi" disabled><span class="ck"></span><span class="k">' + esc(p.models.map((x) => x[0]).join(' · ')) + '</span></button>';
            rows.forEach((x) => { h += row(x, '<span class="ck">' + (a.model === x.v ? '✓' : '') + '</span><span class="k">' + esc(x.v) + '</span><span class="sub">' + esc(x.sub) + '</span>'); });
          });
          h += '<div class="hr"></div><div class="gh">Effort</div><div class="seg">' + ['low', 'medium', 'high'].map((e) => '<button data-effort="' + e + '" aria-pressed="' + (a.effort === e) + '">' + e + '</button>').join('') + '</div>';
        }
        pop.innerHTML = h; pop.hidden = false;
        const cur = pop.querySelector('[aria-selected="true"]'); if (cur) cur.scrollIntoView({ block: 'nearest' });
      }
      onPop(e) {
        const ef = e.target.closest('[data-effort]');
        if (ef) { const a = OrrSessions.agent(this.sid); a.effort = ef.dataset.effort; OrrSessions.push(this.sid, { k: 'event', text: 'effort → ' + a.effort + ' · from the next turn' }); this.drawPop(); return; }
        const b = e.target.closest('.mi[data-i]'); if (!b || !this.menu) return;
        this.choose(this.menu.items[+b.dataset.i]);
      }
      choose(x) {
        const ta = this.$('.ta'); const id = this.sid; const a = OrrSessions.agent(id);
        if (x.t === 'cmd') { ta.value = x.v; this.closePop(); this.submit(); return; }
        if (x.t === 'file') { const pos = ta.selectionStart; const before = ta.value.slice(0, pos).replace(/@[^\s@]*$/, '@' + x.v + ' '); ta.value = before + ta.value.slice(pos); ta.setSelectionRange(before.length, before.length); this.closePop(); this.grow(); this.paintBar(); ta.focus(); return; }
        if (x.t === 'harness') { const H = OrrSessions.HARNESS[x.v]; const keep = H.provs.indexOf(OrrSessions.provOf(a.model)) >= 0; const p = OrrSessions.PROVIDERS.find((q) => q.id === H.provs[0]); const def0 = p.models.find((m) => /default/.test(m[1])) || p.models[0]; if (x.v !== a.prov) OrrSessions.setModel(id, x.v, keep ? a.model : def0[0]); this.openMenu('model'); return; }
        if (x.t === 'model') { if (x.v !== a.model) OrrSessions.setModel(id, a.prov, x.v); this.closePop(); ta.focus(); }
      }
      closePop() { this.menu = null; this.drawPop(); this.paintBar(); }
    });
  }
});
