import { ChangeDetectionStrategy, Component, ElementRef, booleanAttribute, effect, inject, input } from "@angular/core";

import { OrrLogo } from "./logo-art";

export type OrrLogoName = "monogram" | "eccentric" | "rings" | "parallel" | "stencil";
export type OrrLogoType = "default" | "pixel";
/** Aliases work too: blocked, needs, executing, working, boot, queued, waiting-for-you, spinner. */
export type OrrLogoState =
  | "static" | "idle" | "thinking" | "running" | "needs-you" | "waiting" | "done" | "error" | "offline" | "loading" | "loader"
  | (string & {});

/**
 * The mark every app draws unless an `<orr-logo>` says otherwise: switch it here, once, and every
 * front end follows (the design's `OrrLogo.fallback` / `<html data-logo>`).
 */
export const ORRERY_LOGO: { logo: OrrLogoName; type: OrrLogoType } = { logo: "monogram", type: "default" };

/** The design system's `<orr-logo>` styles, verbatim. */
const CSS =
  ":host{display:inline-flex;align-items:center;vertical-align:middle;line-height:1} :host([wordmark]){display:inline;vertical-align:baseline;line-height:inherit}" +
  " .m{display:inline-block;flex:none;position:relative} .m svg{display:block;width:100%;height:100%;overflow:visible}" +
  " .plate{border-radius:22%;background:var(--brand-plate,#090a0f);display:inline-flex;align-items:center;justify-content:center}" +
  " .w{display:inline;white-space:nowrap;font:inherit} .w .m{display:inline-block;width:.6em;height:.6em;vertical-align:-.035em;margin:0 .035em 0 .03em}" +
  " .pw{display:inline-block;vertical-align:-.16em;color:currentColor}";

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const warned = new Set<string>();
const warnOnce = (k: string, m: string) => { if (!warned.has(k)) { warned.add(k); console.warn(m); } };

export interface LogoOptions {
  logo?: string;
  type?: string;
  state?: string;
  size?: number | "fill";
  wordmark?: boolean;
  plate?: boolean;
  label?: string;
  color?: string | null;
  light?: boolean;
  /** The extensions finish: painted with the level colours (or `color`) under the light-streak texture. Vector only. */
  shader?: boolean;
}

/** The shadow-root markup of one `<orr-logo>`: the design's render, as a function. */
export function logoMarkup(o: LogoOptions): string {
  let logo = o.logo || ORRERY_LOGO.logo;
  if (!OrrLogo.LOGOS.includes(logo)) {
    warnOnce("logo:" + logo, `[orr-logo] logo="${logo}" is not a logo. Use one of: ${OrrLogo.LOGOS.join(", ")}.`);
    logo = ORRERY_LOGO.logo;
  }
  let type = (o.type || ORRERY_LOGO.type).toLowerCase();
  if (type !== "default" && type !== "pixel") {
    warnOnce("type:" + type, `[orr-logo] type="${type}" is unknown. Use default or pixel.`);
    type = "default";
  }
  const state = OrrLogo.state(o.state), light = !!o.light, color = o.color || null;
  const label = o.label || "Orrery" + (state === "static" ? "" : " · " + state);
  const fill = o.size === "fill", size = fill ? 0 : (o.size as number) || 24;
  const box = (k: number) => (fill ? `width:${k * 100}%;height:${k * 100}%` : `width:${(size * k).toFixed(1)}px;height:${(size * k).toFixed(1)}px`);
  let html: string;
  if (o.wordmark && type === "pixel") {
    const w = OrrLogo.word(logo, state, light, color), u = 0.053; // one font pixel = 0.053em, so the O is one x-height
    html = `<style>${w.css}</style><span class="pw" role="img" aria-label="${esc(label)}" style="width:${(w.W * u).toFixed(3)}em;height:${(w.H * u).toFixed(3)}em"><svg viewBox="0 0 ${w.W} ${w.H}" width="100%" height="100%">${w.svg}</svg></span>`;
  } else {
    const d = OrrLogo.draw(logo, state, type, light, color, !!o.shader, undefined);
    if (o.wordmark) {
      html = `<style>${d.css}</style><span class="w" role="img" aria-label="${esc(label)}"><span class="m"><svg viewBox="26 26 148 148" fill="none"><defs>${d.defs}</defs>${d.body}</svg></span><span aria-hidden="true">rrery</span></span>`;
    } else {
      const svg = `<svg viewBox="0 0 200 200" fill="none" role="img" aria-label="${esc(label)}"><defs>${d.defs}</defs>${d.body}</svg>`;
      html = `<style>${d.css}</style>` + (o.plate
        ? `<span class="m plate" style="${box(1)}"><span class="m" style="${box(0.78)}">${svg}</span></span>`
        : `<span class="m" style="${box(1)}">${svg}</span>`);
    }
  }
  return `<style>${CSS}</style>` + html;
}

/** A mask's content animates on its own clock in Chrome, so a planet and the gap cut around it drift apart: give every animation in the mark one start time, two frames after render. */
export function syncMotion(root: { getAnimations?: () => Animation[] }): void {
  if (typeof requestAnimationFrame === "undefined" || typeof document === "undefined" || !root.getAnimations || !document.timeline) return;
  requestAnimationFrame(() => requestAnimationFrame(() => {
    const t0 = document.timeline.currentTime;
    for (const a of root.getAnimations!()) { try { a.startTime = t0; } catch { /* not timeline-bound */ } }
  }));
}

/**
 * `<orr-logo>`: the Orrery mark in every agent state, as vector or pixel art, the same generator as
 * the design (`scripts/design/sync-logo.mjs`). `wordmark` writes "Orrery" with the mark as its O;
 * `plate` is the app-icon form; `size="fill"` fills the parent; `shader` paints it with the extensions
 * colour field. Which mark: `logo`, else ORRERY_LOGO.
 */
@Component({
  selector: "orr-logo",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[attr.wordmark]": "wordmark() ? '' : null" },
  template: "",
})
export class OrrLogoComponent {
  readonly logo = input<OrrLogoName | undefined>(undefined);
  readonly type = input<OrrLogoType | undefined>(undefined);
  readonly state = input<OrrLogoState>("static");
  /** px, or "fill"; a wordmark without a size takes the surrounding font size. */
  readonly size = input<number | "fill" | undefined, unknown>(undefined, {
    transform: (v: unknown) => (v === "fill" ? "fill" : v == null || v === "" ? undefined : Number(v)),
  });
  readonly wordmark = input(false, { transform: booleanAttribute });
  readonly plate = input(false, { transform: booleanAttribute });
  readonly label = input("");
  /** Tints the brand states instead of the gradient. */
  readonly color = input<string | null>(null);
  /** Paper surfaces; unset, the nearest `data-theme` ancestor decides ("paper" = light). */
  readonly light = input<boolean | undefined>(undefined);
  /** The extensions finish: every level's colour (or `color`) under the light-streak texture. Vector only. */
  readonly shader = input(false, { transform: booleanAttribute });

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    const root = host.attachShadow({ mode: "open" });
    effect(() => {
      const size = this.size();
      host.style.fontSize = this.wordmark() && typeof size === "number" ? `${size}px` : "";
      if (size === "fill") host.style.display = host.style.display || "inline-block";
      const light = this.light() ?? host.closest("[data-theme]")?.getAttribute("data-theme") === "paper";
      root.innerHTML = logoMarkup({
        logo: this.logo(), type: this.type(), state: this.state(), size, wordmark: this.wordmark(),
        plate: this.plate(), label: this.label(), color: this.color(), light, shader: this.shader(),
      });
      syncMotion(root);
    });
  }
}
