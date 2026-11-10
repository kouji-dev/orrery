// <ds-diff> — a unified or split diff with folded context and change jumps.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'), X = ds.use('ds-syntax'); if (K && X && !done) { done = true; ds.untracked(() => define(K, X)); } });
  function define({ Element, styles, esc, emit, parseJSON, svgIcon }, OrrSyntax) {
    /* ═══ ds-diff ═══
       lines='[{"t":"hunk","text":"@@ -1,4 +1,5 @@"},{"t":"ctx","a":1,"b":1,"text":"…"},{"t":"del","a":2,"text":"…"},{"t":"add","b":2,"text":"…"}]'
       or a slotted <pre> holding unified diff text.  mode="unified|split"  whole (no folding)  file="path"
       Keys (focus inside): n / j next change · p / k previous change · Enter on a fold expands it. Click a line → ds-select {line}. */
    function parseUnified(txt) {
      const out = []; let a = 0, b = 0, file = '';
      txt.replace(/\r/g, '').split('\n').forEach((l) => {
        if (l.startsWith('+++ ')) { file = l.slice(4).replace(/^b\//, ''); return; }
        if (l.startsWith('--- ') || l.startsWith('diff ') || l.startsWith('index ')) return;
        const m = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(l);
        if (m) { a = +m[1]; b = +m[2]; out.push({ t: 'hunk', text: l }); return; }
        if (l.startsWith('+')) out.push({ t: 'add', b: b++, text: l.slice(1) });
        else if (l.startsWith('-')) out.push({ t: 'del', a: a++, text: l.slice(1) });
        else if (l.startsWith('\\')) return;
        else if (out.length || l) out.push({ t: 'ctx', a: a++, b: b++, text: l.startsWith(' ') ? l.slice(1) : l });
      });
      while (out.length && out[out.length - 1].t === 'ctx' && !out[out.length - 1].text) out.pop();
      return { lines: out, file };
    }
    ds.define('ds-diff', class extends Element {
      static attributes = ['lines', 'mode', 'whole', 'file', 'context', 'lang', 'nonum'];
      static watchChildren = true;
      static styles = [...styles, ds.css('../design-system/components/diff.css')];
      constructor() { super(); this._open = new Set(); this._cur = -1; }
      data() {
        if (this.has('lines')) return { lines: parseJSON(this.a('lines'), []), file: this.a('file') };
        const pre = this.querySelector('pre');
        const p = parseUnified(pre ? pre.textContent : this.textContent);
        return { lines: p.lines, file: this.a('file') || p.file };
      }
      blocks(lines) {
        // fold long ctx runs unless `whole`
        const ctxN = parseInt(this.a('context', '3'), 10);
        if (this.has('whole')) return lines.map((l, i) => ({ l, i }));
        const out = []; let i = 0;
        while (i < lines.length) {
          if (lines[i].t !== 'ctx') { out.push({ l: lines[i], i }); i++; continue; }
          let j = i; while (j < lines.length && lines[j].t === 'ctx') j++;
          const run = j - i, startEdge = i === 0 || lines[i - 1].t === 'hunk', endEdge = j === lines.length;
          const keepHead = startEdge ? 0 : ctxN, keepTail = endEdge ? 0 : ctxN;
          if (run > keepHead + keepTail + 2 && !this._open.has(i)) {
            for (let k = i; k < i + keepHead; k++) out.push({ l: lines[k], i: k });
            out.push({ fold: i, n: run - keepHead - keepTail });
            for (let k = j - keepTail; k < j; k++) out.push({ l: lines[k], i: k });
          } else for (let k = i; k < j; k++) out.push({ l: lines[k], i: k });
          i = j;
        }
        return out;
      }
      render() {
        const { lines, file } = this.data();
        this._lines = lines;
        const lg = OrrSyntax.lang(this.a('lang') || file);
        const T = (t) => lg ? OrrSyntax.lineHtml(OrrSyntax.tokenize(t, lg)[0] || []) : esc(t);
        const split = this.a('mode') === 'split';
        const nonum = !split && this.has('nonum');
        const sign = { add: '+', del: '−', ctx: ' ', hunk: '' };
        const cur = this._cur;
        let body = '';
        const fold = (b) => '<button type="button" class="o-diff__fold" data-fold="' + b.fold + '">' + svgIcon('chevron-down', 'xs') + ' ' + b.n + ' unchanged lines</button>';
        const blocks = this.blocks(lines);
        if (!split) {
          body = blocks.map((b) => {
            if (b.fold != null) return fold(b);
            const l = b.l;
            if (l.t === 'hunk') return '<div class="o-diff__line o-diff__line--hunk" data-i="' + b.i + '">' + (nonum ? '' : '<span class="o-diff__num"></span><span class="o-diff__num"></span>') + '<span class="o-diff__sign"></span><span class="o-diff__text">' + esc(l.text) + '</span></div>';
            return '<div class="o-diff__line o-diff__line--' + l.t + '" data-i="' + b.i + '"' + (b.i === cur ? ' data-current="1"' : '') + '>' + (nonum ? '' : '<span class="o-diff__num">' + (l.a != null && l.t !== 'add' ? l.a : '') + '</span><span class="o-diff__num">' + (l.b != null && l.t !== 'del' ? l.b : '') + '</span>') + '<span class="o-diff__sign">' + sign[l.t] + '</span><span class="o-diff__text">' + T(l.text) + '</span></div>';
          }).join('');
        } else {
          let k = 0;
          while (k < blocks.length) {
            const b = blocks[k];
            if (b.fold != null) { body += fold(b); k++; continue; }
            if (b.l.t === 'hunk') { body += '<div class="o-diff__line o-diff__line--hunk" style="grid-template-columns:1fr"><span class="o-diff__text" style="padding-left:12px">' + esc(b.l.text) + '</span></div>'; k++; continue; }
            if (b.l.t === 'ctx') {
              const l = b.l;
              body += '<div class="o-diff__line o-diff__line--ctx" data-i="' + b.i + '"><span class="o-diff__num">' + l.a + '</span><span class="o-diff__sign"></span><span class="o-diff__text">' + T(l.text) + '</span><span class="o-diff__num">' + l.b + '</span><span class="o-diff__sign"></span><span class="o-diff__text">' + T(l.text) + '</span></div>';
              k++; continue;
            }
            const dels = [], adds = [];
            while (k < blocks.length && blocks[k].l && blocks[k].l.t === 'del') dels.push(blocks[k++]);
            while (k < blocks.length && blocks[k].l && blocks[k].l.t === 'add') adds.push(blocks[k++]);
            for (let r = 0; r < Math.max(dels.length, adds.length); r++) {
              const d = dels[r], a = adds[r];
              const idx = (d || a).i;
              const side = (x, t) => x ? '<span class="o-diff__num o-diff__cell--' + t + '">' + (t === 'del' ? x.l.a : x.l.b) + '</span><span class="o-diff__sign o-diff__cell--' + t + '">' + sign[t] + '</span><span class="o-diff__text o-diff__cell--' + t + '">' + T(x.l.text) + '</span>'
                : '<span class="o-diff__num o-diff__cell--empty"></span><span class="o-diff__sign o-diff__cell--empty"></span><span class="o-diff__text o-diff__cell--empty"></span>';
              body += '<div class="o-diff__line" data-i="' + idx + '"' + ((d && d.i === cur) || (a && a.i === cur) ? ' data-current="1"' : '') + '>' + side(d, 'del') + side(a, 'add') + '</div>';
            }
          }
        }
        const hadFocus = this.shadowRoot.activeElement && this.shadowRoot.activeElement.classList.contains('o-diff');
        const nAdd = lines.filter((l) => l.t === 'add').length, nDel = lines.filter((l) => l.t === 'del').length;
        this.html('<slot></slot><div class="o-diff' + (split ? ' o-diff--split' : '') + (nonum ? ' o-diff--nonum' : '') + (lg ? ' o-diff--syn' : '') + '" tabindex="0" role="region" aria-label="' + esc('Diff ' + (file || '')) + '">' +
          (file ? '<div class="o-diff__file">' + svgIcon('file', 'sm') + '<span style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis">' + esc(file) + '</span><span class="o-tree__add">+' + nAdd + '</span><span class="o-tree__del">−' + nDel + '</span></div>' : '') +
          (lines.length ? body : '<div class="o-diff__fold" style="cursor:default">No changes</div>') + '</div>');
        const box = this.$('.o-diff');
        box.addEventListener('click', (e) => {
          const f = e.target.closest('[data-fold]');
          if (f) { this._open.add(+f.dataset.fold); this.render(); this.$('.o-diff').focus(); return; }
          const row = e.target.closest('.o-diff__line[data-i]');
          if (row) { const l = this._lines[+row.dataset.i]; emit(this, 'ds-select', { line: l, index: +row.dataset.i, value: l && (l.b != null ? l.b : l.a) }); }
        });
        box.addEventListener('keydown', (e) => this.key(e));
        if (hadFocus) box.focus();
      }
      key(e) {
        if (e.ctrlKey || e.metaKey || e.altKey) return;
        const k = e.key;
        if (k === 'Enter') { const f = this.shadowRoot.activeElement; if (f && f.dataset && f.dataset.fold != null) { e.preventDefault(); f.click(); } return; }
        const next = k === 'n' || k === 'j', prev = k === 'p' || k === 'k';
        if (!next && !prev) return;
        e.preventDefault();
        const starts = [];
        this._lines.forEach((l, i) => { if ((l.t === 'add' || l.t === 'del') && !(i > 0 && (this._lines[i - 1].t === 'add' || this._lines[i - 1].t === 'del'))) starts.push(i); });
        if (!starts.length) return;
        let target;
        if (next) target = starts.find((s) => s > this._cur); else target = [...starts].reverse().find((s) => s < this._cur);
        if (target == null) target = next ? starts[0] : starts[starts.length - 1];
        this._cur = target;
        this.render(); this.$('.o-diff').focus();
        const el = this.$('[data-current="1"]'); if (el) el.scrollIntoView({ block: 'center' });
        emit(this, 'ds-change', { value: target });
      }
    });
  }
});
