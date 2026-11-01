/**
 * `orrery-mark`: an animation definition the host sent (decision 0043), drawn
 * through `@getorrery/anim/browser` — the SVG frame as an `<img>`, at the
 * state's own fps, held still under `prefers-reduced-motion`, glyphs in mono.
 * No mark logic here: any definition draws.
 *
 * Before the definition arrives (or from a host that sends none), a dot
 * pulses in the state's colour; nothing claims to be the mark.
 */

import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  booleanAttribute,
  effect,
  inject,
  input,
  numberAttribute,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { AnimPlayer, type AnimFrame, chooseBrowser, svgDataUrl } from "@getorrery/anim/browser";
import type { AnimDef } from "@getorrery/protocol";

function reducedMotion(): boolean {
  return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}

@Component({
  selector: "orrery-mark",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    role: "img",
    "[attr.aria-label]": "label()",
    "[attr.data-state]": "state()",
    "[style.width.px]": "size()",
    "[style.height.px]": "size()",
  },
  template: `
    @if (def()) {
      @if (glyph() !== null) {
        <span class="glyph">{{ glyph() }}</span>
      } @else {
        <img #img alt="" [width]="size()" [height]="size()" />
      }
    } @else {
      <span class="dot" [attr.data-state]="state()"></span>
    }
  `,
  styles: [
    `
      :host { display: inline-grid; place-items: center; flex-shrink: 0; }
      img { display: block; width: 100%; height: 100%; }
      .glyph { font: 12px var(--font-mono); color: var(--accent-ink); line-height: 1; }
      .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--sem-live); animation: oc-pulse 1.4s ease-in-out infinite; }
      .dot[data-state="idle"], .dot[data-state="done"] { background: var(--ink-4); animation: none; }
      .dot[data-state="waiting"] { background: var(--sem-attn); }
      .dot[data-state="error"] { background: var(--sem-del); }
      @keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
    `,
  ],
})
export class OrreryMarkComponent {
  /** The definition, from the store's `anims`. */
  readonly def = input<AnimDef | undefined>(undefined);
  /** `idle`, `loading`, `thinking`, `executing`, `waiting`, `done`, `error`. */
  readonly state = input<string>("idle");
  readonly theme = input<string>("graphite");
  readonly size = input(16, { transform: numberAttribute });
  readonly mono = input(false, { transform: booleanAttribute });
  readonly label = input("Orrery");

  protected readonly glyph = signal<string | null>(null);
  private readonly img = viewChild<ElementRef<HTMLImageElement>>("img");
  private player: AnimPlayer | null = null;
  private playerDef: AnimDef | null = null;
  private lastSvg: string | null = null;

  constructor() {
    inject(DestroyRef).onDestroy(() => this.player?.destroy());
    effect(() => {
      const def = this.def();
      const state = this.state();
      const theme = this.theme();
      const mono = this.mono();
      untracked(() => this.sync(def, state, theme, mono));
    });
    // The <img> exists only after the view renders: paint the frame then.
    effect(() => {
      const el = this.img()?.nativeElement;
      if (el && this.lastSvg !== null) el.src = svgDataUrl(this.lastSvg);
    });
  }

  private sync(def: AnimDef | undefined, state: string, theme: string, mono: boolean): void {
    if (!def) {
      this.player?.destroy();
      this.player = null;
      this.playerDef = null;
      return;
    }
    if (this.player && this.playerDef === def) {
      this.player.setMode(chooseBrowser(mono));
      this.player.setTheme(theme);
      this.player.setState(state);
      return;
    }
    this.player?.destroy();
    this.playerDef = def;
    this.player = new AnimPlayer(def, state, (f) => this.paint(f), {
      theme,
      px: this.size(),
      mode: chooseBrowser(mono),
      still: reducedMotion(),
    });
  }

  private paint(f: AnimFrame): void {
    this.glyph.set(f.glyph);
    if (f.svg === null) return;
    this.lastSvg = f.svg;
    const el = this.img()?.nativeElement;
    if (el) el.src = svgDataUrl(f.svg);
  }
}
