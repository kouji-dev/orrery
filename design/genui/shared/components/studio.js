// <genui-studio> — the one genui page: pick a mod or an agent, see it running in the ADE, the harness's TUI or the
// phone, with its file and the A2UI / ACP messages it sends and receives below. Plan 50 built (mods, the install's
// consent); plan 51 (ACP) not built.
(self.DS = self.DS || []).push(function (ds) {
  const on = (cond, attr) => (cond ? ds.raw(attr) : '');
  const CLIENTS = [['ade', 'ADE · Agent mode'], ['tui', 'Harness · TUI, 120 columns'], ['phone', 'Phone']];
  const PANE = ['pane.right', 'pane.left'];
  const state = ds.persisted('genui:studio', { item: 'pr-board', client: 'ade', cols: 120 });
  // A pick sets the shared state once (session, tabs, pane.left); after that the rail, the tabs, the left pane and
  // New session work as in the app. The page never holds that state itself: a re-render replaces the whole screen.
  const scene = (g, e) => {
    g.current.value = e.session;
    g.paneTab.value = { ...g.paneTab.value, ...(e.tab && { right: e.tab }), ...(e.ltab && { left: e.ltab }) };
    g.leftOpen.value = !!e.ltab;
    g.newOpen.value = false;
  };

  // the examples, with Tickets and Scratchpad as two mods, and Orrery inside an editor
  const items = (g) => {
    const out = [];
    for (const e of g.examples) {
      out.push(e);
      if (e.id === 'tickets') out.push({ id: 'scratch', title: 'Scratchpad', place: 'pane.left', session: 'fix-ci', ltab: 'scratch', focus: 'pane.left',
        what: 'The second tab in pane.left: notes kept in the workspace\'s state. Keep appends one (state.append), and every client shows it.' });
    }
    out.push({ id: 'panes', title: 'Showing and hiding panes', place: 'beside the model · ctrl+p', session: 'fix-ci', ltab: 'tickets',
      what: 'Each pane shows or hides from Left pane · 2 and Right pane · 2 beside the model in the ADE and Cloud web, and from ctrl+p in the TUI; a hidden pane’s mods keep running, and it reopens on the tab last used. Several mods in one pane are tabs: a click (or ←→ on a focused tab) shows that mod. Try the buttons and the tabs below.' });
    out.push({ id: 'inputs', title: 'Inputs', place: 'TextField · CheckBox · ChoicePicker', session: 'fix-ci',
      what: 'The standalone inputs: what is typed or picked is laid over the surface’s data model and goes out only with a press, resolved into its context. A TextField’s validationRegexp shows under it as it is typed; it never stops the press.' });
    out.push({ id: 'make', title: 'Making a mod', place: '/mods:create', session: 'fix-ci',
      what: 'The built-in create-mod skill: the agent asks what the mod shows and where, sketches it to confirm, asks where to keep it, then writes and checks the file and says where it is.' });
    out.push({ id: 'install', title: 'Installing a mod', place: 'orrery install', session: 'fix-ci',
      what: 'Before anything is placed or started, the install asks: what the extension requests and each mod\x27s reach card, worked out from its files. A no installs nothing; --yes skips the question. /extensions asks the same, once per batch.' });
    out.push({ id: 'editor', title: 'Orrery inside an editor', place: 'orrery acp', session: 'fix-ci',
      what: 'Zed or JetBrains runs `orrery acp`: Orrery\'s answer, tool calls and diffs reach the editor\'s own panel; Orrery\'s consent becomes the editor\'s permission prompt; mods travel as text.' });
    return out;
  };
  // The inputs example's surface: what the agent or an extension sends for the form above.
  const INPUTS_FILE = JSON.stringify({ version: '1.0', createSurface: { surfaceId: 'issue', catalogId: 'https://getorrery.dev/a2ui/catalog/v1.json',
    dataModel: { title: 'what broke', draft: true, severity: ['high'], labels: ['ci'] }, components: [
      { id: 'root', component: 'Column', children: ['title', 'draft', 'severity', 'labels', 'file'] },
      { id: 'title', component: 'TextField', label: 'Title', value: { '@path': '/title' }, validationRegexp: '.{12,}' },
      { id: 'draft', component: 'CheckBox', label: 'Draft', value: { '@path': '/draft' } },
      { id: 'severity', component: 'ChoicePicker', label: 'Severity', variant: 'mutuallyExclusive', options: [{ label: 'low', value: 'low' }, { label: 'high', value: 'high' }], value: { '@path': '/severity' } },
      { id: 'labels', component: 'ChoicePicker', label: 'Labels', variant: 'multipleSelection', options: [{ label: 'bug', value: 'bug' }, { label: 'ci', value: 'ci' }], value: { '@path': '/labels' } },
      { id: 'file', component: 'Button', child: 'file_label', action: { event: { name: 'file', context: { title: { '@path': '/title' }, labels: { '@path': '/labels' } } } } },
      { id: 'file_label', component: 'Text', text: 'File it' }] } }, null, 2);
  const GROUPS = [['Mods, each one JSON file (decision 0124)', (e) => !['claude-code', 'pi', 'editor'].includes(e.id)],
                  ['Other agents through ACP (decision 0126)', (e) => ['claude-code', 'pi'].includes(e.id)],
                  ['Orrery for editors (decision 0125)', (e) => e.id === 'editor']];

  class Studio extends ds.Base {
    static styles = [ds.css('../design-system/components.css'), ds.css('../design-system/layout.css'), ds.css('../harness/shared/tui-sheet.css'),
      ds.css('shared/components/genui.css'), ds.css('shared/components/studio.css')];

    screen(e, client) {
      if (e.id === 'inputs') {
        if (client === 'tui') {
          // ratatui's own frame (tests/snapshots/catalog__catalog-widened-inputs.snap, 80 columns)
          return ds.html`<div class="tui"><pre class="o-term install">  Title         what broke
                ✗ a title is needed
  Draft         ◉ on
  Severity      ○ low  ● high
<b>❯ Labels        ›□ bug  ■ ci</b></pre></div>`;
        }
        if (client === 'phone') return ds.html`<p class="where">not built on the phone: the phone app is mockups only</p>`;
        return ds.html`<div class="install-ade"><section class="o-card consent inputs" aria-label="Inputs">
          <label class="o-field o-field--error"><span class="o-label">Title</span><input class="o-input" value="what broke" aria-invalid="true"><span class="o-error">✗ a title is needed</span></label>
          <label class="o-check"><input type="checkbox" checked>Draft</label>
          <div class="o-field"><span class="o-label">Severity</span><div class="o-seg" role="radiogroup" aria-label="Severity">
            <button type="button" class="o-seg__opt" role="radio" aria-checked="false">low</button><button type="button" class="o-seg__opt" role="radio" aria-checked="true">high</button></div></div>
          <div class="o-field"><span class="o-label">Labels</span><div class="row"><label class="o-check"><input type="checkbox">bug</label><label class="o-check"><input type="checkbox" checked>ci</label></div></div>
          <div class="acts"><button type="button" class="o-btn o-btn--sm">File it</button></div>
        </section></div>`;
      }
      if (e.id === 'make') {
        if (client === 'tui') return ds.html`<div class="tui"><pre class="o-term install">> /mods:create a PR board for this repo

● Where should it go: the right pane, the band above the input, or the status line?

> right pane

● Here is how it would look; it fetches api.github.com every 2 minutes:
  │ PR board
  │ 3 open · 1 reviewed
  │ #214 A2UI surfaces · ana
  │ [ Review ]  [ Mark reviewed ]
  Does this look right?

> yes

● Keep it for this project, or for you everywhere?

> this project

● Made: .orrery/extensions/mods/pr-board.json, added to .orrery/extensions/mods/orrery.toml as [surface.pr-board]. It shows in the right pane; it reaches api.github.com and sends no prompt. /extensions reload to see it.</pre></div>`;
        if (client === 'phone') return ds.html`<p class="where">not built on the phone: the phone app is mockups only</p>`;
        return ds.html`<div class="install-ade"><section class="o-card consent" aria-label="Making a mod">${[["You","/mods:create a PR board for this repo"],["Orrery","Where should it go: the right pane, the band above the input, or the status line?"],["You","right pane"],["Orrery","Here is how it would look; it fetches api.github.com every 2 minutes:\n│ PR board\n│ 3 open · 1 reviewed\n│ #214 A2UI surfaces · ana\n│ [ Review ]  [ Mark reviewed ]\nDoes this look right?"],["You","yes"],["Orrery","Keep it for this project, or for you everywhere?"],["You","this project"],["Orrery","Made: .orrery/extensions/mods/pr-board.json, added to .orrery/extensions/mods/orrery.toml as [surface.pr-board]. It shows in the right pane; it reaches api.github.com and sends no prompt. /extensions reload to see it."]].map(([who, text]) => ds.html`<div class="o-msg ${who === 'You' ? 'o-msg--user' : 'o-msg--agent'}"><div class="o-msg__head"><span class="o-msg__author">${who}</span></div><div class="o-msg__body" style="white-space: pre-wrap">${text}</div></div>`)}</section></div>`;
      }
      if (e.id === 'install') {
        const card = 'fetches from api.github.com · reads nothing · sends keys nothing · sends prompts to the agent, labelled as its own';
        if (client === 'tui') {
          return ds.html`<div class="tui"><pre class="o-term install">$ orrery install ./pr-board
<b>pr-board</b> 0.1.0
 pr-board 0.1.0 requests:
   run.send
<b>[surface.board] reaches</b> ${card}
<b>[surface.exit-code] reaches</b> fetches from nothing · reads nothing · sends keys nothing · never sends a prompt
<b>Install it? [y/N]</b> n
<span class="del">✗ pr-board: not installed, the consent was declined; nothing was placed or started</span>
  install it without the question: orrery install &lt;source&gt; --yes</pre></div>`;
        }
        return ds.html`<div class="install-ade"><section class="o-card consent" role="dialog" aria-label="Install consent">
          <h3>Install 1 extension? It asks for:</h3>
          <div class="row"><span class="o-badge o-badge--accent">pr-board 0.1.0</span><span>run.send</span></div>
          <div class="row"><span class="o-badge">[surface.board] reaches</span><span>${card}</span></div>
          <div class="row"><span class="o-badge">[surface.exit-code] reaches</span><span>fetches from nothing · reads nothing · sends keys nothing · never sends a prompt</span></div>
          <div class="acts"><button type="button" class="o-btn o-btn--sm">Install all</button><button type="button" class="o-btn o-btn--ghost o-btn--sm">Choose which</button><button type="button" class="o-btn o-btn--ghost o-btn--sm">Cancel</button></div>
          ${client === 'phone' ? ds.html`<p class="where">not built on the phone: the phone app is mockups only</p>` : ''}
        </section></div>`;
      }
      if (e.id === 'panes' && client === 'tui') {
        const g = ds.use('genui');
        const row = (side, on, mods) => ds.html`<span class="pane-toggle" role="button" tabindex="0" data-side="${side}">${on ? '◉' : '○'} pane.${side.padEnd(6)} ${mods}</span>`;
        const names = (side) => g.mods.filter((m) => m.place === `pane.${side}`).map((m) => m.title).join(' · ');
        return ds.html`<div class="tui panes-tui"><genui-tui-frame cols="${state.value.cols}" session="${g.current.value}" ${on(g.leftOpen.value, 'left=""')}></genui-tui-frame>
          <p class="where">ctrl+p opens this list over the input; the frame above follows it</p>
          <pre class="o-term install" aria-label="ctrl+p: the panes"><b>Panes</b>
${row('left', g.leftOpen.value, names('left'))}
${row('right', g.rightOpen.value, names('right'))}
<span class="dim">↑↓ move · space show/hide · esc close</span></pre></div>`;
      }
      if (e.id === 'editor') {
        return ds.html`<genui-acp-panel name="Agent"><genui-thread session="fix-ci" variant="compact" host="editor"></genui-thread></genui-acp-panel>`;
      }
      if (client === 'ade') {
        return ds.html`<genui-ade ${on(e.focus, `focus="${e.focus}"`)} ${on(e.focus === 'band', 'band-open=""')} ${on(e.focus === 'footer', 'ci-open=""')} height="820"></genui-ade>`;
      }
      if (client === 'tui') {
        const g = ds.use('genui');
        return ds.html`<div class="tui"><genui-tui-frame cols="${state.value.cols}" session="${g.current.value}" ${on(g.leftOpen.value, 'left=""')}
          ${on(e.focus, `focus="${e.focus}"`)} ${on(e.focus === 'band', 'band-open=""')}></genui-tui-frame></div>`;
      }
      const side = e.focus === 'pane.left' ? 'left' : 'right';
      return ds.html`<div class="phones">
        <genui-phone-frame caption="The session"><genui-phone-session live="" ${on(e.focus && !PANE.includes(e.focus), `focus="${e.focus}"`)}></genui-phone-session></genui-phone-frame>
        ${PANE.includes(e.focus) ? ds.html`<genui-phone-frame caption="${`Mods (2) → pane.${side} as a sheet`}" sheet="" hint="${`a tab per mod; ${side === 'right' ? 'pane.left' : 'pane.right'} opens from the other edge`}">
          <genui-pane side="${side}" open="" variant="compact"></genui-pane></genui-phone-frame>` : ''}
      </div>`;
    }

    render() {
      const g = ds.use('genui');
      const files = ds.use('genui-files');
      if (!g || !files) return ds.html``;
      const all = items(g);
      const st = state.value;
      const e = all.find((x) => x.id === st.item) || all[0];
      const f = e.id === 'inputs' ? { name: 'issue.json', text: INPUTS_FILE } : files[e.id === 'install' || e.id === 'panes' ? 'pr-board' : e.id] || { name: '', text: '' };
      return ds.html`<div class="studio">
        <div class="pick">${GROUPS.map(([label, keep]) => ds.html`<div class="grp"><span class="lbl">${label}</span>
          <div class="chips" role="tablist" aria-label="${label}">${all.filter(keep).map((x) => ds.html`<button type="button" role="tab" class="o-chip pick-item"
            aria-selected="${x.id === e.id ? 'true' : 'false'}" data-id="${x.id}">${x.title}<span class="where">${x.place}</span></button>`)}</div></div>`)}</div>
        <div class="about"><h2>${e.title}</h2><span class="o-badge o-badge--accent">${e.place}</span>
          ${['claude-code', 'pi', 'editor'].includes(e.id) ? ds.html`<span class="o-badge o-badge--attn">not built · plan 51</span>` : e.notBuilt ? ds.html`<span class="o-badge o-badge--attn">not built · ${e.notBuilt}</span>` : ds.html`<span class="o-badge">built · plan 50</span>`}<p>${e.what}</p></div>
        ${e.id === 'editor' ? '' : ds.html`<div class="o-tabs clients" role="tablist" aria-label="Client">${CLIENTS.map(([id, label]) => ds.html`<button type="button" class="o-tab client"
          role="tab" aria-selected="${st.client === id ? 'true' : 'false'}" data-c="${id}">${label.replace(', 120 columns', '')}</button>`)}
          ${st.client === 'tui' ? ds.html`<span class="cols">${[120, 80, 40].map((n) => ds.html`<button type="button" class="o-chip col" aria-pressed="${st.cols === n ? 'true' : 'false'}" data-n="${n}">${n} columns</button>`)}</span>` : ''}
          <span class="where">one A2UI surface per mod; each client draws it its own way</span></div>`}
        <div class="screen">${this.screen(e, st.client)}</div>
        <div class="below">
          <section class="o-card file"><h3>The file it comes from</h3>
            ${f.toml ? ds.html`<div class="fname">orrery.toml</div><pre>${f.toml}</pre>` : ''}
            <div class="fname">${f.name}</div><pre>${f.text}</pre></section>
          <section class="o-card"><h3>What travels, live</h3><genui-log mod="${e.id}"></genui-log></section>
        </div>
      </div>`;
    }

    rendered() {
      const g = ds.use('genui');
      const files = ds.use('genui-files');
      if (!g || !files) return;
      const st = state.value;
      const all = items(g);
      if (!this.ready) { this.ready = true; scene(g, all.find((x) => x.id === st.item) || all[0]); }
      this.shadowRoot.querySelectorAll('.pick-item').forEach((b) => b.addEventListener('click', () => {
        const id = b.dataset.id;
        scene(g, all.find((x) => x.id === id));
        state.value = { ...state.value, item: id };
        const text = (files[id] || {}).text || '';
        if (['claude-code', 'pi'].includes(id)) {
          g.emit(id, 'agent → host', 'ACP', id === 'pi' ? 'session/update · tool_call "Edit src/lexer.rs" (its own tool) · no usage_update' : 'session/update · tool_call "Read src/watch.rs" (its own tool)');
          if (id === 'claude-code') g.emit(id, 'agent → host', 'ACP', 'session/request_permission · "Edit src/watch.rs" → Orrery\'s consent prompt');
        } else if (id === 'editor') {
          g.emit(id, 'host → editor', 'ACP', 'session/update · agent_message_chunk, tool_call with a diff');
        } else {
          g.emit(id, 'host → client', 'createSurface', `surfaceId "${id}" · ${(text.match(/"component"/g) || []).length} components · our catalog v1`);
        }
      }));
      this.shadowRoot.querySelectorAll('.pane-toggle').forEach((t) => {
        const flip = () => { const sig = t.dataset.side === 'left' ? g.leftOpen : g.rightOpen; sig.value = !sig.value; };
        t.addEventListener('click', flip);
        t.addEventListener('keydown', (ev) => { if (ev.key === ' ' || ev.key === 'Enter') { ev.preventDefault(); flip(); } });
      });
      this.shadowRoot.querySelectorAll('.client').forEach((b) => b.addEventListener('click', () => { state.value = { ...st, client: b.dataset.c }; }));
      this.shadowRoot.querySelectorAll('.col').forEach((b) => b.addEventListener('click', () => { state.value = { ...st, cols: Number(b.dataset.n) }; }));
    }
  }
  ds.define('genui-studio', Studio);
});
