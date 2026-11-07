// <genui-mod mod="pr-board" variant="compact"> — one mod's surface, drawn from its feed and state (decision 0124),
// the same on every page: PR board (http feed; Review → prompt.send), Standup (file feed; Draft → prompt.stage),
// Tickets, Scratchpad (state.append), Release watch, CI, and the two attached lines (Exit code, Turn cost).
(self.DS = self.DS || []).push(function (ds) {
  const sent = ds.signal({}); // PR numbers whose Review was just pressed
  const CI = { pass: ['o-badge--add', '✓'], run: ['o-badge--live', '●'], fail: ['o-badge--del', '✗'] };
  const REVIEW = { approved: 'o-badge--add', 'needs review': 'o-badge--attn', 'changes requested': 'o-badge--del' };
  const STEP = { done: 'done', run: 'running', queued: 'idle' };
  const PRIORITY = { Urgent: 'o-badge--del', High: 'o-badge--attn', Medium: 'o-badge--neutral', Low: 'o-badge--neutral' };
  const FILTERS = [['all', 'All'], ['review', 'Needs review'], ['mine', 'Mine']];

  class Mod extends ds.Base {
    static styles = [ds.css('../system/components.css'), ds.css('shared/components/genui.css')];
    static attributes = ['mod', 'variant'];

    constructor() {
      super();
      this.filter = ds.signal('all');
    }

    'pr-board'(g) {
      const all = g.prs.value;
      const f = this.filter.value;
      const list = all.filter((p) => f === 'all' || (f === 'review' && p.review === 'needs review') || (f === 'mine' && p.author === 'kouji-dev'));
      const compact = this.attr('variant') === 'compact';
      return ds.html`<div class="stats">
          <div><b>${all.length}</b><span>open</span></div>
          <div><b>${all.filter((p) => p.review === 'needs review').length}</b><span>need review</span></div>
          <div><b class="bad">${all.filter((p) => p.ci === 'fail').length}</b><span>CI failing</span></div>
          <div><b>${g.reviewed.value}</b><span>reviewed today</span></div>
        </div>
        <div class="mod-sum"><span class="chips">${FILTERS.map(([id, label]) => ds.html`<button type="button" class="o-chip filter"
          aria-pressed="${f === id ? 'true' : 'false'}" data-f="${id}">${label}</button>`)}</span><span>updated ${g.ago(g.feedAt.value['pr-board'])}</span></div>
        <ul class="mod-rows">${list.map((p) => ds.html`<li class="${p.age === 'now' ? 'fresh' : ''}">
          <span class="o-badge ${CI[p.ci][0]}" title="CI ${p.checks}">${CI[p.ci][1]} ${p.checks}</span>
          <span class="t"><span class="num">#${p.number}</span> ${p.title}</span>
          <span class="sub"><span class="o-badge ${REVIEW[p.review]}">${p.review}</span>${compact ? '' : ds.html` <span class="num">${p.size}</span>`} · ${p.author} · ${p.age}</span>
          <span class="acts">${sent.value[p.number] ? ds.html`<span class="o-badge o-badge--add">sent</span>`
            : ds.html`<button type="button" class="o-btn o-btn--sm rv" data-n="${p.number}">Review</button>`}
            <button type="button" class="o-btn o-btn--ghost o-btn--sm">Open</button></span>
        </li>`)}</ul>`;
    }

    standup(g) {
      const t = g.standupToday.value;
      const part = (title, items, cls) => ds.html`<div class="note-part"><b class="${cls}">${title}</b><ul>${items.map((x) => ds.html`<li>${x}</li>`)}</ul></div>`;
      return ds.html`<div class="mod-sum"><span><b>Today · ${t.day}.md</b></span><span class="o-badge o-badge--attn">draft</span></div>
        <div class="note">${part('Done', t.done, 'ok')}${part('Next', t.next, '')}${part('Blocked', t.blocked, 'bad')}</div>
        <div class="mod-foot"><button type="button" class="o-btn o-btn--sm draft">Draft today's note</button><span>fills the input; you send it</span></div>
        <div class="mod-sum"><span>The last days</span><span>re-read when a file changes</span></div>
        <ul class="mod-rows">${g.standups.value.slice(1).map((n) => ds.html`<li><span class="o-badge o-badge--add">${n.status}</span>
          <span class="t"><span class="num">${n.day}</span> next: ${n.next}</span></li>`)}</ul>`;
    }

    tickets(g) {
      const groups = ['In progress', 'In review', 'Todo'];
      return ds.html`<div class="mod-sum"><span>Assigned to you · ${g.tickets.value.length}</span><span>updated ${g.ago(g.feedAt.value.tickets)}</span></div>
        ${groups.map((state) => ds.html`<div class="group">${state}</div>
          <ul class="mod-rows">${g.tickets.value.filter((t) => t.state === state).map((t) => ds.html`<li>
            <span class="o-badge ${PRIORITY[t.priority]}">${t.priority}</span><span class="t"><span class="num">${t.id}</span> ${t.title}</span></li>`)}</ul>`)}`;
    }

    scratch(g) {
      return ds.html`<div class="mod-sum"><span>Kept in this workspace's state</span><span>${g.scratch.value.length} notes</span></div>
        <ul class="mod-rows">${g.scratch.value.map((t) => ds.html`<li><span class="num">·</span><span class="t">${t}</span></li>`)}</ul>
        <div class="mod-foot"><label class="sr" for="note">Add a note</label><input id="note" class="o-input" placeholder="Add a note, Enter keeps it"></div>`;
    }

    'release-watch'(g) {
      const r = g.release.value;
      return ds.html`<div class="mod-sum"><span><b>${r.tag}</b> · ${r.steps.filter((s) => s.state === 'done').length} of ${r.steps.length}</span>
        <span>updated ${g.ago(g.feedAt.value['release-watch'])}</span></div>
        <ul class="mod-rows">${r.steps.map((s) => ds.html`<li><span class="o-pill o-pill--${STEP[s.state]}">${s.state === 'run' ? `${s.pct}%` : s.state}</span>
          <span class="t">${s.name}</span><span class="sub">${s.time || 'waiting'}</span></li>`)}</ul>`;
    }

    ci(g) {
      const c = g.ci.value;
      return ds.html`<span class="o-badge o-badge--accent">CI</span> <span class="o-badge o-badge--live">● ${c.running} running</span> <span class="o-badge o-badge--del">✗ ${c.failed} failed</span>`;
    }

    'exit-code'() {
      return ds.html`<div class="o-attached"><span class="o-badge o-badge--accent">Exit code</span>exit 0 · 2.1 s · 14 passed</div>`;
    }

    'turn-cost'() {
      return ds.html`<div class="o-attached"><span class="o-badge o-badge--accent">Turn cost</span>this answer · 1.2k tokens · $0.02 · 8 s</div>`;
    }

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const id = this.attr('mod');
      const m = g.mods.find((x) => x.id === id);
      const body = this[id];
      if (!body || typeof body !== 'function') return ds.html``;
      if (['ci', 'exit-code', 'turn-cost'].includes(id)) return body.call(this, g);
      return ds.html`<div class="mod">${body.call(this, g)}<div class="src" title="Where its data comes from">${m ? m.source : ''}</div></div>`;
    }

    rendered() {
      const g = ds.use('genui');
      if (!g) return;
      this.shadowRoot.querySelectorAll('.rv').forEach((b) => b.addEventListener('click', () => {
        const n = Number(b.dataset.n);
        g.review(n);
        sent.value = { ...sent.value, [n]: true };
      }));
      this.shadowRoot.querySelectorAll('.filter').forEach((b) => b.addEventListener('click', () => { this.filter.value = b.dataset.f; }));
      const d = this.$('.draft');
      if (d) d.addEventListener('click', () => {
        g.stage("Read yesterday's note in notes/standup/, look at git log since then, and write today's note with done, next and blocked.");
      });
      const inp = this.$('input');
      if (inp) inp.addEventListener('change', () => {
        const v = inp.value.trim();
        if (v) g.append(v);
      });
    }
  }
  ds.define('genui-mod', Mod);
});
