/**
 * The chat draws with the shared design system (decision 0010): every colour,
 * font and radius is an `@getorrery/styles` variable (`--panel`, `--ink`,
 * `--well` for code, `--sem-*`, …). The library defines no palette; the host
 * loads `@getorrery/styles` (or its `tokens.css`).
 *
 * `theme="inherit"` (the default) takes the page's theme. `graphite` and
 * `paper` pin one: the host element gets `data-theme`, which the shared
 * tokens resolve for everything inside it.
 */

import { themeName } from "@getorrery/styles/tokens";

/** Which tokens the chat draws with. */
export type ChatTheme = "inherit" | "graphite" | "paper";

/** The `data-theme` a chat theme puts on its host: none when it inherits. */
export function hostTheme(theme: ChatTheme): "graphite" | "paper" | null {
  return theme === "inherit" ? null : theme;
}

/**
 * The animation theme the mark draws in: a pinned theme; else the page's
 * (`pageTheme`: the closest `data-theme` above the chat); else the OS.
 */
export function animTheme(theme: ChatTheme, prefersDark: boolean, pageTheme?: string | null): "graphite" | "paper" {
  if (theme === "graphite" || theme === "paper") return theme;
  if (pageTheme) return themeName(pageTheme);
  return prefersDark ? "graphite" : "paper";
}

/** The closest `data-theme` at or above `el` (the page's theme, or a pinned one). */
export function pageTheme(el: Element | null | undefined): string | null {
  return el?.closest("[data-theme]")?.getAttribute("data-theme") ?? null;
}

/**
 * The `:host` block every root component of the library carries: the chat's
 * type on the shared fonts, its two keyframes, reduced motion. No colours of
 * its own (the tokens come from `@getorrery/styles`).
 */
export const TOKENS_CSS = `
:host {
  font-family: var(--font-ui);
  font-size: var(--fs-body, 14px);
  letter-spacing: -0.14px;
  color: var(--ink);
  -webkit-font-smoothing: antialiased;
}
@keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
@keyframes oc-blink { 50% { opacity: 0 } }
@media (prefers-reduced-motion: reduce) { :host *, :host *::before { animation: none !important; transition: none !important } }
`;
