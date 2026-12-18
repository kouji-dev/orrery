// node --test scripts/release/installer.test.mjs
// Audit S19: the Windows installer deletes `extensions` only in a folder it installed into. Read, never run.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

const nsi = join(import.meta.dirname, '..', '..', 'harness', 'clients', 'desktop', 'packaging', 'windows', 'installer.nsi');
// Code lines only: comments and blank lines dropped, line numbers kept.
const lines = readFileSync(nsi, 'utf8')
  .split(/\r?\n/)
  .map((text, i) => ({ n: i + 1, text: text.trim() }))
  .filter((l) => l.text && !l.text.startsWith(';') && !l.text.startsWith('#'));

/** The lines of `Section "<name>"` … `SectionEnd` (or `Function <name>` … `FunctionEnd`). */
function block(open, close) {
  const start = lines.findIndex((l) => l.text === open);
  assert.ok(start >= 0, `${open} not found in installer.nsi`);
  const end = lines.findIndex((l, i) => i > start && l.text === close);
  return lines.slice(start + 1, end);
}

/** Each `RMDir /r` with the LogicLib `${If}` stack around it; a macro body starts its own stack. */
function rmdirs() {
  const found = [];
  let stack = [];
  for (const { n, text } of lines) {
    if (/^!macro\b/i.test(text) || /^!macroend\b/i.test(text)) stack = [];
    else if (/^\$\{(If|IfNot|Unless)\}/.test(text)) stack.push(/^\$\{If\}\s+\$Ours\s*==\s*1\s*$/.test(text) ? 'ours' : 'other');
    else if (/^\$\{(Else|ElseIf|ElseUnless)\}/.test(text)) stack[stack.length - 1] = 'other';
    else if (/^\$\{EndIf\}/.test(text)) {
      assert.ok(stack.length > 0, `installer.nsi:${n}: \${EndIf} without an \${If}`);
      stack.pop();
    } else if (/^RMDir\s+\/r\b/i.test(text)) found.push({ n, text, ours: stack.includes('ours') });
  }
  return found;
}

test('every `RMDir /r` of an extensions folder sits inside `${If} $Ours == 1`', () => {
  const ext = rmdirs().filter((r) => /extensions/i.test(r.text));
  assert.ok(ext.length >= 2, 'expected the install and the uninstall to clear `extensions`');
  for (const r of ext) assert.ok(r.ours, `installer.nsi:${r.n}: \`${r.text}\` runs in any folder: wrap it in \${If} $Ours == 1`);
});

test('the marker is written after the uninstaller', () => {
  const install = block('Section "Install"', 'SectionEnd');
  const uninstaller = install.findIndex((l) => /^WriteUninstaller\b/.test(l.text));
  const marker = install.findIndex((l) => /^FileOpen\s+\S+\s+"\$INSTDIR\\\$\{MARKER\}"\s+w\b/.test(l.text));
  assert.ok(uninstaller >= 0, 'WriteUninstaller is missing');
  assert.ok(marker > uninstaller, 'write the marker after WriteUninstaller: a failed install must not mark the folder ours');
});

test('the uninstaller deletes the marker', () => {
  const uninstall = block('Section "Uninstall"', 'SectionEnd');
  assert.ok(uninstall.some((l) => l.text === 'Delete "$INSTDIR\\${MARKER}"'), 'the uninstall must delete the marker');
});

test('`/R` still makes the install silent', () => {
  const init = block('Function .onInit', 'FunctionEnd');
  const at = init.findIndex((l) => /^\$\{GetOptions\}\s+\$R0\s+"\/R"/.test(l.text));
  assert.ok(at >= 0, '/R is no longer read');
  const end = init.findIndex((l, i) => i > at && /^\$\{EndIf\}/.test(l.text));
  const body = init.slice(at + 1, end).map((l) => l.text);
  assert.equal(body[0], '${IfNot} ${Errors}');
  assert.ok(body.includes('SetSilent silent'), '/R must set silent: the updater runs it between quit and relaunch');
});
