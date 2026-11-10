// <ds-filetree> — a file tree or the changes list, with keyboard navigation.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, parseJSON, svgIcon }) {
    /* ═══ ds-filetree ═══
       files='[{"path":"src/a.ts","status":"M","add":3,"del":1}]'  selected="src/a.ts"  flat
       mode="tree|flat" = the ADE changes list (diff-file-list): header "<heading> . N", totals, Tree|Flat pills
       (ds-change {mode}), state badges, folder aggregates, inline dir in flat rows. Without `mode`: the quiet tree.
       Keys (focus inside the tree): ↑ ↓ move · ← collapse / parent · → expand · Enter/Space open · Home/End. */
    ds.define('ds-filetree', class extends Element {
      static attributes = ['files', 'selected', 'flat', 'label', 'mode', 'heading', 'nohead'];
      static styles = [...styles, ds.css('../design-system/components/filetree.css')];
      constructor() { super(); this._collapsed = new Set(); this._focus = null; }
      rows() {
        const files = parseJSON(this.a('files'), []);
        if (this.has('flat') || this.a('mode') === 'flat') return files.map((f) => ({ kind: 'file', path: f.path, name: f.path, depth: 0, f }));
        const root = { dirs: new Map(), files: [] };
        files.forEach((f) => {
          const parts = String(f.path).split('/'); let node = root;
          parts.slice(0, -1).forEach((p, i) => {
            if (!node.dirs.has(p)) node.dirs.set(p, { name: p, path: parts.slice(0, i + 1).join('/'), dirs: new Map(), files: [] });
            node = node.dirs.get(p);
          });
          node.files.push({ name: parts[parts.length - 1], f });
        });
        const out = [];
        const walk = (node, depth) => {
          Array.from(node.dirs.values()).sort((a, b) => a.name.localeCompare(b.name)).forEach((d) => {
            // collapse single-child chains: a/b/c
            let dd = d, name = d.name;
            while (dd.files.length === 0 && dd.dirs.size === 1) { dd = dd.dirs.values().next().value; name += '/' + dd.name; }
            const all = []; (function col(n) { all.push(...n.files.map((x) => x.f)); n.dirs.forEach(col); })(dd);
            const sts = new Set(all.map((x) => (x.status == null ? 'M' : x.status)));
            out.push({ kind: 'dir', path: dd.path, name, depth, add: all.reduce((t, x) => t + (+x.add || 0), 0), del: all.reduce((t, x) => t + (+x.del || 0), 0), state: sts.size === 1 ? [...sts][0] : '' });
            if (!this._collapsed.has(dd.path)) walk(dd, depth + 1);
          });
          node.files.sort((a, b) => a.name.localeCompare(b.name)).forEach((x) => out.push({ kind: 'file', path: x.f.path, name: x.name, depth, f: x.f }));
        };
        walk(root, 0);
        return out;
      }
      render() {
        const rows = this.rows(); this._rows = rows;
        const sel = this.a('selected');
        if (this._focus == null || !rows.some((r) => r.path === this._focus)) this._focus = sel || (rows[0] && rows[0].path);
        if (this.has('mode')) return this.renderChanges(rows, sel);
        if (!rows.length) { this.html('<div class="o-tree"><div class="o-tree__empty"><slot name="empty">No changed files</slot></div></div>'); return; }
        const h = rows.map((r) => {
          const isDir = r.kind === 'dir', f = r.f || {};
          const st = f.status || '';
          return '<div class="o-tree__row' + (isDir ? ' o-tree__dir' : '') + '" role="treeitem" data-path="' + esc(r.path) + '" style="--indent:' + r.depth + '"' +
            (isDir ? ' aria-expanded="' + !this._collapsed.has(r.path) + '"' : ' aria-selected="' + (r.path === sel) + '" data-status="' + esc(st) + '"') +
            (r.path === this._focus ? ' data-focus' : '') + ' aria-level="' + (r.depth + 1) + '">' +
            (isDir ? svgIcon('chevron-down', 'xs', 'o-tree__chev') + svgIcon('folder', 'sm', 'o-tree__ico') : '<span style="width:12px;flex-shrink:0"></span>' + svgIcon('file', 'sm', 'o-tree__ico')) +
            '<span class="o-tree__name" title="' + esc(r.path) + '">' + esc(f.from ? f.from + ' → ' + r.name : r.name) + '</span>' +
            (isDir ? '' : (f.add != null ? '<span class="o-tree__add">+' + esc(f.add) + '</span>' : '') + (f.del != null ? '<span class="o-tree__del">−' + esc(f.del) + '</span>' : '') +
              '<span class="o-tree__status" data-status="' + esc(st) + '">' + esc(st) + '</span>') + '</div>';
        }).join('');
        const hadFocus = this.shadowRoot.activeElement && this.shadowRoot.activeElement.classList.contains('o-tree');
        this.html('<div class="o-tree" data-tree role="tree" tabindex="0" aria-label="' + esc(this.a('label', 'Changed files')) + '">' + h + '</div>');
        const tree = this.$('.o-tree');
        tree.addEventListener('click', (e) => {
          const row = e.target.closest('.o-tree__row'); if (!row) return;
          this._focus = row.dataset.path;
          this.activate(row.dataset.path, true);
        });
        tree.addEventListener('keydown', (e) => this.key(e));
        if (hadFocus) tree.focus();
      }
      renderChanges(rows, sel) {
        const files = parseJSON(this.a('files'), []);
        const flat = this.a('mode') === 'flat';
        const addDel = (a, d) => '<span class="o-addel">' + (a > 0 ? '<span class="o-addel__add">+' + a + '</span>' : '') + (d > 0 ? '<span class="o-addel__del">−' + d + '</span>' : '') + '</span>';
        const badge = (st) => st ? '<span class="o-state" data-state="' + esc(st) + '" title="' + esc({ A: 'Added', M: 'Modified', D: 'Deleted', R: 'Renamed' }[st] || st) + '">' + esc(st) + '</span>' : '';
        const totA = files.reduce((t, f) => t + (+f.add || 0), 0), totD = files.reduce((t, f) => t + (+f.del || 0), 0);
        const body = !files.length ? '<div class="o-changes__empty"><slot name="empty">No changes</slot></div>' : rows.map((r) => {
          const f = r.f || {};
          const common = ' data-path="' + esc(r.path) + '"' + (r.path === this._focus ? ' data-focus' : '');
          if (r.kind === 'dir') {
            const open = !this._collapsed.has(r.path);
            return '<div class="o-changes__row o-changes__row--dir' + (r.state === 'D' ? ' o-changes__row--gone' : '') + '" role="treeitem" aria-expanded="' + open + '" aria-level="' + (r.depth + 1) + '"' + common + ' style="padding-left:' + (8 + r.depth * 13) + 'px">' +
              svgIcon(open ? 'chevron-down' : 'chevron-right', 'sm', 'o-changes__ico') + svgIcon(open ? 'folder-open' : 'folder', 'sm', 'o-changes__ico') +
              '<span class="o-changes__dname">' + esc(r.name) + '</span>' + badge(r.state) + '<span class="o-changes__counts">' + addDel(r.add, r.del) + '</span></div>';
          }
          const st = f.status == null ? 'M' : f.status;  // "" = unchanged: a file listed for browsing
          const slash = String(f.path).lastIndexOf('/');
          const name = flat ? String(f.path).slice(slash + 1) : r.name, dir = slash > 0 ? String(f.path).slice(0, slash) : '';
          return '<div class="o-changes__row' + (st ? '' : ' o-changes__row--clean') + '" role="treeitem" aria-selected="' + (r.path === sel) + '" aria-level="' + (r.depth + 1) + '"' + common + (flat ? '' : ' style="padding-left:' + (12 + r.depth * 13) + 'px"') + '>' +
            (st ? badge(st) : '<span class="o-state o-state--none" aria-hidden="true"></span>') + '<span class="o-changes__name" title="' + esc(f.path) + '">' + esc(name) + '</span>' +
            (flat ? (st === 'R' && f.from ? '<span class="o-changes__dir o-changes__dir--from">← ' + esc(f.from) + '</span>' : dir ? '<span class="o-changes__dir">' + esc(dir) + '</span>' : '') : '') +
            '<span class="o-changes__counts">' + addDel(+f.add || 0, +f.del || 0) + '</span></div>';
        }).join('');
        const hadFocus = this.shadowRoot.activeElement && this.shadowRoot.activeElement.hasAttribute('data-tree');
        this.html('<div class="o-changes">' + (this.has('nohead') ? '' : '<div class="o-changes__head"><span class="o-changes__title">' + esc(this.a('heading', 'Changed')) + ' · ' + files.length + '</span>' + addDel(totA, totD) +
          '<div class="o-seg o-seg--xs" role="tablist" aria-label="File list layout" style="margin-left:auto">' +
          '<button type="button" class="o-seg__opt" role="tab" data-mode="tree" title="Tree view" aria-label="Tree view" aria-selected="' + !flat + '">' + svgIcon('git-branch', 'sm') + '</button>' +
          '<button type="button" class="o-seg__opt" role="tab" data-mode="flat" title="Flat view" aria-label="Flat view" aria-selected="' + flat + '">' + svgIcon('menu', 'sm') + '</button></div></div>') +
          '<div class="o-changes__list" data-tree role="tree" tabindex="0" aria-label="' + esc(this.a('label', 'Changed files')) + '">' + body + '</div></div>');
        this.$$('[data-mode]').forEach((b) => b.addEventListener('click', () => {
          const m = b.dataset.mode; if (m === this.a('mode')) return;
          if (emit(this, 'ds-change', { mode: m, value: m })) this.setAttribute('mode', m);
        }));
        const list = this.$('[data-tree]');
        list.addEventListener('click', (e) => { const row = e.target.closest('[data-path]'); if (!row) return; this._focus = row.dataset.path; this.activate(row.dataset.path, true); });
        list.addEventListener('keydown', (e) => this.key(e));
        if (hadFocus) list.focus();
      }
      focusList() { const t = this.$('[data-tree]'); if (t) t.focus(); }
      activate(path, viaClick) {
        const r = this._rows.find((x) => x.path === path); if (!r) return;
        if (r.kind === 'dir') { this._collapsed.has(path) ? this._collapsed.delete(path) : this._collapsed.add(path); this.render(); this.focusList(); return; }
        if (emit(this, 'ds-select', { path, value: path })) this.setAttribute('selected', path);
        if (viaClick) this.focusList();
      }
      key(e) {
        const rows = this._rows; let i = rows.findIndex((r) => r.path === this._focus); const r = rows[i];
        const go = (j) => { if (j < 0 || j >= rows.length) return; this._focus = rows[j].path; this.render(); this.focusList(); const el = this.$('[data-focus]'); if (el) el.scrollIntoView({ block: 'nearest' }); };
        switch (e.key) {
          case 'ArrowDown': e.preventDefault(); go(i + 1); break;
          case 'ArrowUp': e.preventDefault(); go(i - 1); break;
          case 'Home': e.preventDefault(); go(0); break;
          case 'End': e.preventDefault(); go(rows.length - 1); break;
          case 'ArrowRight': e.preventDefault(); if (r && r.kind === 'dir' && this._collapsed.has(r.path)) this.activate(r.path); else go(i + 1); break;
          case 'ArrowLeft': e.preventDefault();
            if (r && r.kind === 'dir' && !this._collapsed.has(r.path)) this.activate(r.path);
            else { for (let j = i - 1; j >= 0; j--) if (rows[j].kind === 'dir' && rows[j].depth < r.depth) { go(j); break; } }
            break;
          case 'Enter': case ' ': e.preventDefault(); if (r) this.activate(r.path); break;
        }
      }
    });
  }
});
