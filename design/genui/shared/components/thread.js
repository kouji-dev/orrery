// <genui-thread session="fix-ci" variant="compact"> — a session's thread from the design system's own parts:
// .o-msg, .o-tool, the consent prompt (<genui-consent>) and .o-attached under a tool row or an answer
// (decision 0124 §3). Another agent's rows carry an "external" badge (decision 0126). No session: the current one.
(self.DS = self.DS || []).push(function (ds) {
  const STATE = { done: '✓', run: '●', todo: '○' };

  const attached = (a, ring) => {
    const [head, ...rest] = a.text.split(' · ');
    return ds.html`<div class="o-attached ${ring ? 'ring' : ''}"><span class="o-badge o-badge--accent">${a.mod}</span>${a.tone === 'del'
      ? ds.html`<span class="o-badge o-badge--del">✗ ${head}</span>${rest.join(' · ')}` : a.text}</div>`;
  };
  const ext = (s) => (s.external ? ds.html`<span class="o-badge o-badge--change">external · ${s.via}</span>` : '');

  class Thread extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('../design-system/layout.css'), ds.css('shared/components/genui.css')];
    static attributes = ['session', 'variant', 'host', 'focus'];

    item(g, s, it) {
      switch (it.kind) {
        case 'user':
          return ds.html`<div class="o-msg o-msg--user"><div class="o-msg__head">${it.sentBy
            ? ds.html`<span class="o-badge o-badge--accent">${it.sentBy}</span>sent this with its Review button`
            : ds.html`<span class="o-msg__author">You</span>`}</div><div class="o-msg__body">${it.text}</div></div>`;
        case 'text': {
          const n = it.stream ? g.streamed.value : it.text.length;
          const streaming = n < it.text.length;
          return ds.html`<div class="o-msg o-msg--agent">
            <div class="o-msg__head"><span class="o-msg__author">${s.agent}</span>${ext(s)}</div>
            <div class="o-msg__body">${it.text.slice(0, n)}${streaming ? ds.html`<span class="caret" aria-hidden="true"></span>` : ''}</div>
            ${it.attach && !streaming ? attached(it.attach, this.attr('focus') === 'after.message') : ''}
          </div>`;
        }
        case 'tool':
          return ds.html`<div class="o-tool" data-state="${it.attach && it.attach.tone === 'del' ? 'error' : 'ok'}" ${it.diff ? ds.raw('data-open=""') : ''}>
            <div class="o-tool__head"><span class="o-tool__state" aria-label="${it.attach && it.attach.tone === 'del' ? 'failed' : 'done'}">${it.attach && it.attach.tone === 'del' ? '✗' : '✓'}</span><span class="o-tool__name">${it.tool}</span>
              <span class="o-tool__arg">${it.title}</span><span class="o-tool__meta">${it.detail}</span>${it.external ? ext(s) : ''}</div>
            ${it.external ? ds.html`<div class="o-tool__row"><span>its own tool</span><span>it ran inside ${s.agent}, outside Orrery's rules</span></div>` : ''}
            ${it.diff ? ds.html`<div class="o-tool__body diff">${it.diff.map((l) => ds.html`<span class="${l[0] === '+' ? 'add' : 'del'}">${l}</span>`)}</div>` : ''}
            ${it.attach ? attached(it.attach, this.attr('focus') === 'after.tool') : ''}
          </div>`;
        case 'consent':
          // In an editor (host="editor", decision 0125 §4) the editor draws its own prompt; Orrery only sends the request.
          if (this.attr('host') === 'editor') return ds.html`<div class="o-msg o-msg--system"><div class="o-msg__body">
            <span class="o-badge o-badge--neutral">the editor's prompt</span>${it.ask}
            <button type="button" class="o-btn o-btn--sm">Allow</button><button type="button" class="o-btn o-btn--ghost o-btn--sm">Reject</button></div></div>`;
          return ds.html`<genui-consent class="${this.attr('focus') === 'consent' ? 'ring' : ''}" cid="${it.id}" sid="${s.id}"></genui-consent>`;
        case 'plan':
          return ds.html`<div class="o-msg o-msg--agent"><div class="o-msg__head"><span class="o-msg__author">Plan</span>from ${s.agent}${ext(s)}</div>
            <ol class="plan">${it.items.map((p) => ds.html`<li class="${p.state}"><span class="o-pill o-pill--nodot o-pill--${p.state === 'done' ? 'done' : p.state === 'run' ? 'running' : 'idle'}">${STATE[p.state]}</span>${p.text}</li>`)}</ol></div>`;
        case 'note':
          return ds.html`<div class="o-msg o-msg--system"><div class="o-msg__body">${it.tone === 'del'
            ? ds.html`<span class="o-badge o-badge--del">refused by a rule</span>` : ''}${it.text}</div></div>`;
        default:
          return '';
      }
    }

    render() {
      const g = ds.use('genui');
      if (!g) return ds.html``;
      const id = this.attr('session') || g.current.value;
      const s = g.sessions.find((x) => x.id === id) || g.sessions[0];
      return ds.html`<div class="scroll"><ol class="thread" aria-label="${s.title}">${(g.threads[s.id] || []).map((it) => ds.html`<li>${this.item(g, s, it)}</li>`)}</ol></div>`;
    }

    rendered() {
      // an example page shows its ringed place; otherwise the newest item stays in view
      // after nested parts (the consent prompt) have drawn, so the heights are final
      setTimeout(() => {
        const sc = this.$('.scroll');
        const ring = this.$('.ring');
        if (sc) sc.scrollTop = ring ? Math.max(0, ring.offsetTop - 24) : sc.scrollHeight;
      }, 80);
    }
  }
  ds.define('genui-thread', Thread);
});
