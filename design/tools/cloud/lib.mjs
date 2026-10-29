// Builds the Orrery Cloud + Phone artboards on the ADE/Harness design system.
// node build.mjs <designDir> <outProjectDir>
import fs from 'node:fs';
import path from 'node:path';

const [designDir, out] = process.argv.slice(2);
fs.mkdirSync(out, { recursive: true });

// ---- tokens (Graphite) ----
const C = {
  bg: '#121315', panel: '#17181a', panel2: '#1d1e20', panel3: '#232427', elev: '#2c2d30',
  hair: '#353739', hair2: '#444548', ink: '#dee0e2', ink2: '#b0b1b3', ink3: '#8a8b8c', ink4: '#68696b',
  accent: '#a855f7', fill: '#b082f7', on: '#0d0d0f', aink: '#c39afc',
  add: '#57c98a', del: '#e06c7a', attn: '#d9a441', change: '#5e9cf5', live: '#3fb6c4',
};
const soft = (hex, pct = 12) => `color-mix(in oklch, ${hex}, transparent ${100 - pct}%)`;
const MONO = "'JetBrains Mono', ui-monospace, monospace";
const UI = "Inter, ui-sans-serif, system-ui, sans-serif";

// ---- the mark, verbatim from Main.dc.html ----
const main = fs.readFileSync(path.join(designDir, 'Main.dc.html'), 'utf8');
const markPath = main.match(/<path d="(M85\.0[^"]+)"/)[1];
let markN = 0;
const mark = (size) => {
  const id = `m${++markN}`;
  return `<svg width="${size}" height="${size}" viewBox="0 0 100 100" role="img" aria-label="Orrery mark"><defs><linearGradient id="${id}r" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ff5d9e"></stop><stop offset=".5" stop-color="#a855f7"></stop><stop offset="1" stop-color="#22d3ee"></stop></linearGradient><radialGradient id="${id}c"><stop offset="0" stop-color="#ffffff"></stop><stop offset=".45" stop-color="#a855f7"></stop><stop offset="1" stop-color="#a855f7" stop-opacity="0"></stop></radialGradient></defs><rect width="100" height="100" rx="22" fill="#090a0f"></rect><path d="${markPath}" fill="none" stroke="url(#${id}r)" stroke-width="5" stroke-linejoin="round"></path><circle cx="50" cy="50" r="13" fill="url(#${id}c)"></circle></svg>`;
};

