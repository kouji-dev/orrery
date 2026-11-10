// OrrLogo, the generator behind <ds-logo> (window.OrrLogo, and ds.use('ds-logo-art')): every mark, state and type.
// scripts/design/sync-logo.mjs copies it into ui/angular (logo-art.ts) and landing/orr-logo.js: rerun it after a change.
(() => {
  const OrrLogo = (() => {
    const LOGOS = ['monogram', 'eccentric', 'rings', 'parallel', 'stencil'];
    const STATES = ['static', 'idle', 'thinking', 'running', 'needs-you', 'waiting', 'done', 'error', 'offline', 'loading', 'loader'];
    const ALIAS = { blocked: 'needs-you', needs: 'needs-you', 'needs-you': 'needs-you', executing: 'running', working: 'running', boot: 'loading', queued: 'idle', 'waiting-for-you': 'waiting', spinner: 'loader' };
    const KEY = { 'needs-you': 'blocked', loading: 'boot' };            // internal names used by the generators
    const TOK = { running: ['--st-running', '#3fb6c4'], blocked: ['--st-blocked', '#e06c7a'], waiting: ['--st-waiting', '#d9a441'],
      done: ['--st-done', '#57c98a'], idle: ['--st-idle', '#8a8b8c'], offline: ['--st-offline', '#68696b'], error: ['--sem-del', '#e06c7a'] };
    const BRAND = ['var(--brand-1, #ff5d9e)', 'var(--brand-2, #a855f7)', '#6d6af8'];
    const tok = (k) => 'var(' + TOK[k][0] + ', ' + TOK[k][1] + ')';
    let TINT = null;   // set by draw() while a `color` mark is generated: the brand states take that colour instead
    let SHADE = false; // set by draw() while a `shader` mark is generated: every url(#g) paint becomes the shader field
    // the extensions spectrum: one colour per harness level, in level order (providers … the loop)
    const SPECTRUM = ['#ff5d9e', '#c26cf5', '#8b6cf8', '#6d6af8', '#d9a441', '#57c98a', '#3fb6c4', '#22d3ee', '#ff8a5c'];
    // brand/shader/streaks.jpg at 320 × 160, embedded: no URL resolves inside a shadow root on the canvas
    const TEX = 'data:image/jpeg;base64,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';
    const mixT = (c) => ['color-mix(in oklab, ' + c + ' 65%, white)', c, 'color-mix(in oklab, ' + c + ' 78%, black)'];
    const tones = (k) => (k === 'static' || k === 'thinking' || k === 'boot' || k === 'loader') ? (TINT ? mixT(TINT) : SHADE ? SPECTRUM : BRAND)
      : ['color-mix(in oklab, ' + tok(k) + ' 65%, white)', tok(k), 'color-mix(in oklab, ' + tok(k) + ' 78%, black)'];
    const R = (a) => a * Math.PI / 180;
    const on = (r, a, cx = 100, cy = 100) => [cx + r * Math.cos(R(a)), cy + r * Math.sin(R(a))];
    const f2 = (p) => p[0].toFixed(2) + ' ' + p[1].toFixed(2);
    const arcp = (r, a0, a1, cx = 100, cy = 100) => 'M' + f2(on(r, a0, cx, cy)) + ' A' + r + ' ' + r + ' 0 ' + ((((a1 - a0) % 360) + 360) % 360 > 180 ? 1 : 0) + ' 1 ' + f2(on(r, a1, cx, cy));
    const lin = (id, t) => { const at = t.length === 3 ? [0, .55, 1] : t.map((_, k) => k / (t.length - 1));
      return '<linearGradient id="' + id + '" gradientUnits="userSpaceOnUse" x1="30" y1="30" x2="170" y2="170">' + t.map((c, k) => '<stop offset="' + +at[k].toFixed(3) + '" style="stop-color:' + c + '"/>').join('') + '</linearGradient>'; };
    const still = () => { try { return matchMedia('(prefers-reduced-motion: reduce)').matches; } catch (e) { return false; } };
    // the shader field: the colours, then the streaks on top (overlay), one pattern in the mark's own 200 × 200 space
    const field = (id, t) => lin(id + 'c', t) + '<pattern id="' + id + '" patternUnits="userSpaceOnUse" x="0" y="0" width="200" height="200">'
      + '<rect width="200" height="200" fill="url(#' + id + 'c)"/><image href="' + TEX + '" x="-120" y="-10" width="440" height="220" preserveAspectRatio="none" style="mix-blend-mode:overlay">'
      + '' + '</image></pattern>';
    const grad = (id, t) => SHADE ? field(id, t) : lin(id, t);
    const mask = (id, inner) => '<mask id="' + id + '" maskUnits="userSpaceOnUse" x="-20" y="-20" width="240" height="240"><rect x="-20" y="-20" width="240" height="240" fill="#fff"/>' + inner + '</mask>';

    const KF = {
      spin: '@keyframes spin{from{transform:rotate(0)}to{transform:rotate(360deg)}}',
      spinr: '@keyframes spinr{from{transform:rotate(0)}to{transform:rotate(-360deg)}}',
      breathe: '@keyframes breathe{0%,100%{opacity:.45}50%{opacity:1}}',
      pulse: '@keyframes pulse{0%,100%{transform:scale(.78)}50%{transform:scale(1.08)}}',
      beat: '@keyframes beat{0%,100%{transform:scale(1)}15%{transform:scale(1.14)}30%{transform:scale(1)}}',
      ripple: '@keyframes ripple{0%{transform:scale(1);opacity:.75}100%{transform:scale(2.6);opacity:0}}',
      ripsm: '@keyframes ripsm{0%{transform:scale(1);opacity:.7}100%{transform:scale(1.35);opacity:0}}',
      shake: '@keyframes shake{0%,34%,100%{transform:translateX(0)}4%{transform:translateX(-7px)}10%{transform:translateX(6px)}16%{transform:translateX(-5px)}22%{transform:translateX(3px)}28%{transform:translateX(-1px)}}',
      settle: '@keyframes settle{0%{transform:rotate(-320deg)}42%,100%{transform:rotate(0)}}',
      pop: '@keyframes pop{0%,40%{transform:scale(1)}50%{transform:scale(1.3)}62%,100%{transform:scale(1)}}',
      ripone: '@keyframes ripone{0%,44%{transform:scale(1);opacity:0}46%{opacity:.8}80%,100%{transform:scale(2.6);opacity:0}}',
      rock: '@keyframes rock{0%,100%{transform:rotate(-22deg)}50%{transform:rotate(22deg)}}',
      draw: '@keyframes draw{0%{stroke-dashoffset:var(--len)}30%,100%{stroke-dashoffset:0}}',
      drawl: '@keyframes drawl{0%,12%{stroke-dashoffset:var(--len)}40%,100%{stroke-dashoffset:0}}',
      popin: '@keyframes popin{0%,28%{transform:scale(0)}38%{transform:scale(1.25)}46%,100%{transform:scale(1)}}',
      bootorb: '@keyframes bootorb{0%,46%{transform:rotate(0)}86%,100%{transform:rotate(360deg)}}',
      centre: '@keyframes centre{0%,20%{transform:translate(0,0)}55%,100%{transform:translate(-12px,12px)}}',
      grow: '@keyframes grow{0%,10%{transform:scale(0)}40%,100%{transform:scale(1)}}',
      disc: '@keyframes disc{0%{transform:scale(.4);opacity:0}14%,100%{transform:scale(1);opacity:1}}',
      pt: '@keyframes pt{0%,100%{transform:translate(9px,-3px)}50%{transform:translate(-9px,-3px)}}',
      pb: '@keyframes pb{0%,100%{transform:translate(-9px,3px)}50%{transform:translate(9px,3px)}}',
      ptl: '@keyframes ptl{0%,100%{transform:translate(9px,-3px)}50%{transform:translate(4px,-3px)}}',
      pbl: '@keyframes pbl{0%,100%{transform:translate(-9px,3px)}50%{transform:translate(-4px,3px)}}',
      lift: '@keyframes lift{0%,100%{transform:translate(9px,-3px)}30%,70%{transform:translate(9px,-12px)}}',
      merge_t: '@keyframes merge_t{0%,15%{transform:translate(9px,-3px)}50%,100%{transform:translate(0,0)}}',
      merge_b: '@keyframes merge_b{0%,15%{transform:translate(-9px,3px)}50%,100%{transform:translate(0,0)}}',
      in_t: '@keyframes in_t{0%{transform:translate(90px,-3px);opacity:0}35%,100%{transform:translate(9px,-3px);opacity:1}}',
      in_b: '@keyframes in_b{0%{transform:translate(-90px,3px);opacity:0}35%,100%{transform:translate(-9px,3px);opacity:1}}',
      jit_t: '@keyframes jit_t{0%,40%,100%{transform:translate(9px,-3px)}8%{transform:translate(15px,-8px)}16%{transform:translate(5px,-1px)}24%{transform:translate(12px,-6px)}}',
      jit_b: '@keyframes jit_b{0%,40%,100%{transform:translate(-9px,3px)}8%{transform:translate(-15px,8px)}16%{transform:translate(-5px,1px)}24%{transform:translate(-12px,6px)}}',
      close: '@keyframes close{0%,15%{stroke-width:9px}50%,100%{stroke-width:0}}',
      widen: '@keyframes widen{0%,40%,100%{stroke-width:9px}10%,25%{stroke-width:22px}}',
      sweep: '@keyframes sweep{0%,30%{transform:rotate(-180deg)}70%,100%{transform:rotate(0)}}',
    };
    const BASE = '.rot{transform-box:view-box;transform-origin:100px 100px}.self{transform-box:fill-box;transform-origin:center}';
    const A = (sel, kf, dur, ease) => sel + '{animation:' + kf + ' ' + dur + 's ' + (ease || 'linear') + ' infinite}';
    const EO = 'cubic-bezier(.2,.7,.2,1)', EIO = 'cubic-bezier(.65,0,.35,1)';
    const out = (rules, kfs, defs, body) => ({ css: BASE + kfs.map((k) => KF[k]).join('') + rules.join(''), defs, body });

    /* ── Monogram motion (Motion-01 on the canvas): per state, the loop in seconds, each part's keyframes, and the parts held still.
       Taken from design/brand/motion/monogram/<state>.svg: rerun its extraction when the canvas changes them. ── */
const M2 = {idle:[4.8,{orb:'0%{transform:rotate(0deg)}13.542%{transform:rotate(6.77deg)}22.396%{transform:rotate(8.88deg)}31.25%{transform:rotate(8.31deg)}41.146%{transform:rotate(4.75deg)}62.5%{transform:rotate(-6.36deg)}71.875%{transform:rotate(-8.83deg)}80.729%{transform:rotate(-8.42deg)}90.625%{transform:rotate(-5deg)}100%{transform:rotate(0deg)}',un:'0%{transform:rotate(0deg)}13.542%{transform:rotate(-6.77deg)}22.396%{transform:rotate(-8.88deg)}31.25%{transform:rotate(-8.31deg)}41.146%{transform:rotate(-4.75deg)}62.5%{transform:rotate(6.36deg)}71.875%{transform:rotate(8.83deg)}80.729%{transform:rotate(8.42deg)}90.625%{transform:rotate(5deg)}100%{transform:rotate(0deg)}',mark:'0%{transform:translateX(0px);opacity:0.5}9.896%{transform:translateX(0px);opacity:0.547}23.958%{transform:translateX(0px);opacity:0.734}39.062%{transform:translateX(0px);opacity:0.943}48.958%{transform:translateX(0px);opacity:0.999}58.854%{transform:translateX(0px);opacity:0.962}71.875%{transform:translateX(0px);opacity:0.799}88.542%{transform:translateX(0px);opacity:0.562}98.437%{transform:translateX(0px);opacity:0.501}100%{transform:translateX(0px);opacity:0.5}'},{}],thinking:[5.6,{orb:'0%{transform:rotate(0deg)}4.464%{transform:rotate(12.77deg)}7.589%{transform:rotate(19.57deg)}10.268%{transform:rotate(23.06deg)}12.946%{transform:rotate(23.96deg)}15.625%{transform:rotate(22.17deg)}18.304%{transform:rotate(17.9deg)}21.875%{transform:rotate(9.18deg)}29.464%{transform:rotate(-12.77deg)}32.589%{transform:rotate(-19.57deg)}35.268%{transform:rotate(-23.06deg)}37.946%{transform:rotate(-23.96deg)}40.625%{transform:rotate(-22.17deg)}43.304%{transform:rotate(-17.9deg)}46.875%{transform:rotate(-9.18deg)}54.464%{transform:rotate(12.77deg)}57.589%{transform:rotate(19.57deg)}60.268%{transform:rotate(23.06deg)}62.946%{transform:rotate(23.96deg)}65.625%{transform:rotate(22.17deg)}68.304%{transform:rotate(17.9deg)}71.875%{transform:rotate(9.18deg)}79.464%{transform:rotate(-12.77deg)}82.589%{transform:rotate(-19.57deg)}85.268%{transform:rotate(-23.06deg)}87.946%{transform:rotate(-23.96deg)}90.625%{transform:rotate(-22.17deg)}93.304%{transform:rotate(-17.9deg)}96.875%{transform:rotate(-9.18deg)}100%{transform:rotate(0deg)}',un:'0%{transform:rotate(0deg)}4.464%{transform:rotate(3.3deg)}7.589%{transform:rotate(7.75deg)}10.268%{transform:rotate(13.9deg)}12.946%{transform:rotate(22.64deg)}15.625%{transform:rotate(34.08deg)}18.304%{transform:rotate(48deg)}21.875%{transform:rotate(69.57deg)}29.464%{transform:rotate(118.84deg)}32.589%{transform:rotate(136.89deg)}35.268%{transform:rotate(150.03deg)}37.946%{transform:rotate(160.57deg)}40.625%{transform:rotate(168.42deg)}43.304%{transform:rotate(173.79deg)}46.875%{transform:rotate(177.93deg)}54.464%{transform:rotate(183.3deg)}57.589%{transform:rotate(187.75deg)}60.268%{transform:rotate(193.9deg)}62.946%{transform:rotate(202.64deg)}65.625%{transform:rotate(214.08deg)}68.304%{transform:rotate(228deg)}71.875%{transform:rotate(249.57deg)}79.464%{transform:rotate(298.84deg)}82.589%{transform:rotate(316.89deg)}85.268%{transform:rotate(330.03deg)}87.946%{transform:rotate(340.57deg)}90.625%{transform:rotate(348.42deg)}93.304%{transform:rotate(353.79deg)}96.875%{transform:rotate(357.93deg)}100%{transform:rotate(360deg)}',pl:'0%{transform:scale(0.84);opacity:1}2.232%{transform:scale(0.858);opacity:1}5.357%{transform:scale(0.933);opacity:1}9.375%{transform:scale(1.045);opacity:1}11.607%{transform:scale(1.077);opacity:1}13.839%{transform:scale(1.073);opacity:1}16.518%{transform:scale(1.024);opacity:1}21.875%{transform:scale(0.875);opacity:1}24.107%{transform:scale(0.843);opacity:1}26.339%{transform:scale(0.847);opacity:1}29.018%{transform:scale(0.896);opacity:1}34.375%{transform:scale(1.045);opacity:1}36.607%{transform:scale(1.077);opacity:1}38.839%{transform:scale(1.073);opacity:1}41.518%{transform:scale(1.024);opacity:1}46.875%{transform:scale(0.875);opacity:1}49.107%{transform:scale(0.843);opacity:1}51.339%{transform:scale(0.847);opacity:1}54.018%{transform:scale(0.896);opacity:1}59.375%{transform:scale(1.045);opacity:1}61.607%{transform:scale(1.077);opacity:1}63.839%{transform:scale(1.073);opacity:1}66.518%{transform:scale(1.024);opacity:1}71.875%{transform:scale(0.875);opacity:1}74.107%{transform:scale(0.843);opacity:1}76.339%{transform:scale(0.847);opacity:1}79.018%{transform:scale(0.896);opacity:1}84.375%{transform:scale(1.045);opacity:1}86.607%{transform:scale(1.077);opacity:1}88.839%{transform:scale(1.073);opacity:1}91.518%{transform:scale(1.024);opacity:1}96.875%{transform:scale(0.875);opacity:1}99.107%{transform:scale(0.843);opacity:1}100%{transform:scale(0.84);opacity:1}'},{}],running:[1.6,{orb:'0%{transform:rotate(0deg)}9.375%{transform:rotate(43.75deg)}15.625%{transform:rotate(71.22deg)}21.875%{transform:rotate(96.4deg)}28.125%{transform:rotate(118.9deg)}34.375%{transform:rotate(138.72deg)}40.625%{transform:rotate(156.25deg)}59.375%{transform:rotate(203.75deg)}65.625%{transform:rotate(221.28deg)}71.875%{transform:rotate(241.1deg)}78.125%{transform:rotate(263.6deg)}84.375%{transform:rotate(288.78deg)}90.625%{transform:rotate(316.25deg)}100%{transform:rotate(360deg)}',un:'0%{transform:rotate(0deg)}9.375%{transform:rotate(-43.75deg)}15.625%{transform:rotate(-71.22deg)}21.875%{transform:rotate(-96.4deg)}28.125%{transform:rotate(-118.9deg)}34.375%{transform:rotate(-138.72deg)}40.625%{transform:rotate(-156.25deg)}59.375%{transform:rotate(-203.75deg)}65.625%{transform:rotate(-221.28deg)}71.875%{transform:rotate(-241.1deg)}78.125%{transform:rotate(-263.6deg)}84.375%{transform:rotate(-288.78deg)}90.625%{transform:rotate(-316.25deg)}100%{transform:rotate(-360deg)}'},{tr:'opacity:1'}],blocked:[1.5,{pl:'0%{transform:scale(1);opacity:1}1.667%{transform:scale(1.021);opacity:1}3.333%{transform:scale(1.077);opacity:1}6.667%{transform:scale(1.21);opacity:1}8.333%{transform:scale(1.239);opacity:1}10%{transform:scale(1.226);opacity:1}11.667%{transform:scale(1.176);opacity:1}15%{transform:scale(1.04);opacity:1}16.667%{transform:scale(1.003);opacity:1}18.333%{transform:scale(1.001);opacity:1}20%{transform:scale(1.019);opacity:1}25%{transform:scale(1.137);opacity:1}26.667%{transform:scale(1.15);opacity:1}28.333%{transform:scale(1.137);opacity:1}33.333%{transform:scale(1.019);opacity:1}35%{transform:scale(1.001);opacity:1}100%{transform:scale(1);opacity:1}',b0:'0%{opacity:1;stroke-dashoffset:0px}16.667%{opacity:0.856;stroke-dashoffset:0px}41.667%{opacity:0.752;stroke-dashoffset:0px}88.333%{opacity:0.694;stroke-dashoffset:0px}100%{opacity:0.689;stroke-dashoffset:0px}',r0:'0%{transform:scale(1);opacity:0}1.667%{transform:scale(1);opacity:0}3.333%{transform:scale(1.05);opacity:0.033}5%{transform:scale(1.172);opacity:0.313}6.667%{transform:scale(1.288);opacity:0.646}8.333%{transform:scale(1.398);opacity:0.778}13.333%{transform:scale(1.692);opacity:0.714}18.333%{transform:scale(1.939);opacity:0.65}23.333%{transform:scale(2.142);opacity:0.586}28.333%{transform:scale(2.305);opacity:0.523}35%{transform:scale(2.468);opacity:0.438}41.667%{transform:scale(2.578);opacity:0.353}50%{transform:scale(2.659);opacity:0.247}61.667%{transform:scale(2.697);opacity:0.098}68.333%{transform:scale(2.7);opacity:0.013}70%{transform:scale(1);opacity:0}100%{transform:scale(1);opacity:0}',r1:'0%{transform:scale(1);opacity:0}20%{transform:scale(1);opacity:0}21.667%{transform:scale(1.055);opacity:0.046}25%{transform:scale(1.228);opacity:0.451}26.667%{transform:scale(1.308);opacity:0.5}31.667%{transform:scale(1.522);opacity:0.459}38.333%{transform:scale(1.754);opacity:0.404}45%{transform:scale(1.93);opacity:0.349}51.667%{transform:scale(2.059);opacity:0.294}60%{transform:scale(2.164);opacity:0.225}70%{transform:scale(2.228);opacity:0.143}85%{transform:scale(2.25);opacity:0.019}86.667%{transform:scale(2.25);opacity:0.006}88.333%{transform:scale(1);opacity:0}100%{transform:scale(1);opacity:0}'},{}],waiting:[3.2,{bob:'0%{transform:translate(0px,0px)}13.281%{transform:translate(0.58px,-0.58px)}40.625%{transform:translate(3.24px,-3.24px)}53.125%{transform:translate(3.5px,-3.5px)}67.188%{transform:translate(2.6px,-2.6px)}90.625%{transform:translate(0.3px,-0.3px)}100%{transform:translate(0px,0px)}',r0:'0%{transform:scale(1);opacity:0}14.062%{transform:scale(1);opacity:0}14.844%{transform:scale(1.046);opacity:0.028}15.625%{transform:scale(1.092);opacity:0.099}18.75%{transform:scale(1.264);opacity:0.514}19.531%{transform:scale(1.305);opacity:0.577}20.312%{transform:scale(1.345);opacity:0.596}26.563%{transform:scale(1.632);opacity:0.542}33.594%{transform:scale(1.893);opacity:0.481}40.625%{transform:scale(2.096);opacity:0.42}48.438%{transform:scale(2.262);opacity:0.352}57.031%{transform:scale(2.383);opacity:0.278}67.188%{transform:scale(2.463);opacity:0.19}81.25%{transform:scale(2.498);opacity:0.068}89.062%{transform:scale(2.5);opacity:0}89.844%{transform:scale(1);opacity:0}100%{transform:scale(1);opacity:0}'},{}],done:[3.2,{orb:'0%{transform:rotate(-360deg)}0.781%{transform:rotate(-330.88deg)}1.562%{transform:rotate(-303.24deg)}2.344%{transform:rotate(-277.06deg)}3.125%{transform:rotate(-252.29deg)}3.906%{transform:rotate(-228.91deg)}4.688%{transform:rotate(-206.86deg)}5.469%{transform:rotate(-186.11deg)}6.25%{transform:rotate(-166.63deg)}7.031%{transform:rotate(-148.39deg)}7.812%{transform:rotate(-131.33deg)}8.594%{transform:rotate(-115.43deg)}9.375%{transform:rotate(-100.64deg)}10.156%{transform:rotate(-86.94deg)}10.938%{transform:rotate(-74.28deg)}11.719%{transform:rotate(-62.62deg)}12.5%{transform:rotate(-51.94deg)}13.281%{transform:rotate(-42.18deg)}14.062%{transform:rotate(-33.33deg)}14.844%{transform:rotate(-25.32deg)}15.625%{transform:rotate(-18.14deg)}16.406%{transform:rotate(-11.75deg)}17.188%{transform:rotate(-6.1deg)}18.75%{transform:rotate(3.12deg)}20.312%{transform:rotate(9.79deg)}21.875%{transform:rotate(14.22deg)}23.438%{transform:rotate(16.7deg)}25%{transform:rotate(17.54deg)}27.344%{transform:rotate(16.36deg)}30.469%{transform:rotate(11.8deg)}35.156%{transform:rotate(3.37deg)}37.5%{transform:rotate(0.61deg)}40.625%{transform:rotate(0deg)}100%{transform:rotate(0deg)}',un:'0%{transform:rotate(360deg)}0.781%{transform:rotate(330.88deg)}1.562%{transform:rotate(303.24deg)}2.344%{transform:rotate(277.06deg)}3.125%{transform:rotate(252.29deg)}3.906%{transform:rotate(228.91deg)}4.688%{transform:rotate(206.86deg)}5.469%{transform:rotate(186.11deg)}6.25%{transform:rotate(166.63deg)}7.031%{transform:rotate(148.39deg)}7.812%{transform:rotate(131.33deg)}8.594%{transform:rotate(115.43deg)}9.375%{transform:rotate(100.64deg)}10.156%{transform:rotate(86.94deg)}10.938%{transform:rotate(74.28deg)}11.719%{transform:rotate(62.62deg)}12.5%{transform:rotate(51.94deg)}13.281%{transform:rotate(42.18deg)}14.062%{transform:rotate(33.33deg)}14.844%{transform:rotate(25.32deg)}15.625%{transform:rotate(18.14deg)}16.406%{transform:rotate(11.75deg)}17.188%{transform:rotate(6.1deg)}18.75%{transform:rotate(-3.12deg)}20.312%{transform:rotate(-9.79deg)}21.875%{transform:rotate(-14.22deg)}23.438%{transform:rotate(-16.7deg)}25%{transform:rotate(-17.54deg)}27.344%{transform:rotate(-16.36deg)}30.469%{transform:rotate(-11.8deg)}35.156%{transform:rotate(-3.37deg)}37.5%{transform:rotate(-0.61deg)}40.625%{transform:rotate(0deg)}100%{transform:rotate(0deg)}',pl:'0%{transform:scale(1);opacity:1}35.156%{transform:scale(1);opacity:1}35.938%{transform:scale(1.011);opacity:1}36.719%{transform:scale(1.037);opacity:1}38.281%{transform:scale(1.12);opacity:1}40.625%{transform:scale(1.262);opacity:1}41.406%{transform:scale(1.295);opacity:1}42.188%{transform:scale(1.315);opacity:1}42.969%{transform:scale(1.32);opacity:1}43.75%{transform:scale(1.309);opacity:1}44.531%{transform:scale(1.283);opacity:1}46.094%{transform:scale(1.2);opacity:1}48.438%{transform:scale(1.058);opacity:1}49.219%{transform:scale(1.025);opacity:1}50%{transform:scale(1.005);opacity:1}100%{transform:scale(1);opacity:1}',hl:'0%{transform:rotate(0deg);opacity:0}40.625%{transform:rotate(0deg);opacity:0}42.969%{transform:rotate(0.83deg);opacity:0.155}44.531%{transform:rotate(3.86deg);opacity:0.254}46.094%{transform:rotate(10.59deg);opacity:0.344}46.875%{transform:rotate(15.8deg);opacity:0.386}47.656%{transform:rotate(22.5deg);opacity:0.424}48.438%{transform:rotate(30.86deg);opacity:0.46}49.219%{transform:rotate(41.08deg);opacity:0.491}50%{transform:rotate(53.33deg);opacity:0.52}50.781%{transform:rotate(67.81deg);opacity:0.544}51.562%{transform:rotate(84.69deg);opacity:0.564}52.344%{transform:rotate(104.17deg);opacity:0.58}53.125%{transform:rotate(126.42deg);opacity:0.591}53.906%{transform:rotate(151.64deg);opacity:0.598}55.469%{transform:rotate(208.36deg);opacity:0.598}56.25%{transform:rotate(233.58deg);opacity:0.591}57.031%{transform:rotate(255.83deg);opacity:0.58}57.812%{transform:rotate(275.31deg);opacity:0.564}58.594%{transform:rotate(292.19deg);opacity:0.544}59.375%{transform:rotate(306.67deg);opacity:0.52}60.156%{transform:rotate(318.92deg);opacity:0.491}60.938%{transform:rotate(329.14deg);opacity:0.46}61.719%{transform:rotate(337.5deg);opacity:0.424}62.5%{transform:rotate(344.2deg);opacity:0.386}63.281%{transform:rotate(349.41deg);opacity:0.344}64.844%{transform:rotate(356.14deg);opacity:0.254}66.406%{transform:rotate(359.17deg);opacity:0.155}68.75%{transform:rotate(360deg);opacity:0}100%{transform:rotate(360deg);opacity:0}',tr:'0%{opacity:1}26.563%{opacity:0}100%{opacity:0}',r0:'0%{transform:scale(1);opacity:0}40.625%{transform:scale(1);opacity:0}41.406%{transform:scale(1.124);opacity:0.179}42.188%{transform:scale(1.242);opacity:0.523}42.969%{transform:scale(1.355);opacity:0.764}44.531%{transform:scale(1.561);opacity:0.744}46.875%{transform:scale(1.83);opacity:0.68}49.219%{transform:scale(2.052);opacity:0.616}51.562%{transform:scale(2.233);opacity:0.552}54.688%{transform:scale(2.417);opacity:0.468}57.812%{transform:scale(2.545);opacity:0.382}61.719%{transform:scale(2.642);opacity:0.276}66.406%{transform:scale(2.691);opacity:0.149}71.094%{transform:scale(2.7);opacity:0.021}71.875%{transform:scale(1);opacity:0}100%{transform:scale(1);opacity:0}'},{}],error:[2.6,{pl:'0%{transform:scale(1);opacity:1}36.538%{transform:scale(1);opacity:1}37.5%{transform:scale(1);opacity:0.883}39.423%{transform:scale(1);opacity:0.317}40.385%{transform:scale(1);opacity:0.2}41.346%{transform:scale(1);opacity:0.317}43.269%{transform:scale(1);opacity:0.883}44.231%{transform:scale(1);opacity:1}48.077%{transform:scale(1);opacity:1}49.038%{transform:scale(1);opacity:0.883}50.962%{transform:scale(1);opacity:0.317}51.923%{transform:scale(1);opacity:0.2}52.885%{transform:scale(1);opacity:0.317}54.808%{transform:scale(1);opacity:0.883}55.769%{transform:scale(1);opacity:1}100%{transform:scale(1);opacity:1}',mark:'0%{transform:translateX(0px);opacity:1}0.962%{transform:translateX(-1.09px);opacity:1}2.885%{transform:translateX(-5.91px);opacity:1}3.846%{transform:translateX(-7px);opacity:1}4.808%{transform:translateX(-6.15px);opacity:1}5.769%{transform:translateX(-3.98px);opacity:1}7.692%{transform:translateX(1.89px);opacity:1}8.654%{transform:translateX(4.41px);opacity:1}9.615%{transform:translateX(5.85px);opacity:1}10.577%{transform:translateX(5.73px);opacity:1}11.538%{transform:translateX(4.28px);opacity:1}14.423%{transform:translateX(-2.88px);opacity:1}15.385%{transform:translateX(-4.53px);opacity:1}16.346%{transform:translateX(-4.97px);opacity:1}17.308%{transform:translateX(-4.17px);opacity:1}19.231%{transform:translateX(-0.6px);opacity:1}20.192%{transform:translateX(1.27px);opacity:1}21.154%{transform:translateX(2.61px);opacity:1}22.115%{transform:translateX(2.99px);opacity:1}24.038%{transform:translateX(1.91px);opacity:1}26.923%{transform:translateX(-0.63px);opacity:1}28.846%{transform:translateX(-0.95px);opacity:1}33.654%{transform:translateX(0px);opacity:1}100%{transform:translateX(0px);opacity:1}',b0:'0%{opacity:1;stroke-dashoffset:0px}33.654%{opacity:0.989;stroke-dashoffset:0px}35.577%{opacity:0.914;stroke-dashoffset:0px}40.385%{opacity:0.642;stroke-dashoffset:0px}42.308%{opacity:0.6;stroke-dashoffset:0px}63.462%{opacity:0.611;stroke-dashoffset:0px}68.269%{opacity:0.713;stroke-dashoffset:0px}76.923%{opacity:0.958;stroke-dashoffset:0px}80.769%{opacity:1;stroke-dashoffset:0px}100%{opacity:1;stroke-dashoffset:0px}'},{}],boot:[3.6,{orb:'0%{transform:rotate(0deg)}43.75%{transform:rotate(0.18deg)}45.833%{transform:rotate(1.44deg)}47.917%{transform:rotate(4.86deg)}49.306%{transform:rotate(8.87deg)}50.694%{transform:rotate(14.65deg)}52.083%{transform:rotate(22.5deg)}53.472%{transform:rotate(32.75deg)}54.167%{transform:rotate(38.88deg)}54.861%{transform:rotate(45.73deg)}55.556%{transform:rotate(53.33deg)}56.25%{transform:rotate(61.74deg)}56.944%{transform:rotate(70.99deg)}57.639%{transform:rotate(81.11deg)}58.333%{transform:rotate(92.16deg)}59.028%{transform:rotate(104.17deg)}59.722%{transform:rotate(117.17deg)}60.417%{transform:rotate(131.22deg)}61.111%{transform:rotate(146.35deg)}61.806%{transform:rotate(162.59deg)}63.194%{transform:rotate(197.41deg)}63.889%{transform:rotate(213.65deg)}64.583%{transform:rotate(228.78deg)}65.278%{transform:rotate(242.83deg)}65.972%{transform:rotate(255.83deg)}66.667%{transform:rotate(267.84deg)}67.361%{transform:rotate(278.89deg)}68.056%{transform:rotate(289.01deg)}68.75%{transform:rotate(298.26deg)}69.444%{transform:rotate(306.67deg)}70.139%{transform:rotate(314.27deg)}70.833%{transform:rotate(321.12deg)}72.222%{transform:rotate(332.69deg)}73.611%{transform:rotate(341.71deg)}75%{transform:rotate(348.48deg)}76.389%{transform:rotate(353.33deg)}78.472%{transform:rotate(357.71deg)}80.556%{transform:rotate(359.57deg)}93.056%{transform:rotate(360deg)}100%{transform:rotate(360deg)}',un:'0%{transform:rotate(0deg)}43.75%{transform:rotate(-0.18deg)}45.833%{transform:rotate(-1.44deg)}47.917%{transform:rotate(-4.86deg)}49.306%{transform:rotate(-8.87deg)}50.694%{transform:rotate(-14.65deg)}52.083%{transform:rotate(-22.5deg)}53.472%{transform:rotate(-32.75deg)}54.167%{transform:rotate(-38.88deg)}54.861%{transform:rotate(-45.73deg)}55.556%{transform:rotate(-53.33deg)}56.25%{transform:rotate(-61.74deg)}56.944%{transform:rotate(-70.99deg)}57.639%{transform:rotate(-81.11deg)}58.333%{transform:rotate(-92.16deg)}59.028%{transform:rotate(-104.17deg)}59.722%{transform:rotate(-117.17deg)}60.417%{transform:rotate(-131.22deg)}61.111%{transform:rotate(-146.35deg)}61.806%{transform:rotate(-162.59deg)}63.194%{transform:rotate(-197.41deg)}63.889%{transform:rotate(-213.65deg)}64.583%{transform:rotate(-228.78deg)}65.278%{transform:rotate(-242.83deg)}65.972%{transform:rotate(-255.83deg)}66.667%{transform:rotate(-267.84deg)}67.361%{transform:rotate(-278.89deg)}68.056%{transform:rotate(-289.01deg)}68.75%{transform:rotate(-298.26deg)}69.444%{transform:rotate(-306.67deg)}70.139%{transform:rotate(-314.27deg)}70.833%{transform:rotate(-321.12deg)}72.222%{transform:rotate(-332.69deg)}73.611%{transform:rotate(-341.71deg)}75%{transform:rotate(-348.48deg)}76.389%{transform:rotate(-353.33deg)}78.472%{transform:rotate(-357.71deg)}80.556%{transform:rotate(-359.57deg)}93.056%{transform:rotate(-360deg)}100%{transform:rotate(-360deg)}',pl:'0%{transform:scale(0);opacity:1}23.611%{transform:scale(0);opacity:1}24.306%{transform:scale(0.263);opacity:1}25%{transform:scale(0.486);opacity:1}25.694%{transform:scale(0.673);opacity:1}26.389%{transform:scale(0.827);opacity:1}27.083%{transform:scale(0.95);opacity:1}27.778%{transform:scale(1.047);opacity:1}28.472%{transform:scale(1.12);opacity:1}29.167%{transform:scale(1.174);opacity:1}29.861%{transform:scale(1.21);opacity:1}31.25%{transform:scale(1.244);opacity:1}33.333%{transform:scale(1.244);opacity:1}34.722%{transform:scale(1.19);opacity:1}37.5%{transform:scale(1.033);opacity:1}38.194%{transform:scale(1.009);opacity:1}40.278%{transform:scale(1);opacity:1}100%{transform:scale(1);opacity:1}',mark:'0%{transform:translateX(0px);opacity:1}91.667%{transform:translateX(0px);opacity:1}92.361%{transform:translateX(0px);opacity:0.98}93.056%{transform:translateX(0px);opacity:0.926}94.444%{transform:translateX(0px);opacity:0.741}97.222%{transform:translateX(0px);opacity:0.259}98.611%{transform:translateX(0px);opacity:0.074}99.306%{transform:translateX(0px);opacity:0.02}100%{transform:translateX(0px);opacity:0}',hl:'0%{transform:rotate(0deg);opacity:0}79.167%{transform:rotate(0deg);opacity:0}80.556%{transform:rotate(1.44deg);opacity:0.185}81.25%{transform:rotate(4.86deg);opacity:0.272}81.944%{transform:rotate(11.52deg);opacity:0.353}82.639%{transform:rotate(22.5deg);opacity:0.424}83.333%{transform:rotate(38.88deg);opacity:0.485}84.028%{transform:rotate(61.74deg);opacity:0.535}84.722%{transform:rotate(92.16deg);opacity:0.571}85.417%{transform:rotate(131.22deg);opacity:0.593}86.806%{transform:rotate(228.78deg);opacity:0.593}87.5%{transform:rotate(267.84deg);opacity:0.571}88.194%{transform:rotate(298.26deg);opacity:0.535}88.889%{transform:rotate(321.12deg);opacity:0.485}89.583%{transform:rotate(337.5deg);opacity:0.424}90.278%{transform:rotate(348.48deg);opacity:0.353}90.972%{transform:rotate(355.14deg);opacity:0.272}91.667%{transform:rotate(358.56deg);opacity:0.185}93.056%{transform:rotate(360deg);opacity:0}100%{transform:rotate(360deg);opacity:0}',tr:'0%{opacity:0}41.667%{opacity:0}46.528%{opacity:0.577}51.389%{opacity:1}73.611%{opacity:1}78.472%{opacity:0.577}83.333%{opacity:0}100%{opacity:0}',b0:'0%{opacity:1;stroke-dashoffset:351.86px}2.778%{opacity:1;stroke-dashoffset:350.45px}4.861%{opacity:1;stroke-dashoffset:344.32px}6.25%{opacity:1;stroke-dashoffset:335.83px}7.639%{opacity:1;stroke-dashoffset:322.59px}9.028%{opacity:1;stroke-dashoffset:303.55px}10.417%{opacity:1;stroke-dashoffset:277.64px}11.111%{opacity:1;stroke-dashoffset:261.78px}11.806%{opacity:1;stroke-dashoffset:243.82px}12.5%{opacity:1;stroke-dashoffset:223.61px}13.194%{opacity:1;stroke-dashoffset:201.02px}14.583%{opacity:1;stroke-dashoffset:150.84px}15.278%{opacity:1;stroke-dashoffset:128.25px}15.972%{opacity:1;stroke-dashoffset:108.04px}16.667%{opacity:1;stroke-dashoffset:90.08px}18.056%{opacity:1;stroke-dashoffset:60.34px}19.444%{opacity:1;stroke-dashoffset:38px}20.833%{opacity:1;stroke-dashoffset:21.99px}22.222%{opacity:1;stroke-dashoffset:11.26px}24.306%{opacity:1;stroke-dashoffset:2.75px}27.083%{opacity:1;stroke-dashoffset:0.02px}100%{opacity:1;stroke-dashoffset:0px}'},{}],loader:[2.8,{orb:'0%{transform:rotate(0deg)}100%{transform:rotate(720deg)}',un:'0%{transform:rotate(0deg)}100%{transform:rotate(-720deg)}',arc:'0%{stroke-dasharray:77.41px 351.86px}4.464%{stroke-dasharray:80.02px 351.86px}8.929%{stroke-dasharray:87.66px 351.86px}13.393%{stroke-dasharray:99.72px 351.86px}19.643%{stroke-dasharray:122.18px 351.86px}33.036%{stroke-dasharray:176.6px 351.86px}38.393%{stroke-dasharray:194.11px 351.86px}42.857%{stroke-dasharray:204.5px 351.86px}47.321%{stroke-dasharray:210.17px 351.86px}51.786%{stroke-dasharray:210.7px 351.86px}56.25%{stroke-dasharray:206.03px 351.86px}60.714%{stroke-dasharray:196.53px 351.86px}66.071%{stroke-dasharray:179.83px 351.86px}74.107%{stroke-dasharray:148.01px 351.86px}83.036%{stroke-dasharray:111.92px 351.86px}88.393%{stroke-dasharray:94.41px 351.86px}92.857%{stroke-dasharray:84.03px 351.86px}97.321%{stroke-dasharray:78.35px 351.86px}100%{stroke-dasharray:77.41px 351.86px}'},{}]};
    const M2_TRAIL = ['running', 'done', 'boot'];   // the states whose gap leaves a trail behind the planet
    const M2_TR = Array.from({ length: 12 }, (_, i) => [...on(56, -49.5 - 4.5 * i), 23.5 - 1.5 * i]);
    // one part's value at t (0..1) in a state's loop: rot (deg), sc, tx, ty, o, off (dash offset), da (dash length)
    const M2K = {};
    const m2at = (s, part, k, t, d) => {
      const body = M2[s] && M2[s][1][part];
      if (!body) return k === 'o' && M2[s] && M2[s][2][part] ? parseFloat(M2[s][2][part].split(':')[1]) : d;
      const key = s + '/' + part;
      const stops = M2K[key] || (M2K[key] = [...body.matchAll(/([\d.]+)%\{([^}]*)\}/g)].map(([, at, decls]) => {
        const v = { at: +at / 100 }, num = (re) => { const m = re.exec(decls); return m && m.slice(1).map(Number); };
        const rot = num(/rotate\((-?[\d.]+)deg\)/), sc = num(/scale\((-?[\d.]+)\)/), tx = num(/translateX\((-?[\d.]+)px\)/), tr = num(/translate\((-?[\d.]+)px,\s*(-?[\d.]+)px\)/);
        const o = num(/opacity:(-?[\d.]+)/), off = num(/stroke-dashoffset:(-?[\d.]+)px/), da = num(/stroke-dasharray:(-?[\d.]+)px/);
        if (rot) v.rot = rot[0]; if (sc) v.sc = sc[0]; if (tx) v.tx = tx[0]; if (tr) { v.tx = tr[0]; v.ty = tr[1]; }
        if (o) v.o = o[0]; if (off) v.off = off[0]; if (da) v.da = da[0];
        return v;
      }));
      if (!(k in stops[0])) return d;
      let i = 0; while (i < stops.length - 2 && stops[i + 1].at <= t) i++;
      const a = stops[i], b = stops[i + 1] || a;
      return b.at > a.at ? a[k] + (b[k] - a[k]) * Math.min(1, Math.max(0, (t - a.at) / (b.at - a.at))) : a[k];
    };
    /* ── vector generators: (state key, light surface?) → { css, defs, body } in a 200-unit box ── */
    const V = {
      // Motion-01: every part rests where the logo draws it; M2 moves them, the same loop for vector and pixel
      monogram(s, light) {
        const P = on(56, -45), cx = P[0].toFixed(2), cy = P[1].toFixed(2), [dur, kf, still] = M2[s] || [0, {}, {}];
        const trail = M2_TRAIL.includes(s) ? '<g class="tr" opacity="0">' + M2_TR.map(([x, y, r]) => '<circle cx="' + x.toFixed(2) + '" cy="' + y.toFixed(2) + '" r="' + r + '" fill="#000" opacity=".15"/>').join('') + '</g>' : '';
        const defs = grad('g', tones(s)) + mask('m', trail + '<circle cx="' + cx + '" cy="' + cy + '" r="26" fill="#000"/>');
        const B = (cls, stroke, extra) => '<circle' + (cls ? ' class="' + cls + '"' : '') + ' cx="100" cy="100" r="56" stroke="' + stroke + '" stroke-width="32" transform="rotate(-45 100 100' + (extra || '') + ')"';
        const off = s === 'offline';
        const band = '<g mask="url(#m)"><g class="un rot">' + B('b0', off ? tok('offline') : 'url(#g)') + ' stroke-dasharray="351.86" opacity="' + (off ? .55 : s === 'loader' ? .2 : 1) + '"/>'
          + (s === 'done' || s === 'boot' ? '<g class="hl rot" opacity="0">' + B('', '#fff') + ' stroke-dasharray="64 351.86"/></g>' : '') + '</g>'
          + (s === 'loader' ? B('arc', 'url(#g)', ') translate(0 200) scale(1 -1') + ' stroke-dasharray="105.56 351.86"/>' : '') + '</g>';
        const rings = ['r0', 'r1'].filter((r) => kf[r]).map((r) => '<circle class="' + r + ' self" cx="' + cx + '" cy="' + cy + '" r="16" fill="none" stroke="' + tok(s) + '" stroke-width="3" opacity="0"/>').join('');
        const planet = off ? '<circle cx="' + cx + '" cy="' + cy + '" r="14" fill="none" stroke="#a1a1aa" stroke-width="4"/>'
          : '<g class="bob"><circle class="pl self" cx="' + cx + '" cy="' + cy + '" r="16" fill="' + (light ? '#18181b' : '#fff') + '"/></g>';
        const css = BASE + Object.keys(kf).map((p) => '@keyframes m2_' + s + '_' + p + '{' + kf[p] + '}.' + p + '{animation:m2_' + s + '_' + p + ' ' + dur + 's linear infinite}').join('')
          + Object.keys(still).map((p) => '.' + p + '{' + still[p] + '}').join('') + '@media (prefers-reduced-motion:reduce){.mark,.mark *{animation:none!important}}';
        return { css, defs, body: '<g class="mark"><g class="orb rot">' + band + rings + planet + '</g></g>' };
      },
      eccentric(s) {
        const t = tones(s), paint = s === 'offline' ? tok('offline') : 'url(#g)';
        const defs = grad('g', t) + mask('m', '<g class="orb rot"><g class="cn"><circle class="ct self" cx="112" cy="88" r="42" fill="#000"/></g></g>');
        const disc = s === 'offline'
          ? '<path d="M100 28 A72 72 0 1 1 99.99 28 Z M154 88 A42 42 0 1 0 154 88.01 Z" fill="none" stroke="' + tok('offline') + '" stroke-width="4"/>'
          : '<circle class="disc self" cx="100" cy="100" r="72" fill="' + paint + '" mask="url(#m)"/>';
        const rip = (s === 'blocked' || s === 'waiting') ? '<circle class="rip self" cx="100" cy="100" r="72" fill="none" stroke="' + tok(s) + '" stroke-width="3" opacity="0"/>' : '';
        const R_ = { static: [[], []], offline: [[], []], idle: [[A('.disc', 'breathe', 3.2, 'ease-in-out')], ['breathe']],
          thinking: [[A('.orb', 'rock', 2.4, 'ease-in-out')], ['rock']], running: [[A('.orb', 'spin', 2.2)], ['spin']],
          blocked: [[A('.rip', 'ripsm', 1.4, 'ease-out'), A('.disc', 'beat', 1.4, 'ease-in-out')], ['ripsm', 'beat']],
          waiting: [[A('.rip', 'ripsm', 2.6, 'ease-out')], ['ripsm']], done: [[A('.cn', 'centre', 3, EO)], ['centre']],
          error: [[A('.mark', 'shake', 2.4, 'ease-in-out')], ['shake']],
          boot: [[A('.disc', 'disc', 3.2, EO), A('.ct', 'grow', 3.2, EO), A('.orb', 'bootorb', 3.2, EIO)], ['disc', 'grow', 'bootorb']],
          loader: [[A('.orb', 'spin', 1.1)], ['spin']] }[s];
        return out(R_[0], R_[1], defs, '<g class="mark">' + rip + disc + '</g>');
      },
      rings(s, light) {
        const t = tones(s), arcs = s === 'offline' ? tok('offline') : 'url(#g)';
        const sun = s === 'idle' ? '#d4d4d8' : (light ? 'url(#g)' : '#fff');
        const oL = 2 * Math.PI * 68, mL = 2 * Math.PI * 40;
        let outer = '<path class="ao" d="' + arcp(68, -20, 290) + '" stroke="' + arcs + '" stroke-width="18" stroke-linecap="round" style="--len:' + (oL * 310 / 360).toFixed(1) + 'px" stroke-dasharray="' + (oL * 310 / 360).toFixed(1) + ' 999"/>';
        let mid = '<path class="am" d="' + arcp(40, 160, 460) + '" stroke="' + arcs + '" stroke-width="16" stroke-linecap="round" style="--len:' + (mL * 300 / 360).toFixed(1) + 'px" stroke-dasharray="' + (mL * 300 / 360).toFixed(1) + ' 999"/>';
        const pd = on(68, -45), pdot = s === 'done' ? '' : '<circle class="pd self" cx="' + pd[0].toFixed(2) + '" cy="' + pd[1].toFixed(2) + '" r="9" fill="' + arcs + '"/>';
        let extraKF = '';
        if (s === 'done') {
          outer = '<circle class="ao" cx="100" cy="100" r="68" stroke="' + arcs + '" stroke-width="18" stroke-dasharray="' + (oL * 310 / 360).toFixed(1) + ' ' + (oL * 50 / 360).toFixed(1) + '" transform="rotate(-20 100 100)"/>';
          mid = '<circle class="am" cx="100" cy="100" r="40" stroke="' + arcs + '" stroke-width="16" stroke-dasharray="' + (mL * 300 / 360).toFixed(1) + ' ' + (mL * 60 / 360).toFixed(1) + '" transform="rotate(160 100 100)"/>';
          extraKF = '@keyframes close_o{0%,15%{stroke-dasharray:' + (oL * 310 / 360).toFixed(1) + ' ' + (oL * 50 / 360).toFixed(1) + '}50%,100%{stroke-dasharray:' + oL.toFixed(1) + ' 0}}'
            + '@keyframes close_m{0%,15%{stroke-dasharray:' + (mL * 300 / 360).toFixed(1) + ' ' + (mL * 60 / 360).toFixed(1) + '}50%,100%{stroke-dasharray:' + mL.toFixed(1) + ' 0}}';
        }
        const sunel = s === 'offline' ? '<circle cx="100" cy="100" r="10" fill="none" stroke="#a1a1aa" stroke-width="4"/>' : '<circle class="sun self" cx="100" cy="100" r="12" fill="' + sun + '"/>';
        const rip = (s === 'blocked' || s === 'waiting' || s === 'done') ? '<circle class="rip self" cx="100" cy="100" r="12" fill="none" stroke="' + tok(s) + '" stroke-width="3" opacity="0"/>' : '';
        const R_ = { static: [[], []], offline: [[], []], idle: [[A('.mark', 'breathe', 3.2, 'ease-in-out')], ['breathe']],
          thinking: [[A('.sun', 'pulse', 1.4, 'ease-in-out'), A('.gm', 'rock', 3, 'ease-in-out')], ['pulse', 'rock']],
          running: [[A('.go', 'spin', 5), A('.gm', 'spinr', 2.6)], ['spin', 'spinr']],
          blocked: [[A('.rip', 'ripple', 1.4, 'ease-out'), A('.sun', 'beat', 1.4, 'ease-in-out')], ['ripple', 'beat']],
          waiting: [[A('.rip', 'ripple', 2.6, 'ease-out')], ['ripple']],
          done: [[A('.ao', 'close_o', 3, EO), A('.am', 'close_m', 3, EO), A('.rip', 'ripone', 3, 'ease-out')], ['ripone']],
          error: [[A('.mark', 'shake', 2.4, 'ease-in-out')], ['shake']],
          boot: [[A('.ao', 'draw', 3.2, EIO), A('.am', 'drawl', 3.2, EIO), A('.sun,.pd', 'popin', 3.2, EO)], ['draw', 'drawl', 'popin']],
          loader: [[A('.go', 'spin', 1.6), A('.gm', 'spinr', 1)], ['spin', 'spinr']] }[s];
        const o = out(R_[0], R_[1], grad('g', t), '<g class="mark"><g class="go rot">' + outer + pdot + '</g><g class="gm rot">' + mid + '</g>' + rip + sunel + '</g>');
        o.css += extraKF; return o;
      },
      parallel(s) {
        const t = tones(s), off = s === 'offline', paint = off ? tok('offline') : 'url(#g)';
        const top = '<g class="t"><path d="' + arcp(56, 180, 360) + '" stroke="' + paint + '" stroke-width="30"/></g>';
        const bot = '<g class="b"><path d="' + arcp(56, 0, 180) + '" stroke="' + paint + '" stroke-width="30"/></g>';
        const base = off ? '.t{transform:translate(16px,-6px)}.b{transform:translate(-16px,6px)}' : '.t{transform:translate(9px,-3px)}.b{transform:translate(-9px,3px)}';
        const R_ = { static: [[], []], offline: [[], []], idle: [[A('.mark', 'breathe', 3.2, 'ease-in-out')], ['breathe']],
          thinking: [[A('.t', 'ptl', 2.4, 'ease-in-out'), A('.b', 'pbl', 2.4, 'ease-in-out')], ['ptl', 'pbl']],
          running: [[A('.t', 'pt', 1.4, 'ease-in-out'), A('.b', 'pb', 1.4, 'ease-in-out')], ['pt', 'pb']],
          blocked: [[A('.t', 'lift', 1.4, EO)], ['lift']], waiting: [[A('.mark', 'breathe', 2.6, 'ease-in-out')], ['breathe']],
          done: [[A('.t', 'merge_t', 3, EO), A('.b', 'merge_b', 3, EO)], ['merge_t', 'merge_b']],
          error: [[A('.t', 'jit_t', 2.4, 'ease-in-out'), A('.b', 'jit_b', 2.4, 'ease-in-out')], ['jit_t', 'jit_b']],
          boot: [[A('.t', 'in_t', 3.2, EO), A('.b', 'in_b', 3.2, EO)], ['in_t', 'in_b']],
          loader: [[A('.t', 'pt', .9, 'ease-in-out'), A('.b', 'pb', .9, 'ease-in-out')], ['pt', 'pb']] }[s];
        return out([base].concat(R_[0]), R_[1], grad('g', t), '<g class="mark"' + (off ? ' opacity=".45"' : '') + '>' + top + bot + '</g>');
      },
      stencil(s) {
        const t = tones(s), off = s === 'offline', paint = off ? tok('offline') : 'url(#g)';
        const defs = grad('g', t) + mask('m', '<g class="cut rot"><path class="cl" d="M' + f2(on(100, -45)) + ' L' + f2(on(100, 135)) + '" stroke="#000" stroke-width="' + (off ? 16 : 9) + '"/></g>');
        const ring = off
          ? '<g mask="url(#m)"><circle cx="100" cy="100" r="72" stroke="' + paint + '" stroke-width="4"/><circle cx="100" cy="100" r="36" stroke="' + paint + '" stroke-width="4"/></g>'
          : '<g mask="url(#m)"><circle class="ring" cx="100" cy="100" r="54" stroke="' + paint + '" stroke-width="36" transform="rotate(-45 100 100)" style="--len:339.3px" stroke-dasharray="339.3"/></g>';
        const rip = (s === 'blocked' || s === 'waiting') ? '<circle class="rip self" cx="100" cy="100" r="72" fill="none" stroke="' + tok(s) + '" stroke-width="3" opacity="0"/>' : '';
        const R_ = { static: [[], []], offline: [[], []], idle: [[A('.mark', 'breathe', 3.2, 'ease-in-out')], ['breathe']],
          thinking: [[A('.cut', 'rock', 2.4, 'ease-in-out')], ['rock']], running: [[A('.cut', 'spin', 2)], ['spin']],
          blocked: [[A('.rip', 'ripsm', 1.4, 'ease-out'), A('.ring', 'breathe', 1.4, 'ease-in-out')], ['ripsm', 'breathe']],
          waiting: [[A('.rip', 'ripsm', 2.6, 'ease-out')], ['ripsm']], done: [[A('.cl', 'close', 3, EO)], ['close']],
          error: [[A('.mark', 'shake', 2.4, 'ease-in-out'), A('.cl', 'widen', 2.4, 'ease-in-out')], ['shake', 'widen']],
          boot: [[A('.ring', 'draw', 3.2, EIO), A('.cut', 'sweep', 3.2, EIO)], ['draw', 'sweep']],
          loader: [[A('.cut', 'spin', .9)], ['spin']] }[s];
        return out(R_[0], R_[1], defs, '<g class="mark">' + rip + ring + '</g>');
      },
    };

    /* ── pixel: each state sampled frame by frame on a grid, played with stepped CSS ── */
    const ease = (p) => { p = Math.max(0, Math.min(1, p)); return 1 - Math.pow(1 - p, 3); };
    const easeio = (p) => { p = Math.max(0, Math.min(1, p)); return p < .5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2; };
    const lerpK = (t, k) => { for (let i = 0; i < k.length - 1; i++) { const [t0, v0] = k[i], [t1, v1] = k[i + 1]; if (t >= t0 && t <= t1) return v0 + (v1 - v0) * (t1 > t0 ? (t - t0) / (t1 - t0) : 0); } return k[k.length - 1][1]; };
    const SHAKE = [[0, 0], [.04, -7], [.10, 6], [.16, -5], [.22, 3], [.28, -1], [.34, 0], [1, 0]];
    const ang = (x, y, cx = 100, cy = 100) => ((Math.atan2(y - cy, x - cx) * 180 / Math.PI) % 360 + 360) % 360;
    const inSpan = (a, a0, sp) => ((((a - a0) % 360) + 360) % 360) <= sp;
    const disc = (cx, cy, r) => (x, y) => (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r;
    const ring = (cx, cy, r, w) => (x, y) => Math.abs(Math.hypot(x - cx, y - cy) - r) <= w / 2;
    const arcS = (cx, cy, r, w, a0, sp, caps = true) => {
      const e0 = on(r, a0, cx, cy), e1 = on(r, a0 + sp, cx, cy);
      return (x, y) => (Math.abs(Math.hypot(x - cx, y - cy) - r) <= w / 2 && inSpan(ang(x, y, cx, cy), ((a0 % 360) + 360) % 360, sp))
        || (caps && sp > 0 && (Math.hypot(x - e0[0], y - e0[1]) <= w / 2 || Math.hypot(x - e1[0], y - e1[1]) <= w / 2));
    };
    const minus = (a, b) => (x, y) => a(x, y) && !b(x, y);
    const ripL = (cx, cy, r0, grow, p, col, until = .75) => p > until ? null : [ring(cx, cy, r0 * (1 + grow * p), 9), col, 1 - p / until];
    const bandCol = (T) => (x, y) => { const d = ((x + y) / 2 - 30) / 140; return d < .36 ? T[0] : d < .68 ? T[1] : T[2]; };
    const breatheA = (t) => .45 + .55 * (.5 - .5 * Math.cos(2 * Math.PI * t));
    const S = {
      // the vector's M2 loop, sampled at t: same parts, same rest pose (pixel planet 10 and gap 30, as the canvas's pixel frames)
      monogram(s, t, light) {
        const T = tones(s), L = [], g = (part, k, d) => m2at(s, part, k, t, d);
        const orb = g('orb', 'rot', 0), rb = orb + g('un', 'rot', 0), mo = g('mark', 'o', 1);
        const P = on(56, -45 + orb), h = disc(P[0], P[1], 30), bc = bandCol(T);
        // the gradient turns with the band: read its colour where the cell was before the turn
        const col = (r) => (x, y) => { const c = Math.cos(R(-r)), n = Math.sin(R(-r)); return bc(100 + (x - 100) * c - (y - 100) * n, 100 + (x - 100) * n + (y - 100) * c); };
        if (s === 'offline') return [[[minus(ring(100, 100, 56, 32), h), tok('offline'), .55], [ring(P[0], P[1], 12, 9), '#a1a1aa', 1]], 0];
        const span = 360 * (1 - g('b0', 'off', 0) / 351.86), bo = g('b0', 'o', s === 'loader' ? .2 : 1);
        L.push([minus(span >= 359.9 ? ring(100, 100, 56, 32) : arcS(100, 100, 56, 32, -45 + rb, span, false), h), col(rb), bo * mo]);
        if (s === 'loader') { const sp = g('arc', 'da', 105.56) / 351.86 * 360; L.push([minus(arcS(100, 100, 56, 32, -45 + orb - sp, sp, false), h), col(rb), mo]); }
        const hl = g('hl', 'o', 0);
        if (hl > .02) L.push([minus(arcS(100, 100, 56, 32, -45 + rb + g('hl', 'rot', 0), 64 / 351.86 * 360, false), h), '#fff', hl * mo]);
        for (const r of ['r0', 'r1']) { const ro = g(r, 'o', 0); if (ro > .02) L.push([ring(P[0], P[1], 14 * g(r, 'sc', 1), 9), tok(s), ro * mo]); }
        // the bob moves the planet in the orb's turned frame
        const bx = g('bob', 'tx', 0), by = g('bob', 'ty', 0), c = Math.cos(R(orb)), n = Math.sin(R(orb)), pr = 10 * g('pl', 'sc', 1);
        if (pr > 0) L.push([disc(P[0] + bx * c - by * n, P[1] + bx * n + by * c, pr), light ? '#18181b' : '#fff', g('pl', 'o', 1) * mo]);
        // shortcut: the trail (M2_TR) is left out of the pixel mark; at 20 or 40 squares it reads as noise. Add it if a board shows it pixelated.
        return [L, g('mark', 'tx', 0)];
      },
      eccentric(s, t) {
        const T = tones(s), L = []; let dx = 0, th = 0, f = 1, al = 1, cs = 1, ds = 1;
        if (s === 'running' || s === 'loader') th = 360 * t;
        if (s === 'thinking') th = 22 * Math.sin(2 * Math.PI * t);
        if (s === 'done') f = t > .2 ? 1 - ease((t - .2) / .35) : 1;
        if (s === 'boot') { ds = lerpK(t, [[0, .4], [.14, 1], [1, 1]]); cs = t > .1 ? ease((t - .1) / .3) : 0; th = t > .46 ? 360 * easeio((t - .46) / .4) : 0; }
        if (s === 'idle') al = breatheA(t);
        if (s === 'error') dx = lerpK(t, SHAKE);
        const ox = 12 * f, oy = -12 * f, c = Math.cos(R(th)), sn = Math.sin(R(th));
        if (s === 'offline') return [[[ring(100, 100, 67, 10), tok('offline'), 1], [ring(112, 88, 46, 10), tok('offline'), 1]], 0];
        L.push([minus(disc(100, 100, 72 * ds), disc(100 + ox * c - oy * sn, 100 + ox * sn + oy * c, 42 * cs)), bandCol(T), al]);
        if (s === 'blocked' || s === 'waiting') L.push(ripL(100, 100, 72, .32, t, tok(s)));
        return [L, dx];
      },
      rings(s, t, light) {
        const T = tones(s), L = []; let dx = 0, to = 0, tm = 0, so = 310, sm = 300, sr = 12, al = 1, pdot = true;
        if (s === 'running' || s === 'loader') { to = 360 * t; tm = -720 * t; }
        if (s === 'thinking') { sr = 12 * (.78 + .3 * (.5 - .5 * Math.cos(2 * Math.PI * t))); tm = 22 * Math.sin(2 * Math.PI * t); }
        if (s === 'blocked' && t < .3) sr = 12 * (1 + .14 * Math.sin(Math.PI * t / .3));
        if (s === 'done') { const k = t > .15 ? ease((t - .15) / .35) : 0; so = 310 + 50 * k; sm = 300 + 60 * k; pdot = false; }
        if (s === 'boot') { so = 310 * easeio(t / .3); sm = t > .12 ? 300 * easeio((t - .12) / .28) : 0; sr = t < .28 ? 0 : 12 * lerpK(t, [[.28, 0], [.38, 1.25], [.46, 1], [1, 1]]); }
        if (s === 'idle') al = breatheA(t);
        if (s === 'error') dx = lerpK(t, SHAKE);
        const col = s === 'offline' ? tok('offline') : bandCol(T);
        if (so > 0) L.push([arcS(100, 100, 68, 18, -20 + to, Math.min(so, 360), so < 360), col, al]);
        if (sm > 0) L.push([arcS(100, 100, 40, 16, 160 + tm, Math.min(sm, 360), sm < 360), col, al]);
        if (pdot && (s !== 'boot' || t > .28)) { const p = on(68, -45 + to); L.push([disc(p[0], p[1], 10), col, al]); }
        if (s === 'offline') { L.push([ring(100, 100, 10, 9), '#a1a1aa', 1]); return [L, 0]; }
        if (s === 'blocked' || s === 'waiting') L.push(ripL(100, 100, sr, 1.6, t, tok(s)));
        if (s === 'done' && t > .44 && t < .85) L.push(ripL(100, 100, 12, 1.6, (t - .44) / .41, tok('done'), 1));
        if (sr > 0) L.push([disc(100, 100, sr), s === 'idle' ? '#d4d4d8' : (light ? T[1] : '#fff'), s === 'idle' ? al : 1]);
        return [L, dx];
      },
      parallel(s, t) {
        const T = tones(s), L = []; let tp = [9, -3], bt = [-9, 3], al = 1; const c = Math.cos(2 * Math.PI * t);
        if (s === 'running' || s === 'loader') { tp = [9 * c, -3]; bt = [-9 * c, 3]; }
        if (s === 'thinking') { tp = [6.5 + 2.5 * c, -3]; bt = [-6.5 - 2.5 * c, 3]; }
        if (s === 'blocked') tp = [9, -3 - 9 * (t >= .3 && t <= .7 ? 1 : (t < .3 ? t / .3 : (1 - t) / .3))];
        if (s === 'done') { const k = t > .15 ? ease((t - .15) / .35) : 0; tp = [9 * (1 - k), -3 * (1 - k)]; bt = [-9 * (1 - k), 3 * (1 - k)]; }
        if (s === 'error') { const j = lerpK(t, [[0, 0], [.08, 1], [.16, -.6], [.24, .5], [.4, 0], [1, 0]]); tp = [9 + 6 * j, -3 - 5 * j]; bt = [-9 - 6 * j, 3 + 5 * j]; }
        if (s === 'boot') { const k = ease(t / .35); tp = [9 + 81 * (1 - k), -3]; bt = [-9 - 81 * (1 - k), 3]; }
        if (s === 'idle' || s === 'waiting') al = breatheA(t);
        if (s === 'offline') { tp = [16, -6]; bt = [-16, 6]; al = .45; }
        const col = s === 'offline' ? tok('offline') : bandCol(T);
        L.push([(x, y) => Math.abs(Math.hypot(x - 100 - tp[0], y - 100 - tp[1]) - 56) <= 15 && y <= 100 + tp[1], col, al]);
        L.push([(x, y) => Math.abs(Math.hypot(x - 100 - bt[0], y - 100 - bt[1]) - 56) <= 15 && y >= 100 + bt[1], col, al]);
        return [L, 0];
      },
      stencil(s, t) {
        const T = tones(s), L = []; let dx = 0, th = 0, cw = 16, al = 1, rev = 360;
        if (s === 'running' || s === 'loader') th = 360 * t;
        if (s === 'thinking') th = 22 * Math.sin(2 * Math.PI * t);
        if (s === 'done') cw = t > .15 ? 16 * (1 - ease((t - .15) / .35)) : 16;
        if (s === 'error') { dx = lerpK(t, SHAKE); cw = lerpK(t, [[0, 16], [.1, 28], [.25, 28], [.4, 16], [1, 16]]); }
        if (s === 'boot') { rev = 360 * easeio(t / .3); th = t > .3 ? -180 + 180 * easeio((t - .3) / .4) : -180; }
        if (s === 'idle') al = breatheA(t);
        if (s === 'blocked') al = .6 + .4 * (.5 + .5 * Math.cos(2 * Math.PI * t));
        if (s === 'offline') { cw = 24; al = .55; }
        const n = [Math.cos(R(45 + th)), Math.sin(R(45 + th))];
        const cut = (x, y) => Math.abs((x - 100) * n[0] + (y - 100) * n[1]) <= cw / 2;
        const body = rev < 360 ? arcS(100, 100, 54, 36, -45, rev, false) : ring(100, 100, 54, 36);
        L.push([minus(body, cut), s === 'offline' ? tok('offline') : bandCol(T), al]);
        if (s === 'blocked' || s === 'waiting') L.push(ripL(100, 100, 72, .32, t, tok(s)));
        return [L, dx];
      },
    };
    const TIMING = { static: [1, 1], idle: [8, 3.2], thinking: [8, 1.4], running: [16, 1.8], blocked: [10, 1.4], waiting: [12, 2.6], done: [20, 3], error: [16, 2.4], offline: [1, 1], boot: [24, 3.2], loader: [12, 1] };
    const TIMING_O = { 'monogram/idle': [12, 4.8], 'monogram/thinking': [28, 5.6], 'monogram/running': [16, 1.6], 'monogram/blocked': [15, 1.5], 'monogram/waiting': [16, 3.2], 'monogram/done': [32, 3.2], 'monogram/error': [26, 2.6], 'monogram/boot': [36, 3.6], 'monogram/loader': [28, 2.8],
      'rings/running': [24, 5.2], 'rings/loader': [16, 1.6], 'eccentric/running': [16, 2.2], 'parallel/running': [14, 1.4], 'parallel/loader': [10, .9], 'stencil/running': [16, 2], 'stencil/loader': [12, .9], 'eccentric/loader': [12, 1.1] };
    const SUB = 4;
    function raster(layers, dx, G) {
      const cell = 200 / G, offs = []; for (let i = 0; i < SUB; i++) offs.push((i + .5) / SUB * cell);
      const grid = new Map();
      for (let gy = 0; gy < G; gy++) for (let gx = 0; gx < G; gx++) {
        const votes = new Map();
        for (const oy of offs) for (const ox of offs) {
          const x = gx * cell + ox - dx, y = gy * cell + oy; let key = null;
          for (const [shape, col, al] of layers) if (shape(x, y)) key = (typeof col === 'function' ? col(gx * cell + cell / 2, gy * cell + cell / 2) : col) + '|' + (Math.round(al * 100) / 100);
          votes.set(key, (votes.get(key) || 0) + 1);
        }
        let best = null, bv = 0; for (const [k, v] of votes) if (k !== null && v > bv) { best = k; bv = v; }
        if (best !== null && bv >= SUB * SUB * .4) grid.set(gx + ',' + gy, best);
      }
      return grid;
    }
    function framePaths(grid, G, ox = 0, oy = 0, unit) {
      const cell = unit || 200 / G, by = new Map();
      for (const [k, v] of grid) { const [gx, gy] = k.split(',').map(Number); if (!by.has(v)) by.set(v, []); by.get(v).push([gy, gx]); }
      let o = '';
      for (const [key, cells] of by) {
        cells.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
        let d = '';
        for (let i = 0; i < cells.length;) {
          const [gy, gx] = cells[i]; let j = i;
          while (j + 1 < cells.length && cells[j + 1][0] === gy && cells[j + 1][1] === cells[j][1] + 1) j++;
          const w = (j - i + 1) * cell; d += 'M' + +((gx + ox) * cell).toFixed(3) + ' ' + +((gy + oy) * cell).toFixed(3) + 'h' + +w.toFixed(3) + 'v' + +cell.toFixed(3) + 'h-' + +w.toFixed(3) + 'z'; i = j + 1;
        }
        const [col, al] = key.split('|');
        o += '<path d="' + d + '" style="fill:' + col + '"' + (+al < 1 ? ' fill-opacity="' + al + '"' : '') + '/>';
      }
      return o;
    }
    function frames(logo, s, light, G) {
      const [N, D] = s === 'static' ? [1, 1] : (TIMING_O[logo + '/' + s] || TIMING[s]);
      const grids = [];
      for (let i = 0; i < N; i++) { const [L, dx] = S[logo](s === 'static' && logo !== 'monogram' ? 'thinking' : s, s === 'static' ? .5 : i / N, light); grids.push(raster(L.filter(Boolean), dx, G)); }
      return { N, D, grids };
    }
    function pixel(logo, s, light, G = 20) {
      const { N, D, grids } = frames(logo, s, light, G);
      if (N === 1) return { css: '', defs: '', body: '<g shape-rendering="crispEdges">' + framePaths(grids[0], G) + '</g>' };
      const dt = D / N;
      const body = grids.map((g, i) => '<g class="f f' + i + '" style="animation-delay:-' + (((N - i) % N) * dt).toFixed(3) + 's">' + framePaths(g, G) + '</g>').join('');
      return { css: '.f{visibility:hidden;animation:fr ' + D + 's step-end infinite}@keyframes fr{0%{visibility:visible}' + (100 / N).toFixed(4) + '%{visibility:hidden}100%{visibility:hidden}}@media (prefers-reduced-motion:reduce){.f{animation:none}.f0{visibility:visible}}',
        defs: '', body: '<g shape-rendering="crispEdges">' + body + '</g>' };
    }

    /* ── pixel wordmark: the mark on a 14-cell grid as the O, then r r e r y in a matching pixel font ── */
    const GLYPH = {
      r: ['##.####', '#######', '###....', '##.....', '##.....', '##.....', '##.....', '##.....', '##.....', '##.....'],
      e: ['.######.', '########', '##....##', '##....##', '########', '########', '##......', '##......', '########', '.#######'],
      y: ['##....##', '##....##', '##....##', '##....##', '##....##', '##....##', '##....##', '########', '.#######', '......##', '......##', '########', '#######.'],
    };
    function pixelWord(logo, s, light) {
      const G = 14, { N, D, grids } = frames(logo, s, light, G);
      let minX = G, maxX = 0, minY = G, maxY = 0;
      for (const g of grids) for (const k of g.keys()) { const [x, y] = k.split(',').map(Number); minX = Math.min(minX, x); maxX = Math.max(maxX, x); minY = Math.min(minY, y); maxY = Math.max(maxY, y); }
      if (minX > maxX) { minX = 0; maxX = G - 1; minY = 0; maxY = G - 1; }
      const xh = 10, ox = -minX, oy = (xh - 1) - maxY + 3;            // O sits on the baseline (row 12); 3 rows of headroom for the planet
      let x = maxX - minX + 1 + 2, letters = '';
      for (const ch of 'rrery') {
        const g = GLYPH[ch]; let d = '';
        g.forEach((row, ry) => { for (let rx = 0; rx < row.length; rx++) if (row[rx] === '#') d += 'M' + (x + rx) + ' ' + (ry + 3) + 'h1v1h-1z'; });
        letters += d; x += g[0].length + 1;
      }
      const W = x - 1, H = 3 + 13, mark = (g) => framePaths(g, G, ox, oy, 1);
      const body = N === 1 ? mark(grids[0]) : grids.map((g, i) => '<g class="f f' + i + '" style="animation-delay:-' + (((N - i) % N) * (D / N)).toFixed(3) + 's">' + mark(g) + '</g>').join('');
      const css = N === 1 ? '' : '.f{visibility:hidden;animation:fr ' + D + 's step-end infinite}@keyframes fr{0%{visibility:visible}' + (100 / N).toFixed(4) + '%{visibility:hidden}100%{visibility:hidden}}@media (prefers-reduced-motion:reduce){.f{animation:none}.f0{visibility:visible}}';
      return { W, H, css, svg: '<g shape-rendering="crispEdges">' + body + '<path d="' + letters + '" fill="currentColor"/></g>' };
    }

    const cache = new Map();
    const memo = (k, f) => { if (!cache.has(k)) cache.set(k, f()); return cache.get(k); };
    const api = {
      LOGOS, STATES, fallback: 'monogram',
      /** the logo in effect for an element: nearest data-logo up the tree (across shadow roots), else the fallback */
      resolve(el) {
        for (let n = el; n; n = n.parentNode || n.host) {
          if (n.nodeType === 1 && n.hasAttribute('data-logo')) {
            const v = n.getAttribute('data-logo');
            if (LOGOS.includes(v)) return v;
            warnOnce('logo:' + v, '[ds-logo] data-logo="' + v + '" is not a logo. Use one of: ' + LOGOS.join(', ') + '.');
          }
        }
        return LOGOS.includes(api.fallback) ? api.fallback : 'monogram';
      },
      light(el) { for (let n = el; n; n = n.parentNode || n.host) if (n.nodeType === 1 && n.hasAttribute('data-theme')) return n.getAttribute('data-theme') === 'paper'; return false; },
      state(v) { v = (v || 'static').toLowerCase(); if (v.indexOf('{{') === 0) return 'static'; v = ALIAS[v] || v; if (!STATES.includes(v)) { warnOnce('state:' + v, '[ds-logo] state="' + v + '" is unknown. Use one of: ' + STATES.join(', ') + '.'); v = 'static'; } return v; },
      /** markup for one mark: { css, defs, body } in a 200-unit box (memoised); `grid`: squares across it, pixel type only, 20 by default */
      draw(logo, state, type, light, color, shader, grid) {
        const s = KEY[state] || state;
        const sh = !!shader && type !== 'pixel';
        return memo([logo, s, type, light, color || '', sh ? 'sh' : '', grid || ''].join('/'), () => { TINT = color || null; SHADE = sh; try { return type === 'pixel' ? pixel(logo, s, light, grid) : V[logo](s, light); } finally { TINT = null; SHADE = false; } });
      },
      word(logo, state, light, color) { const s = KEY[state] || state; return memo(['w', logo, s, light, color || ''].join('/'), () => { TINT = color || null; try { return pixelWord(logo, s, light); } finally { TINT = null; } }); },
      /** switch the mark everywhere in this document */
      use(logo) { document.documentElement.setAttribute('data-logo', logo); },
    };
    const warned = new Set();
    function warnOnce(k, m) { if (!warned.has(k)) { warned.add(k); console.warn(m); } }
    return api;
  })();
  window.OrrLogo = OrrLogo;
  // the whole design's mark lives on <html data-logo>; change OrrLogo.fallback (or the attribute) to switch every board
  try { if (!document.documentElement.hasAttribute('data-logo')) document.documentElement.setAttribute('data-logo', OrrLogo.fallback); } catch (e) {}
  (self.DS = self.DS || []).push((ds) => ds.provide('ds-logo-art', OrrLogo));
})();
