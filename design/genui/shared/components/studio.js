// <genui-studio> — the one genui page: pick a mod or an agent, see it running in the ADE, the harness's TUI or the
// phone, with its file and the A2UI / ACP messages it sends and receives below. Plans 50 and 51, nothing built.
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
    out.push({ id: 'editor', title: 'Orrery inside an editor', place: 'orrery acp', session: 'fix-ci',
      what: 'Zed or JetBrains runs `orrery acp`: Orrery\'s answer, tool calls and diffs reach the editor\'s own panel; Orrery\'s consent becomes the editor\'s permission prompt; mods travel as text.' });
    return out;
  };
  const GROUPS = [['Mods, each one JSON file (decision 0124)', (e) => !['claude-code', 'pi', 'editor'].includes(e.id)],
                  ['Other agents through ACP (decision 0126)', (e) => ['claude-code', 'pi'].includes(e.id)],
                  ['Orrery for editors (decision 0125)', (e) => e.id === 'editor']];

  class Studio extends ds.Base {
    static styles = [ds.css('../system/components.css'), ds.css('../system/layout.css'), ds.css('../harness/tui-sheet.css'),
      ds.css('shared/components/genui.css'), ds.css('shared/components/studio.css')];

    screen(e, client) {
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
      const f = files[e.id] || { name: '', text: '' };
      return ds.html`<div class="studio">
        <div class="pick">${GROUPS.map(([label, keep]) => ds.html`<div class="grp"><span class="lbl">${label}</span>
          <div class="chips" role="tablist" aria-label="${label}">${all.filter(keep).map((x) => ds.html`<button type="button" role="tab" class="o-chip pick-item"
            aria-selected="${x.id === e.id ? 'true' : 'false'}" data-id="${x.id}">${x.title}<span class="where">${x.place}</span></button>`)}</div></div>`)}</div>
        <div class="about"><h2>${e.title}</h2><span class="o-badge o-badge--accent">${e.place}</span>
          <span class="o-badge o-badge--attn">not built · plan ${['claude-code', 'pi', 'editor'].includes(e.id) ? '51' : '50'}</span><p>${e.what}</p></div>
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
      this.shadowRoot.querySelectorAll('.client').forEach((b) => b.addEventListener('click', () => { state.value = { ...st, client: b.dataset.c }; }));
      this.shadowRoot.querySelectorAll('.col').forEach((b) => b.addEventListener('click', () => { state.value = { ...st, cols: Number(b.dataset.n) }; }));
    }
  }
  ds.define('genui-studio', Studio);
});
