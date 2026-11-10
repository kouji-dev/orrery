// design/harness/shared/store.js — the one scenario every genui page draws (decisions 0122–0126, plans 50 and 51).
// One workspace; three sessions: Orrery's own, and two other agents through ACP (Claude Code, Pi); the mods a person
// installed, each in its place; and the live updates their feeds bring. Components read it with ds.use('genui').
(self.DS = self.DS || []).push(function (ds) {
  const S = (v) => ds.signal(v);

  // ── The mods, as their JSON files declare them (decision 0124) ─────────────────────────────────────────────
  const mods = [
    { id: 'pr-board', title: 'PR board', place: 'pane.right', source: 'http · api.github.com · every 120 s' },
    { id: 'standup', title: 'Standup', place: 'pane.right', source: 'file · notes/standup/*.md' },
    { id: 'tickets', title: 'Tickets', place: 'pane.left', source: 'http · api.linear.app · every 60 s' },
    { id: 'scratch', title: 'Scratchpad', place: 'pane.left', source: 'state only' },
    { id: 'release-watch', title: 'Release watch', place: 'band', source: 'http · api.github.com · every 15 s' },
    { id: 'ci', title: 'CI', place: 'footer', source: 'http · api.github.com · every 30 s' },
    { id: 'exit-code', title: 'Exit code', place: 'after.tool', match: 'bash', source: '/site (the tool row)' },
    { id: 'turn-cost', title: 'Turn cost', place: 'after.message', source: '/site (the answer)' },
  ];

  // ── The example pages: one mod or one agent each, shown running in the TUI, the ADE and the phone ───────────
  // focus: the place drawn with a ring; tab / ltab: the pane tabs it opens; session: the session on screen.
  const examples = [
    { id: 'pr-board', title: 'PR board', place: 'pane.right', session: 'fix-ci', tab: 'pr-board', focus: 'pane.right',
      what: 'Open pull requests from GitHub, live: CI checks, review state and size. Review sends this session a prompt, labelled as the PR board\'s.' },
    { id: 'standup', title: 'Standup', place: 'pane.right', session: 'fix-ci', tab: 'standup', focus: 'pane.right',
      what: 'Your notes/standup/*.md files: today\'s note in full, the last days below. "Draft today\'s note" only fills the input; you send it.' },
    { id: 'tickets', title: 'Tickets and Scratchpad', place: 'pane.left', session: 'fix-ci', ltab: 'tickets', focus: 'pane.left',
      what: 'Two mods in pane.left, as two tabs: your Linear tickets grouped by state, and a scratchpad kept in the workspace\'s state.' },
    { id: 'release-watch', title: 'Release watch', place: 'band', session: 'fix-ci', focus: 'band',
      what: 'A release\'s steps, one row above the composer, advancing live. Clicking the row opens every step with its time.' },
    { id: 'ci', title: 'CI', place: 'footer', session: 'fix-ci', focus: 'footer',
      what: 'Running and failed CI runs, a chip in the status line. Clicking it lists the last runs.' },
    { id: 'exit-code', title: 'Exit code', place: 'after.tool', session: 'fix-ci', focus: 'after.tool',
      what: 'A line under every bash row: the exit code, the time and the tests. The tool row above is Orrery\'s and is never replaced.' },
    { id: 'turn-cost', title: 'Turn cost', place: 'after.message', session: 'fix-ci', focus: 'after.message',
      what: 'A line under every answer: tokens, cost and time for that answer alone.' },
    { id: 'claude-code', title: 'Claude Code through ACP', place: 'session', session: 'review-482', focus: 'consent',
      what: 'Claude Code runs the loop; Orrery draws what it says. Its permission request is Orrery\'s own prompt; a rule refused a file it handed over.' },
    { id: 'pi', title: 'Pi through ACP', place: 'session', session: 'parser', focus: 'session',
      what: 'Pi on the build box, through ACP: its own tools and model picker, and a cost it does not report, so no budget can stop it.' },
  ];

  // ── Feeds: what lands at /feeds/<id> ────────────────────────────────────────────────────────────────────────
  const prs = S([
    { number: 482, title: 'Fix the flaky watcher test', author: 'kouji-dev', ci: 'pass', checks: '12/12', review: 'approved', size: '+3 −1', age: '2h' },
    { number: 481, title: 'A2UI binder: formatString', author: 'mira-l', ci: 'run', checks: '7/12', review: 'needs review', size: '+412 −88', age: '5h' },
    { number: 479, title: 'Docs: mods and places', author: 'kouji-dev', ci: 'fail', checks: '11/12', review: 'changes requested', size: '+156 −40', age: '1d' },
    { number: 476, title: 'ACP fixture agent', author: 'sam-k', ci: 'pass', checks: '12/12', review: 'needs review', size: '+230 −0', age: '2d', draft: true },
  ]);
  const incoming = [
    { number: 483, title: 'Pane tabs for mods', author: 'mira-l', ci: 'run', checks: '2/12', review: 'needs review', size: '+96 −12', age: 'now' },
    { number: 484, title: 'orrery acp: session/load', author: 'kouji-dev', ci: 'run', checks: '1/12', review: 'needs review', size: '+58 −3', age: 'now' },
  ];
  const reviewed = ds.persisted('genui:reviewed', 1);
  const standups = S([
    { day: '2026-11-07', status: 'draft', next: 'Pane tabs, then the ACP fixture agent' },
    { day: '2026-11-06', status: 'done', next: 'Plan 49 checks in ConPTY' },
    { day: '2026-11-05', status: 'done', next: 'Monogram rollout' },
  ]);
  const standupToday = S({
    day: '2026-11-07',
    done: ['Decisions 0122–0126 written', 'genui mockups drawn'],
    next: ['Pane tabs in ratatui', 'The ACP fixture agent'],
    blocked: ['Plan 50 waits for review'],
  });
  const tickets = S([
    { id: 'ORR-142', title: 'Pane tabs for mods', state: 'In progress', priority: 'High' },
    { id: 'ORR-131', title: 'Escape codes in drawn text', state: 'In review', priority: 'Urgent' },
    { id: 'ORR-145', title: 'orrery acp in Zed', state: 'Todo', priority: 'Medium' },
    { id: 'ORR-150', title: 'The reach card at install', state: 'Todo', priority: 'Low' },
  ]);
  const scratch = ds.persisted('genui:scratch', ['Ask Mira about the binder fixtures', 'Check the band row cap at 40 columns']);
  const release = S({
    tag: 'harness-v0.3.6',
    steps: [
      { name: 'stamp', state: 'done', time: '12 s' }, { name: 'windows', state: 'done', time: '6 min' },
      { name: 'linux', state: 'run', pct: 40, time: '4 min' }, { name: 'macos', state: 'queued', time: '' },
      { name: 'npm', state: 'queued', time: '' }, { name: 'crates', state: 'queued', time: '' },
    ],
  });
  const ci = S({ running: 2, failed: 1 });
  const ciRuns = [
    { name: 'test · #481', state: 'run', time: '3 min' },
    { name: 'test · #479', state: 'fail', time: '1 failed · 9 min ago' },
    { name: 'test · #482', state: 'pass', time: '12 min ago' },
    { name: 'docs · main', state: 'pass', time: '1 h ago' },
  ];
  const feedAt = S({ 'pr-board': Date.now() - 4000, 'release-watch': Date.now(), ci: Date.now(), tickets: Date.now() - 20000 });
  const now = S(Date.now());

  // ── Sessions: Orrery's own, and other agents through ACP (decision 0126) ────────────────────────────────────
  const sessions = [
    { id: 'fix-ci', title: 'Fix the flaky watcher test', agent: 'Orrery', via: null, external: false,
      model: 'Sonnet 5.5', cost: '$0.42', context: '38%', state: 'working', machine: 'this PC' },
    { id: 'review-482', title: 'Review PR #482', agent: 'Claude Code', via: 'ACP', external: true,
      model: "the agent's own", cost: '$0.31', context: '22%', state: 'needs-you', machine: 'this PC' },
    { id: 'parser', title: 'Refactor the parser', agent: 'Pi', via: 'ACP', external: true,
      model: "the agent's own", cost: 'not reported', context: '—', state: 'idle', machine: 'build box' },
  ];
  const current = ds.persisted('genui:session', 'fix-ci');

  // The thread of each session, in order. kind: user | text | tool | consent | plan | note.
  // attach: a mod's line under the part (decision 0124 §3); tone 'del' marks a failure.
  const threads = {
    'fix-ci': [
      { kind: 'user', text: 'The watcher test fails about once in ten runs. Find out why and fix it.' },
      { kind: 'text', text: 'Reading the test and the watcher first.',
        attach: { mod: 'Turn cost', text: 'this answer · 0.4k tokens · $0.01 · 3 s' } },
      { kind: 'tool', tool: 'read', title: 'crates/orrery-workspace/src/watch.rs', status: 'done', detail: '412 lines' },
      { kind: 'tool', tool: 'bash', title: 'cargo test -p orrery-workspace watch -- --test-threads=8', status: 'done', detail: '13 passed, 1 failed',
        attach: { mod: 'Exit code', text: 'exit 101 · 2.4 s · 1 failed: watch_debounce', tone: 'del' } },
      { kind: 'tool', tool: 'edit', title: 'crates/orrery-workspace/src/watch.rs', status: 'done', detail: '+3 −1',
        diff: ['-        sleep(Duration::from_millis(50));', '+        // wait for the debounce window, not a guess', '+        let _ = rx.recv_timeout(DEBOUNCE + SLACK);', '+        drain(&rx);'] },
      { kind: 'tool', tool: 'bash', title: 'cargo test -p orrery-workspace watch', status: 'done', detail: '14 passed',
        attach: { mod: 'Exit code', text: 'exit 0 · 2.1 s · 14 passed' } },
      { kind: 'consent', id: 'push', who: 'Orrery', external: false, ask: 'Run git push --force-with-lease',
        why: 'Your rule asks first: ask = ["spawn(git push --force*)"]', options: ['Allow once', 'Allow always', 'Refuse'] },
      { kind: 'text', stream: true, text: 'The test slept a fixed 50 ms and the debounce window is 100 ms, so a slow run missed the event. It now waits for the window itself. Ran it 200 times: no failure.',
        attach: { mod: 'Turn cost', text: 'this answer · 1.2k tokens · $0.02 · 8 s' } },
    ],
    'review-482': [
      { kind: 'user', text: 'Review PR #482 (Fix the flaky watcher test) and list its risks.', sentBy: 'PR board' },
      { kind: 'text', external: true, text: 'Looking at the diff and the test history.' },
      { kind: 'tool', external: true, tool: 'read', title: 'Read src/watch.rs', status: 'done', detail: '412 lines' },
      { kind: 'plan', external: true, items: [
        { text: 'Read the diff', state: 'done' }, { text: 'Check the debounce constant', state: 'run' }, { text: 'Write the risks', state: 'todo' } ] },
      { kind: 'consent', id: 'edit', who: 'Claude Code', external: true, ask: 'Edit src/watch.rs',
        why: 'Asked through ACP (session/request_permission). Its own tool: Orrery only sees this request.',
        options: ['Allow once', 'Allow always', 'Refuse once', 'Refuse always'] },
      { kind: 'note', tone: 'del', text: 'Refused by your rule deny = ["write(**/.env*)"]: Claude Code asked Orrery to write .env.local, and got an error back.' },
    ],
    'parser': [
      { kind: 'user', text: 'Split the parser into a lexer and a parser, keep the tests green.' },
      { kind: 'text', external: true, text: 'Splitting it: lexer.rs takes the tokens, parser.rs the tree.' },
      { kind: 'tool', external: true, tool: 'edit', title: 'Edit src/lexer.rs', status: 'done', detail: '+184 −0' },
      { kind: 'tool', external: true, tool: 'bash', title: 'cargo test -p parser', status: 'done', detail: '31 passed' },
      { kind: 'text', external: true, text: 'Done: lexer.rs and parser.rs, 31 tests passing.' },
      { kind: 'note', tone: 'muted', text: 'Pi does not report usage, so its cost shows as "not reported" and a budget cannot stop it. Its model and mode pickers come from its ACP config options.' },
    ],
  };
  const streamItem = threads['fix-ci'].find((it) => it.stream);
  const consents = ds.persisted('genui:consents', {}); // id → the answer chosen
  const paneTab = ds.persisted('genui:paneTab', { left: 'tickets', right: 'pr-board' });
  const leftOpen = ds.persisted('genui:leftOpen', false); // pane.left, shown from its toggle beside the model or ctrl+p
  const rightOpen = ds.persisted('genui:rightOpen', true); // pane.right, hidden from its toggle beside the model or ctrl+p
  const newOpen = ds.signal(false);                       // the ADE's New session dialog
  const newAgent = ds.signal('claude-agent-acp');         // its Agent step's choice
  const staged = ds.signal('');                           // what a prompt.stage put in the input

  // The streaming answer: characters revealed over time, then it settles.
  const streamed = S(0);

  // What travels between the host and a client, newest first: A2UI messages (createSurface, updateDataModel, action),
  // what the host does with an action, and what stays in the client. mod: the example it belongs to.
  const log = S([]);
  const emit = (mod, dir, kind, text) => { log.value = [{ at: Date.now(), mod, dir, kind, text }, ...log.value].slice(0, 60); };

  // ── Live updates (what the host's feed runner and the session would push) ──────────────────────────────────
  let tick = 0;
  setInterval(() => {
    tick += 1;
    now.value = Date.now();
    if (streamed.value < streamItem.text.length) streamed.value = Math.min(streamItem.text.length, streamed.value + 9);

    // Release watch: the running step advances; finished steps hand over to the next one.
    if (tick % 2 === 0) {
      const r = release.value;
      const steps = r.steps.map((s) => ({ ...s }));
      const i = steps.findIndex((s) => s.state === 'run');
      if (i >= 0) {
        steps[i].pct = Math.min(100, (steps[i].pct || 0) + 12);
        if (steps[i].pct >= 100) {
          steps[i].state = 'done'; delete steps[i].pct;
          if (steps[i + 1]) { steps[i + 1].state = 'run'; steps[i + 1].pct = 5; steps[i + 1].time = '1 min'; }
        }
      } else if (tick % 40 === 0) {
        steps.forEach((s, k) => { s.state = k < 2 ? 'done' : k === 2 ? 'run' : 'queued'; s.pct = k === 2 ? 10 : undefined; });
      }
      release.value = { ...r, steps };
      feedAt.value = { ...feedAt.value, 'release-watch': Date.now() };
      const run = steps.find((s) => s.state === 'run');
      emit('release-watch', 'host → client', 'updateDataModel', `/feeds/release/rows · ${run ? `${run.name} ${run.pct}%` : 'all done'}`);
    }

    // PR board: CI flips on a running pull request and a new one arrives now and then.
    if (tick % 7 === 0) {
      let list = prs.value.map((p) => ({ ...p }));
      const run = list.find((p) => p.ci === 'run');
      if (run) { run.ci = 'pass'; run.checks = '12/12'; }
      if (incoming.length && tick % 14 === 0) list = [incoming.shift(), ...list];
      prs.value = list;
      ci.value = { running: list.filter((p) => p.ci === 'run').length, failed: list.filter((p) => p.ci === 'fail').length };
      feedAt.value = { ...feedAt.value, 'pr-board': Date.now(), ci: Date.now() };
      emit('pr-board', 'host → client', 'updateDataModel', `/feeds/prs/rows · ${list.length} rows${list[0].age === 'now' ? `, #${list[0].number} new` : ''}`);
      emit('ci', 'host → client', 'updateDataModel', `/feeds/ci · ${ci.value.running} running, ${ci.value.failed} failed`);
    }
  }, 1000);

  ds.provide('genui', {
    mods, examples, prs, reviewed, standups, standupToday, tickets, scratch, release, ci, ciRuns, feedAt, now,
    sessions, current, threads, consents, paneTab, streamed, leftOpen, rightOpen, newOpen, newAgent, staged,
    // "4 s ago" for a feed's `at`
    ago: (at) => { const s = Math.max(0, Math.round((now.value - at) / 1000)); return s < 60 ? `${s} s ago` : `${Math.round(s / 60)} min ago`; },
    log, emit,
    review: (number) => {
      reviewed.value = reviewed.value + 1;
      emit('pr-board', 'client → host', 'action', `prompt.send · "Review PR #${number} and list its risks."`);
      emit('pr-board', 'host', 'runs it', "sends the prompt to this session, labelled as the PR board's");
      emit('pr-board', 'host → client', 'updateDataModel', `/state/reviewed · ${reviewed.value}`);
      return number;
    },
    answer: (id, choice) => {
      consents.value = { ...consents.value, [id]: choice };
      if (id === 'edit') emit('claude-code', 'host → agent', 'ACP', `session/request_permission answered: ${choice}`);
      else emit('session', 'client → host', 'consent', `${choice} (Orrery's prompt, Tier 1)`);
    },
    openTab: (side, id) => {
      paneTab.value = { ...paneTab.value, [side]: id };
      emit(id, 'client', 'stays here', `pane.${side} shows ${id}: a view choice, never sent (decision 0092 §6)`);
    },
    stage: (text) => {
      staged.value = text;
      emit('standup', 'client → host', 'action', 'prompt.stage · fills the input; the person sends it');
    },
    append: (value) => {
      scratch.value = [...scratch.value, value];
      emit('scratch', 'client → host', 'action', `state.append · /state/notes "${value}"`);
      emit('scratch', 'host → client', 'updateDataModel', `/state/notes · ${scratch.value.length} notes`);
    },
  });
});