// ---- icons (one family: 24 box, stroke 1.7, round) ----
const P = {
  machine: 'M3 5h18v11H3zM8 20h8M12 16v4',
  cloud: 'M7 18h10a4 4 0 00.5-7.97A6 6 0 006.1 9.5 4.25 4.25 0 007 18z',
  sessions: 'M4 6h16M4 12h16M4 18h10',
  layers: 'M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5',
  gear: 'M12 9a3 3 0 100 6 3 3 0 000-6zM12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1',
  search: 'M11 4a7 7 0 100 14 7 7 0 000-14zM20 20l-4-4',
  bell: 'M6 16V11a6 6 0 1112 0v5l2 2H4l2-2zM10 21h4',
  plus: 'M12 5v14M5 12h14',
  shield: 'M12 3l7 4v5c0 4.4-3 7.6-7 9-4-1.4-7-4.6-7-9V7l7-4z',
  bolt: 'M13 3L5 14h6l-1 7 8-11h-6l1-7z',
  play: 'M7 5l11 7-11 7V5z',
  stop: 'M7 7h10v10H7z',
  check: 'M5 12l5 5L20 7',
  x: 'M6 6l12 12M18 6L6 18',
  chevron: 'M9 6l6 6-6 6',
  back: 'M15 5l-7 7 7 7',
  send: 'M5 12h14M13 6l6 6-6 6',
  term: 'M4 5h16v14H4zM7 9l3 3-3 3M12 15h5',
  repo: 'M6 3h11a1 1 0 011 1v16l-3-2-3 2-3-2-3 2V4a1 1 0 011-1zM9 7h6',
  link: 'M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7l-1 1M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7l1-1',
  key: 'M14 10a4 4 0 10-3.9 4H11v2h2v2h3v-3.2A4 4 0 0014 10zM8.5 10.5h.01',
  phone: 'M8 2h8a2 2 0 012 2v16a2 2 0 01-2 2H8a2 2 0 01-2-2V4a2 2 0 012-2zM11 18h2',
  relay: 'M5 12h4m6 0h4M9 12a3 3 0 106 0 3 3 0 00-6 0z',
  user: 'M12 12a4 4 0 100-8 4 4 0 000 8zM4 21a8 8 0 0116 0',
};
const ic = (name, size = 15, color = 'currentColor', sw = 1.7) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="${color}" stroke-width="${sw}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex-shrink: 0"><path d="${P[name]}"></path></svg>`;

// ---- recipes ----
const dot = (hue, hollow = false) => hollow
  ? `<span style="width: 8px; height: 8px; border-radius: 50%; border: 1.5px solid ${C.ink4}; box-sizing: border-box; flex-shrink: 0"></span>`
  : `<span style="position: relative; width: 8px; height: 8px; border-radius: 50%; background: ${hue}; flex-shrink: 0"><span style="position: absolute; inset: -3px; border-radius: 50%; background: ${hue}; opacity: .22"></span></span>`;
const BTN = `height: 29px; box-sizing: border-box; padding: 5px 10px; display: inline-flex; align-items: center; gap: 7px; border-radius: 5px; font: 600 13px ${UI}; white-space: nowrap`;
const btn = {
  primary: (t, i) => `<button style="${BTN}; border: 1px solid transparent; background: ${C.fill}; color: ${C.on}">${i ? ic(i, 13) : ''}${t}</button>`,
  secondary: (t, i) => `<button style="${BTN}; border: 1px solid ${C.hair}; background: transparent; color: ${C.ink2}">${i ? ic(i, 13) : ''}${t}</button>`,
  ghost: (t, i) => `<button style="${BTN}; border: 1px solid transparent; background: transparent; color: ${C.ink2}">${i ? ic(i, 13) : ''}${t}</button>`,
  danger: (t, i) => `<button style="${BTN}; border: 1px solid ${soft(C.del, 40)}; background: ${soft(C.del, 18)}; color: ${C.del}">${i ? ic(i, 13) : ''}${t}</button>`,
};
const chip = (t, extra = '') => `<span style="display: inline-flex; align-items: center; gap: 5px; padding: 2px 7px; border-radius: 999px; border: 1px solid ${C.hair}; background: ${C.panel2}; color: ${C.ink2}; font-size: 13px; white-space: nowrap; ${extra}">${t}</span>`;
const tag = (t, hue = C.accent, ink = C.aink) => `<span style="display: inline-flex; align-items: center; gap: 4px; padding: 3px 8px; border-radius: 999px; border: 1px solid ${soft(hue, 45)}; background: ${soft(hue, 12)}; color: ${ink}; font: 12px/12px ${MONO}; white-space: nowrap">${t}</span>`;
const badge = (n) => `<span style="padding: 0 5px; border-radius: 999px; border: 1px solid ${C.hair}; background: ${C.panel2}; color: ${C.ink2}; font: 10.5px ${MONO}; font-variant-numeric: tabular-nums">${n}</span>`;
const kbd = (k) => `<span style="padding: 1px 5px; border-radius: 4px; border: 1px solid ${C.hair2}; background: ${C.panel2}; color: ${C.ink3}; font: 11px ${MONO}">${k}</span>`;
const code = (t) => `<code style="padding: 1px 5px; background: ${C.panel2}; border-radius: 4px; color: ${C.ink2}; font: 12px ${MONO}">${t}</code>`;
const toggle = (on, label) => `<button role="switch" aria-checked="${on}" aria-label="${label}" style="position: relative; width: 34px; height: 19px; border-radius: 999px; border: 0; background: ${on ? C.fill : C.hair2}; flex-shrink: 0; padding: 0"><i style="position: absolute; top: 2px; left: 2px; width: 15px; height: 15px; border-radius: 50%; background: #ffffff; box-shadow: 0 1px 3px rgba(0,0,0,.35); transform: translateX(${on ? 15 : 0}px)"></i></button>`;
const label = (t, id) => `<label for="${id}" style="display: block; margin-bottom: 6px; font-size: 12px; letter-spacing: .12em; text-transform: uppercase; color: ${C.ink3}">${t}</label>`;
const input = (id, value, extra = '') => `<input id="${id}" value="${value}" style="height: 34px; box-sizing: border-box; width: 100%; padding: 7px 10px; background: ${C.panel2}; border: 1px solid ${C.hair}; border-radius: 5px; font: 14px ${MONO}; color: ${C.ink}; ${extra}">`;
const select = (id, opts) => `<select id="${id}" style="height: 33px; width: 100%; padding: 0 10px; background: ${C.panel2}; border: 1px solid ${C.hair}; border-radius: 5px; font: 14px ${UI}; color: ${C.ink}">${opts.map((o) => `<option>${o}</option>`).join('')}</select>`;
const eyebrow = (t) => `<div style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: ${C.ink3}">${t}</div>`;
const paneLabel = (t) => `<div style="font-size: 10.5px; letter-spacing: 1.26px; text-transform: uppercase; color: ${C.ink4}">${t}</div>`;
const sr = (t, id) => `<label for="${id}" style="position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0)">${t}</label>`;

