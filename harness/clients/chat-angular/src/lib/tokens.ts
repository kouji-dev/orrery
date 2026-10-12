/**
 * The design's tokens (`design/Tokens-1.dc.html`, `orrery-tokens.css`) as the
 * chat's own custom properties.
 *
 * `theme="inherit"` (the default) reads the host's tokens — the ADE's
 * `--panel`, `--ink`, `--accent` — and falls back to Graphite; `graphite` and
 * `paper` pin one. The kouji-ui tokens the chat's components read are mapped
 * onto the same values, so a kj-button in the consent card is the design's
 * button whether or not the host loaded a kouji-ui theme.
 */

const GRAPHITE = `
  --oc-bg: #121315; --oc-panel: #17181a; --oc-panel-2: #1d1e20; --oc-panel-3: #232427; --oc-elev: #2c2d30;
  --oc-hair: #353739; --oc-hair-2: #444548;
  --oc-ink: #dee0e2; --oc-ink-2: #b0b1b3; --oc-ink-3: #8a8b8c; --oc-ink-4: #68696b;
  --oc-accent: #a855f7; --oc-accent-fill: #b082f7; --oc-accent-on: #0d0d0f; --oc-accent-ink: #c39afc;
  --oc-add: #57c98a; --oc-del: #e06c7a; --oc-attn: #d9a441; --oc-change: #5e9cf5; --oc-live: #3fb6c4;
  --oc-code-add-ink: #7fd7a5; --oc-code-del-ink: #ef8a95; --oc-code-bg: #0d0e10;
  --oc-anim-theme: graphite;
  color-scheme: dark;
`;

const PAPER = `
  --oc-bg: #dedede; --oc-panel: #e8e8e8; --oc-panel-2: #f2f2f2; --oc-panel-3: #e4e4e4; --oc-elev: #f7f7f7;
  --oc-hair: #d1d1d1; --oc-hair-2: #bababa;
  --oc-ink: #3b3b3b; --oc-ink-2: #515151; --oc-ink-3: #6e6e6e; --oc-ink-4: #8c8c8c;
  --oc-accent: #8d4dcc; --oc-accent-fill: #752cb3; --oc-accent-on: #ffffff; --oc-accent-ink: #8d4dcc;
  --oc-add: #1e7d3e; --oc-del: #bf4240; --oc-attn: #996100; --oc-change: #1c6dc8; --oc-live: #00788b;
  --oc-code-add-ink: #146b33; --oc-code-del-ink: #a83234; --oc-code-bg: #e9e9e9;
  --oc-anim-theme: paper;
  color-scheme: light;
`;

/** The host's tokens when it has them (the ADE), Graphite when it does not. */
const INHERIT = `
  --oc-bg: var(--bg, #121315); --oc-panel: var(--panel, #17181a); --oc-panel-2: var(--panel-2, #1d1e20);
  --oc-panel-3: var(--panel-3, #232427); --oc-elev: var(--elev, #2c2d30);
  --oc-hair: var(--hair, #353739); --oc-hair-2: var(--hair-2, #444548);
  --oc-ink: var(--ink, #dee0e2); --oc-ink-2: var(--ink-2, #b0b1b3); --oc-ink-3: var(--ink-3, #8a8b8c); --oc-ink-4: var(--ink-4, #68696b);
  --oc-accent: var(--accent, #a855f7); --oc-accent-fill: var(--accent-fill, #b082f7);
  --oc-accent-on: var(--accent-on, #0d0d0f); --oc-accent-ink: var(--accent-ink, #c39afc);
  --oc-add: var(--sem-add, #57c98a); --oc-del: var(--sem-del, #e06c7a); --oc-attn: var(--sem-attn, #d9a441);
  --oc-change: var(--sem-change, #5e9cf5); --oc-live: var(--sem-live, #3fb6c4);
  --oc-code-add-ink: var(--code-add-ink, #7fd7a5); --oc-code-del-ink: var(--code-del-ink, #ef8a95);
  --oc-code-bg: color-mix(in oklch, var(--oc-panel), black 30%);
`;

const SHARED = `
  --oc-font-ui: 'Inter', ui-sans-serif, system-ui, -apple-system, sans-serif;
  --oc-font-mono: 'JetBrains Mono', ui-monospace, 'SF Mono', Menlo, monospace;
  --oc-r-sm: 5px; --oc-r-md: 8px; --oc-r-lg: 12px; --oc-r-pill: 999px;
  --oc-tool: #d98a5b;
  --kj-bg-primary: var(--oc-accent-fill); --kj-fg-on-primary: var(--oc-accent-on);
  --kj-bg-surface: var(--oc-panel-2); --kj-bg-body: var(--oc-panel); --kj-bg-field: var(--oc-panel-3);
  --kj-fg-default: var(--oc-ink); --kj-fg-muted: var(--oc-ink-3); --kj-border-default: var(--oc-hair);
  --kj-bg-danger: color-mix(in oklch, var(--oc-del), transparent 82%); --kj-fg-on-danger: var(--oc-del);
  --kj-bg-success: var(--oc-add); --kj-font-sans: var(--oc-font-ui); --kj-font-mono: var(--oc-font-mono);
  --kj-radius-field: var(--oc-r-sm); --kj-radius-box: var(--oc-r-md);
  font-family: var(--oc-font-ui);
  font-size: 14px;
  letter-spacing: -0.14px;
  color: var(--oc-ink);
  -webkit-font-smoothing: antialiased;
`;

/** The `:host` block every root component of the library carries. */
export const TOKENS_CSS = `
:host { ${INHERIT} ${SHARED} }
:host([data-orrery-theme="graphite"]) { ${GRAPHITE} }
:host([data-orrery-theme="paper"]) { ${PAPER} }
@keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
@keyframes oc-blink { 50% { opacity: 0 } }
@media (prefers-reduced-motion: reduce) { :host *, :host *::before { animation: none !important; transition: none !important } }
`;

/** Which tokens the chat draws with. */
export type ChatTheme = "inherit" | "graphite" | "paper";

/** The animation theme a chat theme draws the mark in. */
export function animTheme(theme: ChatTheme, prefersDark: boolean): "graphite" | "paper" {
  if (theme === "graphite" || theme === "paper") return theme;
  return prefersDark ? "graphite" : "paper";
}
