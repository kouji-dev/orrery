// node proto.mjs <designDir> <outProjectDir>
import fs from 'node:fs';
import path from 'node:path';
import { out } from './lib.mjs';
import { cloudApp } from './cloud-page.mjs';
import { phoneApp } from './phone-page.mjs';

const here = path.dirname(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, '$1'));
const cloudLogic = fs.readFileSync(path.join(here, 'cloud-logic.js'), 'utf8');
const shared = cloudLogic.slice(cloudLogic.indexOf('// <shared>'), cloudLogic.indexOf('// </shared>'));
const phoneLogic = fs.readFileSync(path.join(here, 'phone-logic.js'), 'utf8').replace('/*SHARED*/', shared);

const HELMET = `<helmet>
<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&amp;family=JetBrains+Mono:wght@400;500;600&amp;family=Space+Grotesk:wght@500;600&amp;display=swap" rel="stylesheet">
<style>
body{margin:0}
a{color:#c39afc;text-decoration:none}a:hover{color:#dee0e2}
button:focus-visible,input:focus-visible,select:focus-visible,textarea:focus-visible{outline:none;box-shadow:0 0 0 3px rgba(168,85,247,.16);border-color:#a855f7}
::-webkit-scrollbar{width:9px;height:9px}
::-webkit-scrollbar-thumb{background:#444548;border-radius:6px;border:2px solid transparent;background-clip:padding-box}
::-webkit-scrollbar-track{background:transparent}
@keyframes pulse{0%,100%{opacity:1}50%{opacity:.55}}
@keyframes blink{50%{opacity:0}}
@keyframes rise{0%{transform:translateY(7px)}100%{transform:none}}
@keyframes draw{to{stroke-dashoffset:0}}
@keyframes bootpulse{0%,100%{opacity:.9}50%{opacity:.55}}
@media (prefers-reduced-motion: reduce){*{animation:none!important;transition:none!important}}
</style>
</helmet>`;

const props = (w, h, starts, def) => JSON.stringify({ start: { editor: 'enum', options: starts, default: def, section: 'Prototype' }, still: { editor: 'boolean', default: false, section: 'Prototype' }, $preview: { width: w, height: h } });
const file = (title, body, dataProps, logic) => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
${HELMET}
${body.replace(/<sc-if value="\{\{(hasPal|selHasSessions)\}\}" hint-placeholder-val="\{\{ true \}\}"><\/sc-if>/g, '')}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='${dataProps}'>
${logic}
</script>
</body>
</html>
`;

const CLOUD_STARTS = ['machines', 'machine', 'session', 'details', 'pushconsent', 'answered', 'extensions', 'agents', 'providers', 'permissions', 'add', 'provisioning', 'settings', 'palette', 'newsession'];
const PHONE_STARTS = ['boot', 'home', 'push', 'consent', 'waiting', 'details', 'pushconsent', 'answered', 'chat', 'info', 'commands', 'newsession', 'machines', 'machine', 'settings'];

fs.writeFileSync(path.join(out, 'CloudApp-00-Prototype.dc.html'), file('Orrery Cloud — prototype', cloudApp, props(1440, 908, CLOUD_STARTS, 'machines'), cloudLogic));
fs.writeFileSync(path.join(out, 'PhoneApp-00-Prototype.dc.html'), file('Orrery phone — prototype', phoneApp, props(390, 844, PHONE_STARTS, 'boot'), phoneLogic));

// state boards: the prototype mounted at a start, frozen
const boards = [];
const importer = (fileName, title, comp, start, w, h) => {
  fs.writeFileSync(path.join(out, fileName), `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
${HELMET}
<div style="width: ${w}px; height: ${h}px; overflow: hidden"><dc-import name="${comp}" start="${start}" still="{{ true }}" hint-size="${w}px,${h}px"></dc-import></div>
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
`);
  boards.push(fileName);
};
const cloudBoards = [
  ['CloudApp-01-Machines', 'machines', 'Machines'], ['CloudApp-02-Machine-detail', 'machine', 'Machine details'], ['CloudApp-03-Session', 'session', 'Session · needs you'],
  ['CloudApp-04-Session-details', 'details', 'Session · details open'], ['CloudApp-05-Session-push', 'pushconsent', 'Session · tests pass, asks to push'], ['CloudApp-06-Session-done', 'answered', 'Session · pushed, PR open'],
  ['CloudApp-07-Extensions', 'extensions', 'Extensions · pending change'], ['CloudApp-08-Agents', 'agents', 'Agents'], ['CloudApp-09-Providers', 'providers', 'Providers · configured centrally'], ['CloudApp-10-Permissions', 'permissions', 'Permissions · commit and push'],
  ['CloudApp-11-Add-machine', 'add', 'Add a machine · create an instance'], ['CloudApp-12-Provisioning', 'provisioning', 'Creating an instance'], ['CloudApp-13-Settings', 'settings', 'Settings · instances and billing'], ['CloudApp-14-Search', 'palette', 'Search Ctrl K'], ['CloudApp-15-New-session', 'newsession', 'New session · repo first'],
];
const phoneBoards = [
  ['PhoneApp-01-Boot', 'boot', 'Boot'], ['PhoneApp-02-Home', 'home', 'Home'], ['PhoneApp-03-Push', 'push', 'Push arrives'], ['PhoneApp-04-Consent', 'consent', 'Consent sheet'],
  ['PhoneApp-05-Chat-waiting', 'waiting', 'Chat · waiting on you'], ['PhoneApp-06-Chat-details', 'details', 'Chat · details open'], ['PhoneApp-07-Push-consent', 'pushconsent', 'Consent · push and open a PR'], ['PhoneApp-15-Chat-done', 'answered', 'Chat · pushed, PR open'],
  ['PhoneApp-08-Chat-running', 'chat', 'Chat · running'], ['PhoneApp-09-Session-info', 'info', 'Session info'], ['PhoneApp-10-Commands', 'commands', 'Slash commands'],
  ['PhoneApp-11-New-session', 'newsession', 'New session'], ['PhoneApp-12-Machines', 'machines', 'Machines'], ['PhoneApp-13-Machine', 'machine', 'Machine'], ['PhoneApp-14-Settings', 'settings', 'Settings'],
];
cloudBoards.forEach(([f, s, t]) => importer(f + '.dc.html', 'Orrery Cloud — ' + t, 'CloudApp-00-Prototype', s, 1440, 908));
phoneBoards.forEach(([f, s, t]) => importer(f + '.dc.html', 'Orrery phone — ' + t, 'PhoneApp-00-Prototype', s, 390, 844));
fs.writeFileSync(path.join(out, 'boards.json'), JSON.stringify({ cloud: cloudBoards, phone: phoneBoards }, null, 1));

import { check } from './check.mjs';
check('cloud', cloudApp, cloudLogic, CLOUD_STARTS);
check('phone', phoneApp, phoneLogic, PHONE_STARTS);