// ---- file wrapper ----
const HELMET = `<helmet>
<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&amp;family=JetBrains+Mono:wght@400;500;600&amp;family=Space+Grotesk:wght@500;600&amp;display=swap" rel="stylesheet">
<style>
body{margin:0}
a{color:#c39afc;text-decoration:none}a:hover{color:#dee0e2}
::-webkit-scrollbar{width:9px;height:9px}
::-webkit-scrollbar-thumb{background:#444548;border-radius:6px;border:2px solid transparent;background-clip:padding-box}
::-webkit-scrollbar-track{background:transparent}
</style>
</helmet>`;
const file = (title, w, h, body) => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
${HELMET}
${body}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":${w},"height":${h}}}'>
class Component extends DCLogic {
renderVals() {
return {};
}
}
</script>
</body>
</html>
`;
const write = (name, title, w, h, body) => fs.writeFileSync(path.join(out, name), file(title, w, h, body));

// ---- spec page template (ADE-00…14) ----
const STAGE = `background-color: ${C.bg}; background-image: linear-gradient(rgba(255, 255, 255, 0.02) 1px, transparent 1px), linear-gradient(90deg, rgba(255, 255, 255, 0.02) 1px, transparent 1px); background-size: 34px 34px; color: ${C.ink}; font-family: ${UI}; font-size: 14px; letter-spacing: -0.14px; -webkit-font-smoothing: antialiased`;
const spec = (h, inner) => `<div style="width: 1440px; min-height: ${h}px; box-sizing: border-box; padding: 0 162px 72px; ${STAGE}">${inner}</div>`;
const section = (n, title, intro, cols, cards, first = false) => `<section style="padding-top: ${first ? 58 : 58}px">
<div style="color: ${C.ink4}; font-size: 12px; letter-spacing: 2.64px; text-transform: uppercase">${n}</div>
<h2 style="margin: 9px 0 0; font-size: 28px; font-weight: 600; letter-spacing: -0.56px">${title}</h2>
<p style="margin: 11px 0 0; max-width: 654px; color: ${C.ink2}; line-height: 24.5px; text-wrap: pretty">${intro}</p>
<div style="margin-top: 26px; display: grid; gap: 14px; grid-template-columns: repeat(${cols}, minmax(0, 1fr))">${cards.join('')}</div>
</section>`;
const card = (lbl, specimen, caption = '', extra = '') => `<div style="padding: 18px; background: ${C.panel}; border: 1px solid ${C.hair}; border-radius: 12px; display: flex; flex-direction: column; gap: 14px; min-width: 0; ${extra}">
<div style="color: ${C.ink3}; font-size: 10.5px; letter-spacing: 1.68px; text-transform: uppercase">${lbl}</div>
${specimen}
${caption ? `<div style="color: ${C.ink3}; font-size: 13px; line-height: 22.1px">${caption}</div>` : ''}
</div>`;
const principle = (title, text) => `<div style="padding: 18px; background: ${C.panel}; border: 1px solid ${C.hair}; border-radius: 12px; display: flex; flex-direction: column; gap: 14px; min-width: 0"><span style="color: ${C.aink}; font-size: 10.5px; letter-spacing: 1.68px; text-transform: uppercase">principle</span><strong style="font-size: 18px; font-weight: 600">${title}</strong><span style="color: ${C.ink2}; font-size: 13px; line-height: 22.1px">${text}</span></div>`;
const cover = (h, eyebrowT, h1, p, chips) => spec(h, `<header style="padding: 74px 0 60px; display: flex; flex-direction: column; gap: 22px">
<div style="color: ${C.ink4}; font-size: 12px; letter-spacing: 2.64px; text-transform: uppercase">${eyebrowT}</div>
<div style="display: flex; align-items: center; gap: 22px">${mark(72)}<h1 style="margin: 0; max-width: 700px; font-size: 48px; font-weight: 600; line-height: 50.4px; letter-spacing: -1.44px">${h1}</h1></div>
<p style="margin: 11px 0 0; max-width: 654px; color: ${C.ink2}; line-height: 24.5px; text-wrap: pretty">${p}</p>
<div style="display: flex; flex-wrap: wrap; gap: 8px">${chips.map(([i, t]) => chip(`${ic(i, 15)}${t}`)).join('')}</div>
</header>`);
const grad = (t) => `<span style="background-image: linear-gradient(100deg, #a855f7, #22d3ee); background-clip: text; -webkit-background-clip: text; color: transparent">${t}</span>`;

// ---- Cloud web shell (ADE shell adapted to the browser) ----
const NAV = [['machine', 'Machines'], ['sessions', 'Sessions'], ['layers', 'Extensions & agents'], ['gear', 'Settings']];
const MACHINES = [['narut-desktop', C.live, false, '2'], ['cloud-orrery-1', C.attn, false, '1'], ['build-box', null, true, '']];
const navRow = (icon, text, active, href = '#') => `<a href="${href}" style="display: flex; align-items: center; gap: 9px; padding: 7px 9px; border-radius: 8px; border: 1px solid ${active ? C.hair2 : 'transparent'}; background: ${active ? C.panel3 : 'transparent'}; color: ${active ? C.ink : C.ink2}; font-weight: ${active ? 600 : 400}; position: relative">${active ? `<span style="position: absolute; left: -8px; top: 7px; bottom: 7px; width: 2.5px; border-radius: 3px; background: ${C.accent}"></span>` : ''}${ic(icon, 15, active ? C.aink : 'currentColor')}${text.replace('&', '&amp;')}</a>`;
const HREF = { Machines: 'CloudApp-01-Machines.dc.html', Sessions: 'CloudApp-02-Session.dc.html', 'Extensions & agents': 'CloudApp-03-Extensions.dc.html', Settings: '#' };
const sidebar = (activeNav, activeSession) => `<aside aria-label="Navigation" style="width: 252px; flex-shrink: 0; box-sizing: border-box; background: ${C.panel}; border-right: 1px solid ${C.hair}; padding: 12px 8px 12px 16px; display: flex; flex-direction: column; gap: 4px; overflow: hidden">
${NAV.map(([i, t]) => navRow(i, t, t === activeNav, HREF[t])).join('\n')}
<div style="margin: 18px 0 6px 9px">${eyebrow('Machines')}</div>
${MACHINES.map(([n, hue, off, s]) => `<a href="CloudApp-01-Machines.dc.html" style="display: flex; align-items: center; gap: 9px; padding: 6px 9px; border-radius: 8px; color: ${off ? C.ink3 : C.ink2}">${dot(hue, off)}<span style="flex: 1; min-width: 0">${n}</span>${s ? badge(s) : `<span style="font-size: 12px; color: ${C.ink4}">offline</span>`}</a>`).join('\n')}
<div style="margin: 18px 0 6px 9px">${eyebrow('Sessions')}</div>
${[['api-refactor', C.attn, 'waiting'], ['docs-platform', C.live, '4m 12s'], ['kouji-ui-tabs', C.add, 'done']].map(([n, hue, t]) => `<a href="CloudApp-02-Session.dc.html" style="margin: 1px 0; padding: 6px 10px 7px; border-radius: 8px; display: flex; flex-direction: column; gap: 3px; background: ${n === activeSession ? C.panel3 : 'transparent'}; border: 1px solid ${n === activeSession ? C.hair2 : 'transparent'}"><span style="display: flex; align-items: center; gap: 8px; color: ${C.ink}; font-weight: 500">${dot(hue)}${n}</span><span style="padding-left: 16px; font: 12px ${MONO}; color: ${C.ink4}">${t}</span></a>`).join('\n')}
<a href="CloudApp-04-Add-machine.dc.html" style="margin-top: auto; display: flex; align-items: center; gap: 9px; padding: 7px 9px; border-radius: 8px; color: ${C.ink3}">${ic('plus', 15)}Add a machine</a>
</aside>`;
const topbar = (crumb) => `<header style="display: flex; align-items: stretch; height: 44px; flex-shrink: 0; background: ${C.panel}; border-bottom: 1px solid ${C.hair}">
<div style="width: 252px; box-sizing: border-box; display: flex; align-items: center; gap: 11px; padding: 0 14px; border-right: 1px solid ${C.hair}">${mark(24)}<span style="font-size: 16px; font-weight: 600"><span style="color: ${C.aink}">O</span>rrery</span><span style="font-size: 12px; color: ${C.ink3}">Cloud</span></div>
<div style="flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; padding: 0 14px; color: ${C.ink3}; font-size: 13px">${crumb}</div>
<div style="display: flex; align-items: center; gap: 10px; padding: 0 12px">
<button style="height: 26px; display: inline-flex; align-items: center; gap: 8px; padding: 0 10px; border-radius: 5px; border: 1px solid ${C.hair}; background: ${C.panel2}; color: ${C.ink3}; font: 13px ${UI}">${ic('search', 13)}Search machines, sessions${kbd('Ctrl K')}</button>
<a href="CloudApp-02-Session.dc.html" style="height: 26px; display: inline-flex; align-items: center; gap: 6px; padding: 0 9px; border-radius: 999px; border: 1px solid ${soft(C.attn, 45)}; background: ${soft(C.attn, 12)}; color: ${C.attn}; font-size: 13px">${dot(C.attn)}Needs you · 1</a>
<div style="display: flex; height: 30px; border: 1px solid ${C.hair}; border-radius: 5px; background: ${C.panel2}; overflow: hidden">
<button aria-label="Notifications" style="display: grid; place-items: center; min-width: 32px; padding: 0 9px; border: 0; border-right: 1px solid ${C.hair}; background: transparent; color: ${C.ink2}">${ic('bell', 15)}</button>
<button aria-label="Settings" style="display: grid; place-items: center; min-width: 32px; padding: 0 9px; border: 0; background: transparent; color: ${C.ink2}">${ic('gear', 15)}</button>
</div>
<button aria-label="Account" style="width: 28px; height: 28px; border-radius: 50%; border: 1px solid ${C.hair2}; background: ${C.panel3}; color: ${C.ink}; font: 600 11px ${UI}">ND</button>
</div>
</header>`;
const statusbar = (extra = '') => `<footer style="height: 24px; flex-shrink: 0; display: flex; align-items: center; gap: 14px; padding: 0 14px; background: ${C.panel}; border-top: 1px solid ${C.hair}; color: ${C.ink3}; font-size: 12px; white-space: nowrap">
<span style="display: flex; align-items: center; gap: 5px">${dot(C.live)}relay connected</span><span style="color: ${C.ink4}">·</span>
<span style="display: flex; align-items: center; gap: 5px">${ic('relay', 11)}self-hosted · relay.example.dev</span><span style="color: ${C.ink4}">·</span>
<span style="font-family: ${MONO}; font-variant-numeric: tabular-nums">2 of 3 machines online</span>${extra}
<span style="margin-left: auto; display: flex; align-items: center; gap: 5px">Pro <span style="color: ${C.ink4}">·</span> <span style="font-family: ${MONO}">1/5</span> cloud machines <span style="color: ${C.ink4}">·</span> <span style="font-family: ${MONO}">orrery 0.25.0</span></span>
</footer>`;
const app = (crumb, nav, session, main) => `<div style="width: 1440px; height: 908px; box-sizing: border-box; display: flex; flex-direction: column; background: ${C.bg}; color: ${C.ink}; font-family: ${UI}; font-size: 14px; letter-spacing: -0.14px; -webkit-font-smoothing: antialiased; overflow: hidden">
${topbar(crumb)}
<div style="flex: 1; min-height: 0; display: flex">${sidebar(nav, session)}<main style="flex: 1; min-width: 0; overflow: auto; display: flex; flex-direction: column">${main}</main></div>
${statusbar()}
</div>`;
const crumb = (...parts) => parts.map((p, i) => i === parts.length - 1 ? `<span style="color: ${C.ink}">${p}</span>` : `<span>${p}</span><span style="color: ${C.ink4}">/</span>`).join('');
const pageHead = (title, sub, actions = '') => `<div style="display: flex; flex-wrap: wrap; align-items: flex-end; gap: 16px; padding: 24px 28px 18px; border-bottom: 1px solid ${C.hair}"><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 6px"><h1 style="margin: 0; font-size: 20px; font-weight: 500; letter-spacing: -0.4px">${title}</h1><p style="margin: 0; color: ${C.ink3}; font-size: 13px">${sub}</p></div><div style="display: flex; gap: 8px">${actions}</div></div>`;

