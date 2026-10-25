/* GENERATED from design/Landing-01-Home.dc.html (the hero terminal frame and the level data). */
window.ORRERY_LEVELS = [{"icon": "cpu", "name": "Providers", "what": "Any vendor on its own wire, as many named setups as you like.", "lines": [{"cls": "ln k", "text": "[providers]"}, {"cls": "ln", "text": "default = \"ollama\""}, {"cls": "ln", "text": " "}, {"cls": "ln k", "text": "[providers.ollama]"}, {"cls": "ln", "text": "model = \"qwen3:8b\""}], "cmds": [{"text": "/providers"}, {"text": "/model"}], "target": false, "note": "Same result either way: the command writes this key, and the key alone reproduces it."}, {"icon": "terminal", "name": "Tools", "what": "Which tools exist, and which ones each agent sees.", "lines": [{"cls": "ln k", "text": "[agents.reviewer]"}, {"cls": "ln", "text": "tools = [\"git.*\", \"lsp.*\"]"}], "cmds": [{"text": "/mcp"}], "target": false, "note": "Same result either way: the command writes this key, and the key alone reproduces it."}, {"icon": "layers", "name": "Context · memory", "what": "What each agent is told, and the skills it can pull into context.", "lines": [{"cls": "ln k", "text": "[agents.reviewer]"}, {"cls": "ln", "text": "prompt = \"Review the diff. Do not edit.\""}], "cmds": [{"text": "/skills"}], "target": false, "note": "Same result either way: the command writes this key, and the key alone reproduces it."}, {"icon": "shield", "name": "Permissions", "what": "Allow, ask or deny, by pattern. A managed layer can only narrow it.", "lines": [{"cls": "ln k", "text": "[permissions]"}, {"cls": "ln", "text": "allow = [\"tool(git.commit)\", \"read(./**)\"]"}, {"cls": "ln", "text": "ask   = [\"write(./**)\"]"}], "cmds": [{"text": "orrery permissions explain"}], "target": false, "note": "Same result either way: the command writes this key, and the key alone reproduces it."}, {"icon": "menu", "name": "Commands", "what": "Slash commands come from your harness and its extensions: declare one and its commands appear.", "lines": [{"cls": "ln k", "text": "[extensions.agents]"}, {"cls": "ln", "text": "dirs = [\"~/team-agents\"]"}], "cmds": [{"text": "/help"}, {"text": "/agents"}], "target": false, "note": "Same result either way: the command writes this key, and the key alone reproduces it."}, {"icon": "columns", "name": "UI", "what": "The host declares the whole screen; you pick the client that draws it.", "lines": [{"cls": "ln k", "text": "[ui]"}, {"cls": "ln", "text": "default = \"ratatui\""}], "cmds": [{"text": "/theme"}, {"text": "--ui"}], "target": false, "note": "Same result either way: the command writes this key, and the key alone reproduces it."}, {"icon": "bot", "name": "Orchestration", "what": "Sub-agents, their depth and fan-out, their models and budgets.", "lines": [{"cls": "ln k", "text": "[extensions.subagents]"}, {"cls": "ln", "text": "max_children = 3"}, {"cls": "ln", "text": "max_depth = 2"}], "cmds": [{"text": "/agents"}, {"text": "/tasks"}], "target": false, "note": "Same result either way: the command writes this key, and the key alone reproduces it."}, {"icon": "refresh", "name": "The loop itself", "what": "Plan, act, verify, or never call a tool. The flow is yours; the boundary stays.", "lines": [{"cls": "ln k", "text": "[harness]"}, {"cls": "ln c", "text": "# the flow you run — being designed"}], "cmds": [{"text": "/harness"}, {"text": "--harness"}], "target": true, "note": "The target of decision 0001. Today the kernel's shape is fixed and you set what runs at each phase; selecting a harness is being designed."}];
function tuiFrame(t, W) {
    const N = W < 40;                                  // the phone draws a narrower terminal
    const S = (c, x) => ({ c: c, t: x });
    const L = (...g) => ({ k: 'ln', s: g });
    const B = (k, ...g) => ({ k: 'ln bx ' + k, s: g.filter(Boolean) });   // a rounded box as wide as the terminal, as the TUI draws it
    const pad = (x, n) => (x.length >= n ? x.slice(0, n) : x + ' '.repeat(n - x.length));
    const P = 'Retry Stripe webhooks on a 5xx, with backoff. Cap at 5.';
    const typeEnd = 400 + P.length * 38;
    const sent = typeEnd + 450;
    const think0 = sent + 250, think1 = think0 + 1300;
    const say = N ? "I'll read the handler, then add a retry." : "I'll read the handler, then wrap dispatch in a retry.";
    const say1 = think1 + say.length * 14;
    const read0 = say1 + 250, read1 = read0 + 600;
    const write0 = read1 + 300, write1 = write0 + 800;
    const ask = write1 + 350;
    const yes = ask + 1900, done = yes + 700;
    const spin = ['✻', '✶', '✷', '✸', '✹', '✺'][Math.floor(t / 110) % 6];
    const top = (label, right) => { const mid = W + 1 - label.length - right.length; return '╭' + label + '─'.repeat(Math.max(1, mid)) + right + '╮'; };
    const row = (cls, x, edge) => B('bx-m bx-' + edge, S(cls, x));
    const bot = (edge) => B('bx-b bx-' + edge);
    const lines = [];
    if (N) lines.push(L(S('t-acc', 'orrery'), S('t-dim', ' · default · qwen3:8b')));
    else {
      lines.push(L(S('t-faint', '╭─'), S('', ' '), S('t-acc', 'orrery'), S('t-dim', ' · default harness · ollama/qwen3:8b · ~/payments')));
      lines.push(L(S('t-faint', '╰─'), S('', ' '), S('t-dim', '/help for commands')));
    }
    lines.push(L(S('', ' ')));
    const body = [];
    if (t >= sent) {
      if (N) { body.push(L(S('t-ink', '› Retry Stripe webhooks on a'))); body.push(L(S('t-ink', '  5xx, with backoff. Cap at 5.'))); }
      else body.push(L(S('t-ink', '› ' + P)));
      body.push(L(S('', ' ')));
    }
    if (t >= think0) body.push(t < think1 ? L(S('t-acc', spin), S('', ' '), S('t-dim', 'Thinking…')) : L(S('t-acc', '✻'), S('', ' '), S('t-dim', 'Thought for 1s')));
    if (t >= think1) { const n = Math.min(say.length, Math.floor((t - think1) / 14)); body.push(L(S('t-ink', '●'), S('', ' ' + say.slice(0, n)))); }
    const tool = (t0, t1, name, arg, out, dur) => {
      if (t < t0) return;
      const run = t < t1;
      body.push(L(S(run ? 't-acc' : 't-ok', run ? spin : '●'), S('', ' '), S('t-b', name), S('t-dim', ' ' + (N ? arg : pad(arg, 40))), S('t-faint', N ? (run ? ' …' : '') : (run ? '…' : dur))));
      if (!run) body.push(L(S('', '  '), S('t-faint', '⎿'), S('t-dim', ' ' + out)));
    };
    tool(read0, read1, 'Read', N ? 'webhooks/stripe.ts' : 'src/webhooks/stripe.ts', 'Read 142 lines', '0.2s');
    tool(write0, write1, 'Write', N ? 'webhooks/retry.ts' : 'src/webhooks/retry.ts', 'Wrote 24 lines', '0.5s');
    const asking = t >= ask && t < yes + 220;
    const msg = N ? '' : ' "Retry webhooks with backoff"';
    if (t >= ask) {
      if (t < done) body.push(L(S('t-attn', '●'), S('', ' '), S('t-b', 'git.commit'), S('t-dim', msg)));
      else { body.push(L(S('t-ok', '●'), S('', ' '), S('t-b', 'git.commit'), S('t-dim', msg))); body.push(L(S('', '  '), S('t-faint', '⎿'), S('t-dim', ' Committed 3f9c2a1'))); }
    }
    if (asking) {
      const pressed = t >= yes;
      body.push(L(S('', ' ')));
      body.push(B('bx-t bx-t-attn', S('t-attn bx-lab', ' Allow git.commit? '), N ? null : S('t-attn bx-lab bx-r', ' esc deny ')));
      if (!N) body.push(row('t-ink', 'Retry webhooks with backoff', 't-attn'));
      body.push(row('t-dim', N ? '2 files · +27 −1' : '2 files · +27 −1 · rule tool(git.commit)', 't-attn'));
      const opt = pressed ? '✓ y allow once' : '❯ y allow once';
      body.push(B('bx-m bx-t-attn', S(pressed ? 't-ok' : 't-sel', opt), N ? null : S('', '  a always  n deny  e explain')));
      if (N) body.push(row('t-dim', '  a always  n deny', 't-attn'));
      body.push(bot('t-attn'));
    }
    if (t >= done + 450) { body.push(L(S('', ' '))); body.push(L(S('t-ok', '●'), S('', N ? ' Done. 2 files, +27 −1.' : ' Done. 2 files changed, +27 −1, on branch agent/stripe-retry.'))); }
    const rows = N ? 17 : 16;
    while (body.length < rows) body.push(L(S('', ' ')));
    body.slice(0, rows).forEach((x) => lines.push(x));
    let inText, inCls = 't-ink';
    const cur = Math.floor(t / 420) % 2 ? '▌' : ' ';
    if (t < sent) { const n = Math.max(0, Math.min(P.length, Math.floor((t - 400) / 38))); const typed = P.slice(0, n); const room = (N ? 34 : 60) - 4; inText = '› ' + (typed.length > room ? '…' + typed.slice(typed.length - room + 1) : typed) + cur; }
    else if (asking) { inText = N ? '› answer above' : '› answer the consent bar above to continue'; inCls = 't-dim'; }
    else if (t < done + 450) { inText = '› '; inCls = 't-dim'; }
    else inText = '› ' + cur;
    lines.push(B('bx-t bx-t-faint'));
    lines.push(row(inCls, inText, 't-faint'));
    lines.push(bot('t-faint'));
    if (!N) lines.push(L(S('t-dim', '  enter send · shift+enter newline · ↑ history')));
    const ctx = t < sent ? 12 : t < write1 ? 22 : 31;
    const bars = Math.round(ctx / 10);
    const mode = asking ? '⏵⏵ ask  ' : (t >= think0 && t < done ? '⏵⏵ work ' : '⏵⏵ ready');
    if (N) lines.push(L(S(asking ? 't-attn' : 't-acc', mode), S('t-dim', '  ctx '), S('t-acc', '━'.repeat(Math.round(bars * 0.6))), S('t-faint', '━'.repeat(6 - Math.round(bars * 0.6))), S('t-dim', ' ' + ctx + '%')));
    else lines.push(L(S(asking ? 't-attn' : 't-acc', mode), S('t-dim', '  ' + (asking ? 'y allow' : '       ') + '         ctx '), S('t-acc', '━'.repeat(bars)), S('t-faint', '━'.repeat(10 - bars)), S('t-dim', ' ' + ctx + '%  qwen3:8b')));
    return lines;
}

window.ORRERY_TUI = tuiFrame;
