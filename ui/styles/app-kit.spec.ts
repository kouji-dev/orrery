// The desktop app's kit (harness/clients/app/ui/sdk/ui.tsx) against this package: its palette and its scales.
// Its palette (`ds`, `palette` and their paper copies `LIGHT_DS`, `LIGHT`) is a hand copy of these tokens (UX C14). Each graphite entry names its token in a `// --name` comment; the
// paper copy has the same keys. This reads the source as text (ui.tsx imports nsh, which node cannot load) and checks
// every named value against tokens.json in both themes, so a token change that the app misses fails here.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import tokens from './tokens.json';

const src = readFileSync(new URL('../../harness/clients/app/ui/sdk/ui.tsx', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
/** The object literal that starts at `head`, up to its closing `};` at the start of a line. */
const block = (head: string) => {
  const i = src.indexOf(head);
  if (i < 0) throw new Error(`ui.tsx has no "${head}"`);
  return src.slice(i, src.indexOf('\n};', i));
};
const values = (b: string) => Object.fromEntries([...b.matchAll(/^\s*(\w+): "([^"]+)",/gm)].map((m) => [m[1]!, m[2]!]));
/** `key: "value", // --token`: the key, its graphite value and its token. */
const named = (b: string) => [...b.matchAll(/^\s*(\w+): "([^"]+)",\s*\/\/ --([\w-]+)/gm)].map((m) => [m[1]!, m[2]!, m[3]!] as const);
/** Tokens the comments name that tokens.json holds under another name. */
const AS: Record<string, string> = { 'ui-ring': 'ui-focus' };
type Theme = keyof typeof tokens;
const colour = (theme: Theme, name: string) => (tokens[theme] as Record<string, string>)[AS[name] ?? name];

/** The value is the token, or the token with an alpha (`--accent at 45%`: `#a855f773`). */
const matches = (value: string, token: string) => value.toLowerCase() === token.toLowerCase() || (value.length === 9 && value.toLowerCase().startsWith(token.toLowerCase()));

describe.each([
  ['ds', 'export const ds = {', 'const LIGHT_DS'],
  ['palette', 'export const palette = {', 'const LIGHT: typeof palette'],
] as const)('%s', (_name, darkHead, lightHead) => {
  const dark = named(block(darkHead));
  const light = values(block(lightHead));
  // A box shadow or another non-colour token (`--shadow`) is not in tokens.json: only colours are compared.
  const rows = dark.filter(([, v, t]) => v.startsWith('#') || colour('graphite', t) !== undefined);

  it('names its tokens', () => expect(rows.length).toBeGreaterThan(10));
  it.each(rows)('%s (graphite) is its token', (key, value, token) => {
    const want = colour('graphite', token);
    expect(want, `--${token} is not in tokens.json`).toBeDefined();
    expect(matches(value, want!), `${key}: ${value} vs --${token} ${want}`).toBe(true);
  });
  it.each(rows)('%s (paper) is its token', (key, _value, token) => {
    const want = colour('paper', token);
    const got = light[key];
    expect(got, `the paper copy has no ${key}`).toBeDefined();
    expect(matches(got!, want!), `${key}: ${got} vs --${token} ${want}`).toBe(true);
  });
});

// The kit's scales (UX C13, C16, C18) are the board's: a size the app draws that the board does not have fails here.
const css = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');
/** `export const <name> … = { a: 1, b: 2 }` in ui.tsx, as numbers. */
const scale = (name: string) => {
  const m = src.match(new RegExp(`export const ${name}\\b[^=]*= \\{([^}]*)\\}`));
  if (!m) throw new Error(`ui.tsx has no ${name}`);
  return Object.fromEntries([...m[1]!.matchAll(/(\w+): (\d+(?:\.\d+)?)/g)].map((x) => [x[1]!, Number(x[2])]));
};

describe('the kit draws the board\'s sizes', () => {
  it('Modal: sm, md and lg are .o-dialog--sm, --md and --lg', () => {
    const w = scale('MODAL_W');
    const board = (s: string) => Number(css('./components.css').match(new RegExp(`\\.o-dialog--${s} \\{ width: (\\d+)px`))?.[1]);
    expect(w).toEqual({ sm: board('sm'), md: board('md'), lg: board('lg') });
  });

  it('every font size is a step of --fs-*', () => {
    const steps = new Set([...css('./tokens.css').matchAll(/--fs-[\w-]+:\s+round\(calc\((\d+(?:\.\d+)?)px \* var\(--fs-scale\)\)/g)].map((m) => Number(m[1])));
    for (const [k, v] of Object.entries(scale('fs'))) expect(steps.has(v), `fs.${k} = ${v}`).toBe(true);
  });

  it('every radius is an --r-* or the key chip\'s 4', () => {
    const steps = new Set([4, ...[...css('./tokens.css').matchAll(/--r-[\w-]+: (\d+)px/g)].map((m) => Number(m[1]))]);
    for (const [k, v] of Object.entries(scale('radius'))) expect(steps.has(v), `radius.${k} = ${v}`).toBe(true);
  });

  it('IconButton: md and lg are --ctl-h and --ctl-h-lg, sm is still a 24-point target', () => {
    const m = src.match(/const ICON_BTN[^=]*= \{ sm: \{ box: (\d+), icon: \d+ \}, md: \{ box: (\d+), icon: \d+ \}, lg: \{ box: (\d+)/);
    expect(m, 'ui.tsx has no ICON_BTN').toBeTruthy();
    const ctl = (s: string) => Number(css('./tokens.css').match(new RegExp(`--ctl-h${s}:\\s+round\\(calc\\((\\d+)px`))?.[1]);
    expect(Number(m![1])).toBeGreaterThanOrEqual(24);
    expect([Number(m![2]), Number(m![3])]).toEqual([ctl(''), ctl('-lg')]);
  });
});