// ---- Cloud components (shared by spec + screens) ----
const machineCard = (name, hue, off, kind, rows, actions, state) => `<article style="padding: 18px; background: ${C.panel}; border: 1px solid ${C.hair}; border-radius: 12px; display: flex; flex-direction: column; gap: 14px; min-width: 0">
<div style="display: flex; align-items: center; gap: 9px">${dot(hue, off)}<b style="font-weight: 500; font-size: 14px; color: ${off ? C.ink2 : C.ink}">${name}</b>${kind ? chip(kind, 'font-size: 12px') : ''}<span style="margin-left: auto; font-size: 12px; color: ${off ? C.ink4 : hue}">${state}</span></div>
<div style="display: grid; grid-template-columns: 92px minmax(0, 1fr); gap: 7px 10px; font-size: 13px">${rows.map(([k, v, mono]) => `<span style="color: ${C.ink3}">${k}</span><span style="color: ${off ? C.ink3 : C.ink2}; ${mono ? `font: 12px ${MONO}` : ''}">${v}</span>`).join('')}</div>
${actions ? `<div style="display: flex; gap: 8px; margin-top: auto">${actions}</div>` : ''}
</article>`;
const needsYou = (compact = false) => `<a href="CloudApp-02-Session.dc.html" style="display: flex; flex-wrap: wrap; align-items: center; gap: 12px; padding: ${compact ? '10px 12px' : '12px 14px'}; border-radius: 8px; border: 1px solid ${soft(C.attn, 45)}; background: ${soft(C.attn, 12)}; color: ${C.ink}">
${dot(C.attn)}<span style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: ${C.attn}">Needs you</span>
<span style="flex: 1 1 260px; min-width: 0"><b style="font-weight: 500">api-refactor</b> on cloud-orrery-1 wants to run <span style="font: 13px ${MONO}; color: ${C.attn}">pnpm install</span></span>
<span style="color: ${C.ink3}; font-size: 12px">40s ago · also on your phone</span>
<span style="${BTN}; border: 1px solid transparent; background: ${C.fill}; color: ${C.on}">Review</span></a>`;
const consentCard = () => `<section aria-label="Permission request" style="border: 1px solid ${soft(C.attn, 45)}; border-radius: 12px; background: ${C.panel}; overflow: hidden">
<div style="display: flex; align-items: center; gap: 9px; padding: 10px 14px; background: ${soft(C.attn, 12)}; border-bottom: 1px solid ${soft(C.attn, 30)}">${ic('shield', 15, C.attn)}<span style="font-size: 12px; letter-spacing: 1.44px; text-transform: uppercase; color: ${C.attn}">Run a command?</span><span style="margin-left: auto; font-size: 12px; color: ${C.ink3}">first answer wins · asked in ADE, phone</span></div>
<div style="padding: 14px; display: flex; flex-direction: column; gap: 12px">
<div style="padding: 10px 12px; border-radius: 5px; background: #0d0e10; border: 1px solid ${C.hair}; font: 13px/18px ${MONO}"><span style="color: ${C.ink4}">$</span> pnpm install<div style="color: ${C.ink4}; font-size: 12px">cwd /work/orrery · network registry.npmjs.org</div></div>
<div style="display: flex; flex-wrap: wrap; gap: 8px; align-items: center">${btn.primary('Allow once', 'check')}${btn.secondary('Always in this repo')}${btn.danger('Deny', 'x')}<span style="margin-left: auto; display: flex; gap: 6px; align-items: center; color: ${C.ink4}; font-size: 12px">${kbd('Y')} ${kbd('A')} ${kbd('N')}</span></div>
</div></section>`;
const configRow = (name, ver, desc, key, on, changed = false) => `<div style="display: flex; align-items: center; gap: 14px; padding: 12px 16px; border-bottom: 1px solid ${C.hair}; ${changed ? `background: ${soft(C.accent, 12)}` : ''}">
<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px"><div style="display: flex; align-items: center; gap: 8px"><b style="font-weight: 500">${name}</b><span style="font: 12px ${MONO}; color: ${C.ink4}">${ver}</span>${changed ? tag('changed') : ''}</div><span style="font-size: 13px; color: ${C.ink3}">${desc}</span><span style="font: 12px ${MONO}; color: ${C.ink4}">${key}</span></div>
${toggle(on, `${name} enabled`)}</div>`;
const diff = () => `<pre style="margin: 0; padding: 10px 12px; border-radius: 5px; background: #0d0e10; border: 1px solid ${C.hair}; font: 13px/18px ${MONO}; color: ${C.ink2}; overflow-x: auto"><span style="color: ${C.ink4}"> [extensions.web-search]</span>
<span style="color: #ef8a95; background: ${soft(C.del, 10)}">-enabled = false</span>
<span style="color: #7fd7a5; background: ${soft(C.add, 10)}">+enabled = true</span></pre>`;
const planMeter = (used, total, labelT) => `<div style="display: flex; flex-direction: column; gap: 6px"><div style="display: flex; font-size: 13px"><span style="color: ${C.ink2}">${labelT}</span><span style="margin-left: auto; font-family: ${MONO}; color: ${C.ink}">${used}/${total}</span></div><div style="height: 4px; border-radius: 999px; background: ${C.panel3}"><div style="width: ${(used / total) * 100}%; height: 4px; border-radius: 999px; background: ${C.accent}"></div></div></div>`;
const deviceCode = () => `<div style="display: flex; align-items: center; gap: 8px">${sr('Device code', 'dc-code')}<input id="dc-code" value="KQ7M-4TXP" style="width: 150px; height: 34px; box-sizing: border-box; padding: 7px 10px; background: ${C.panel2}; border: 1px solid ${C.accent}; border-radius: 5px; font: 500 15px ${MONO}; letter-spacing: .12em; color: ${C.ink}">${btn.primary('Approve')}</div>`;
const sessionRow = (name, machine, agent, hue, state, where, last) => `<tr style="border-top: 1px solid ${C.hair}"><td style="padding: 0 16px; height: 30px"><a href="CloudApp-02-Session.dc.html" style="display: flex; align-items: center; gap: 8px; color: ${C.ink}; font-weight: 500">${dot(hue)}${name}</a></td><td style="padding: 0 8px; color: ${C.ink2}">${machine}</td><td style="padding: 0 8px; font: 12px ${MONO}; color: ${C.ink2}">${agent}</td><td style="padding: 0 8px; color: ${hue}">${state}</td><td style="padding: 0 8px; color: ${C.ink3}">${where}</td><td style="padding: 0 16px; text-align: right; font: 12px ${MONO}; color: ${C.ink4}">${last}</td></tr>`;


export { C, soft, MONO, UI, mark, P, ic, dot, BTN, btn, chip, tag, badge, kbd, code, toggle, label, input, select, eyebrow, paneLabel, sr, HELMET, write, STAGE, grad, out, designDir };
