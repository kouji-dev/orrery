// <genui-tui-frame cols="120" session="fix-ci" left="" mono="" caption="…" tab="pr-board" ltab="tickets" focus="band"
// band-open=""> — one TUI frame, drawn by the design
// sheet's renderer (window.TUI from ../harness/shared/tui-sheet.js + tui-sheet-next.js; the mod pieces are TUI.MODS,
// comp-mods.js) from the genui store. The rows go in light DOM, so the page's cell CSS (.t …) draws them; the shadow
// root holds only the figure. Tabs open a mod (g.openTab; with tab / ltab set, only in this frame), consent options
// record the answer (g.answer), [Review] counts a review (g.review). focus: pane.right | pane.left | band | footer |
// after.tool | after.message | consent | session, drawn with accent corners and "◆ <mod> · <place>" (TUI.MODS.ring).
(self.DS = self.DS || []).push(function (ds) {
  const has = () => !!(self.TUI && self.TUI.MODS);
  const ready = ds.signal(has()); // on the canvas the sheet may load after this file
  if (!ready.peek()) { const t = setInterval(() => { if (has()) { clearInterval(t); ready.value = true; } }, 50); }

  // Box drawing and blocks are drawn, not typed, as design/tools/harness/bake.mjs does for the H1 boards.
  const BX = { '─': 'h', '━': 'h hv', '┄': 'h ds', '│': 'v', '┃': 'v hv', '┆': 'v ds', '┤': 'vl', '╭': 'tl rd', '╮': 'tr rd',
    '╰': 'bl rd', '╯': 'br rd', '┌': 'tl', '┐': 'tr', '└': 'bl', '┘': 'br', '┏': 'tl hv', '┓': 'tr hv', '┗': 'bl hv', '┛': 'br hv' };
  const TILE = new Set([...'─━┄']);
  const run = (r) => {
    const c = r[0], n = [...r].length;
    if (BX[c]) return TILE.has(c) ? `<i class="bx ${BX[c]}" style="width:${n * 8}px">${r}</i>` : `<i class="bx ${BX[c]}">${c}</i>`.repeat(n);
    return `<i class="g">${c}</i>`.repeat(n);
  };
  const cells = (h) => h.replace(/>([^<]+)</g, (_, t) => '>' + t.replace(/([─-▟])\1*/g, run) + '<');

  const TOOL = { read: 'Read', bash: 'Bash', edit: 'Edit' };
  const STEP = { done: ['✓', 'ok'], run: ['●', 'lv'], queued: ['○', 'dd'] };
  const PLAN = { done: ['✓', 'ok'], run: ['●', 'lv'], todo: ['○', 'dd'] };

  function thread(g, s, w, M, F) {
    const T = self.TUI, X = T.MODS, out = [];
    const at = (a, ww) => X.attached(a.mod, a.text, ww, { M, tone: a.tone }); // a mod's line, ringed when its place is in focus
    const att = (a, place) => (F === place ? X.ring(at(a, w), w, a.mod + ' · ' + place) : at(a, w));
    g.threads[s.id].forEach((it) => {
      const mark = it.external ? X.ext(s.agent, s.via) : [];
      if (it.kind === 'user') out.push(...T.user(it.text + (it.sentBy ? ' · sent by ' + it.sentBy : ''), w), []);
      else if (it.kind === 'text' && !it.stream) out.push(...T.para([['● ', 'i'], ...mark], it.text, w), ...(it.attach ? att(it.attach, 'after.message') : []), []);
      else if (it.kind === 'text') {
        const n = g.streamed.value, done = n >= it.text.length;
        out.push(...T.prose(it.text.slice(0, n), w, { caret: !done }),
          ...att(done && it.attach ? it.attach : { mod: 'Turn cost', text: 'waits for the answer to end' }, 'after.message'), []);
      } else if (it.kind === 'tool') {
        const name = TOOL[it.tool] || it.tool, args = it.title.startsWith(name + ' ') ? it.title.slice(name.length + 1) : it.title;
        const own = it.external ? [...mark, ['its own tool', 'd'], [' · ', 'dd']] : [];
        out.push(...T.tool(name, args, w, M), ...T.para([['  ⎿ ', 'dd'], ...own], it.detail, w, 'd'));
        (it.diff || []).forEach((d) => out.push([T.sp(4), [d, d[0] === '+' ? 'addb' : 'delb']]));
        if (it.attach) out.push(...att(it.attach, 'after.tool'));
        out.push([]);
      } else if (it.kind === 'consent') {
        const c = X.consent(it, w, M, { answer: g.consents.value[it.id], tag: 'opt-' + it.id + '-' });
        out.push(...(F === 'consent' ? X.ring(c, w, it.who + ' · consent') : c), []);
      }
      else if (it.kind === 'plan') {
        out.push([['● ', 'i'], ...mark, ['plan', 'd']]);
        it.items.forEach((p) => out.push([['  ' + PLAN[p.state][0] + ' ', PLAN[p.state][1]], [p.text, p.state === 'todo' ? 'd' : 'i']]));
        out.push([]);
      } else if (it.kind === 'note') {
        const del = it.tone === 'del';
        out.push(...T.para([T.g(M, del ? '✗' : '·', del ? 'refused' : 'note', del ? 'er' : 'd'), T.sp(1)], it.text, w, 'd'), []);
      }
    });
    return F === 'session' ? X.ring(out, w, s.agent + ' · session') : out;
  }

  // A pane's body: the selected mod's feed, as its surface would bind it (TUI.MODS bodies).
  function body(g, id, w, M) {
    const X = self.TUI.MODS;
    if (id === 'pr-board') return X.prBoard(g.prs.value, w, M, { reviewed: g.reviewed.value, tag: 'rev-' });
    if (id === 'standup') return X.standup(g.standupToday.value, g.standups.value.filter((x) => x.day !== g.standupToday.value.day), w);
    if (id === 'tickets') return X.tickets(g.tickets.value, w, M);
    if (id === 'scratch') return X.scratch(g.scratch.value, w);
    return [];
  }

  function pane(g, side, w, M, cur0, F) {
    const X = self.TUI.MODS, mods = g.mods.filter((m) => m.place === 'pane.' + side);
    const m = mods.find((x) => x.id === cur0) || mods[0], cur = m.id, at = g.feedAt.value[cur];
    const from = at != null ? g.ago(at) : m.source.split(' · ')[0], on = F === 'pane.' + side;
    const rows = (iw) => [...X.tabs(mods, cur, iw, { tag: 'tab-' + side + '-' }), [[cur, 'd'], [' · ', 'dd'], [from, 'd']], [], ...body(g, cur, iw, M)];
    return { w, focus: on, rows: on ? (iw) => X.ring(rows(iw), iw, m.title + ' · pane.' + side) : rows };
  }

  function release(g, w) {
    const r = g.release.value, i = r.steps.findIndex((s) => s.state === 'run'), seg = (s) => [[STEP[s.state][0] + ' ', STEP[s.state][1]], [s.name + (s.state === 'run' ? ' ' + s.pct + '%' : ''), s.state === 'queued' ? 'd' : 'i']];
    const done = r.steps.filter((s) => s.state === 'done').length;
    if (w < 40) return [...(i >= 0 ? seg(r.steps[i]) : []), [' · ' + done + '/' + r.steps.length, 'd']];
    return [[r.tag, 'b'], ...r.steps.flatMap((s) => [self.TUI.sp(2), ...seg(s)])];
  }

  class Frame extends ds.Base {
    static styles = [ds.css('shared/components/tui-frame.css')];
    static attributes = ['cols', 'session', 'left', 'mono', 'caption', 'tab', 'ltab', 'focus', 'band-open'];

    render() {
      const g = ds.use('genui');
      this._html = '';
      const loc = (this._loc ||= ds.signal({})).value; // tabs clicked in a frame that sets tab / ltab
      if (!ready.value || !g) return ds.html``;
      const T = self.TUI, X = T.MODS, W = Number(this.attr('cols') || 120), M = this.flag('mono') ? 1 : 0;
      const s = g.sessions.find((x) => x.id === (this.attr('session') || 'fix-ci'));
      const F = this.attr('focus') || '', open = this.flag('band-open');
      const tab = (side, a) => loc[side] || this.attr(a) || g.paneTab.value[side];
      const shut = !this.attr('tab') && !g.rightOpen.value; // pane.right hidden (ctrl+p, not built)
      const folded = W < 60, left = !folded && (this.flag('left') || !!this.attr('ltab')), R = folded || shut ? 0 : W < 100 ? 20 : left ? 26 : 30;
      const asking = g.threads[s.id].find((it) => it.kind === 'consent' && !g.consents.value[it.id]);
      const c = g.ci.value, hidden = g.mods.filter((m) => m.place === 'pane.right' || ((this.flag('left') || this.attr('ltab')) && m.place === 'pane.left')).length;
      const foot = (f) => (F === 'footer' ? X.ring([...X.runs(g.ciRuns, W, M), ...f], W, 'CI · footer') : f);
      const lines = X.frame(W, M, {
        thread: (w) => thread(g, s, w, M, F),
        band: (w) => {
          const rows = [...X.band([{ owner: 'release-watch', life: 'config', body: (iw) => release(g, iw) }], w), ...(open ? X.steps(g.release.value.steps, w, M) : [])];
          return F === 'band' ? X.ring(rows, w, 'Release watch · band') : rows;
        },
        input: (w) => T.r('input', { focus: 0, ...(asking ? { dis: 1, ph: 'answer the prompt above to continue' } : w < 60 ? { ph: 'Ask anything · / commands' } : {}) }, w, M).slice(0, -1),
        left: left ? pane(g, 'left', 26, M, tab('left', 'ltab'), F) : null,
        right: R ? pane(g, 'right', R, M, tab('right', 'tab'), F) : null,
        foot: foot(X.footer(W, M, {
          hint: asking ? `1-${asking.options.length} choose|esc refuse|ctrl+p panes` : '? keys|/ commands|ctrl+p panes',
          tok: s.external && s.cost.startsWith('$') ? s.cost + ' · reported' : s.cost,
          model: s.external ? s.agent : s.model,
          seg: [['CI ', 'd'], ...(c.running ? [['● ' + c.running + ' running', 'lv']] : []), ...(c.failed ? [[(c.running ? ' ' : '') + '✗ ' + c.failed + ' failed', 'er']] : [])],
          fold: folded ? hidden + ' panes ▸ ctrl+p' : shut ? 'pane.right hidden ▸ ctrl+p' : null,
        })),
      });
      this._html = cells(T.html(lines.map((l) => T.pad(l, W)), W, M));
      return ds.html`<figure><figcaption>${this.attr('caption') || `${W} cols · ${M ? 'no colour' : 'colour'}`}</figcaption><div class="term"><slot></slot></div></figure>`;
    }

    rendered() {
      const g = ds.use('genui'), a = document.activeElement, keep = a && this.contains(a) ? a.className : null;
      this.innerHTML = this._html;
      const session = this.attr('session') || 'fix-ci';
      this.querySelectorAll('[class*="tab-"],[class*="opt-"],[class*="rev-"]').forEach((el) => {
        const tab = /\btab-(left|right)-(\S+)/.exec(el.className), opt = /\bopt-(\S+)-(\d+)/.exec(el.className), rev = /\brev-(\d+)/.exec(el.className);
        const go = () => {
          if (tab && this.attr(tab[1] === 'left' ? 'ltab' : 'tab')) this._loc.value = { ...this._loc.peek(), [tab[1]]: tab[2] };
          else if (tab) g.openTab(tab[1], tab[2]);
          else if (rev) g.review(Number(rev[1]));
          else { const it = g.threads[session].find((x) => x.id === opt[1]); g.answer(opt[1], it.options[Number(opt[2])]); }
        };
        el.setAttribute('role', 'button');
        el.tabIndex = 0;
        el.addEventListener('click', go);
        el.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); go(); } });
        if (keep && el.className === keep) el.focus(); // the frame redraws on every feed tick
      });
    }
  }
  ds.define('genui-tui-frame', Frame);
});
