// WCAG contrast of the tokens the UX review (2026-12-17, C1 C10 C11) found too faint, in both themes.
// Text needs 4.5:1, a mark or a focus ring 3:1 (WCAG 1.4.3, 1.4.11). The desktop's palette (sdk/ui.tsx) copies these values.
import { describe, expect, it } from 'vitest';
import { tokens, type ThemeName, type TokenName } from './tokens';

const lum = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a: string, b: string) => {
  const [x, y] = [lum(a), lum(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
};
const themes = Object.keys(tokens) as ThemeName[];
const c = (theme: ThemeName, name: TokenName) => tokens[theme][name];
/** Where text sits: the window, a panel, a bar, a chip. */
const TEXT_GROUNDS: TokenName[] = ['bg', 'panel', 'panel-2', 'panel-3'];
/** Where a ring or a mark sits: those, a menu and a well. */
const MARK_GROUNDS: TokenName[] = [...TEXT_GROUNDS, 'elev', 'well'];
const SEM: TokenName[] = ['sem-add', 'sem-del', 'sem-attn', 'sem-change', 'sem-live'];

describe.each(themes)('%s', (theme) => {
  it.each(MARK_GROUNDS)('the focus ring is 3:1 on %s', (ground) => {
    expect(ratio(c(theme, 'ui-focus'), c(theme, ground))).toBeGreaterThanOrEqual(3);
  });

  it('a danger button\'s text is 4.5:1 on its fill', () => {
    expect(ratio(c(theme, 'on-solid'), c(theme, 'sem-del'))).toBeGreaterThanOrEqual(4.5);
  });

  it.each(TEXT_GROUNDS)('muted text is 4.5:1 on %s', (ground) => {
    expect(ratio(c(theme, 'ink-3'), c(theme, ground))).toBeGreaterThanOrEqual(4.5);
  });

  it.each(SEM)('%s reads as text on every text ground and as a mark on every ground', (sem) => {
    for (const g of TEXT_GROUNDS) expect(ratio(c(theme, sem), c(theme, g))).toBeGreaterThanOrEqual(4.5);
    for (const g of MARK_GROUNDS) expect(ratio(c(theme, sem), c(theme, g))).toBeGreaterThanOrEqual(3);
  });
});
