import {
  ChangeDetectionStrategy,
  Component,
  computed,
  ElementRef,
  input,
  output,
  viewChild,
} from "@angular/core";
import { OrrKbdComponent } from "@orrery/ui";

/** Segments of `text` with matched chars flagged (fuzzy highlight rendering). */
export function fzSegments(text: string, idx: number[]): { t: string; hit: boolean }[] {
  if (!idx.length) return [{ t: text, hit: false }];
  const set = new Set(idx);
  const out: { t: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const hit = set.has(i);
    const last = out[out.length - 1];
    if (last && last.hit === hit) last.t += text[i];
    else out.push({ t: text[i], hit });
  }
  return out;
}

/** Modal chrome shared by every command overlay: the palette scrim
 *  (`.o-scrim--palette`) and box (`.o-palette`) from @orrery/styles, at the
 *  overlay's width; click-outside closes. Esc is each overlay's own key. */
@Component({
  selector: "app-overlay-shell",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [],
  template: `
    <div class="o-scrim o-scrim--palette" [style.padding-top]="top()" (mousedown)="onBackdrop($event)">
      <div
        #box
        class="o-palette"
        role="dialog"
        [attr.aria-label]="label()"
        [style.width]="cssWidth()"
        style="max-height:72vh"
      >
        <ng-content />
      </div>
    </div>
  `,
})
export class OverlayShellComponent {
  /** Nominal width in px at regular density. */
  readonly width = input(640);

  /**
   * Density-scaled width. A palette sized in frozen pixels keeps its box while
   * its contents grow with the type ramp, which is how the tweaks panel ended
   * up hiding its third option behind `overflow: hidden`. Scaling the box with
   * the same knob keeps the panel:text ratio constant at every density.
   */
  protected readonly cssWidth = computed(
    () => `round(calc(${this.width()}px * var(--density)), 1px)`,
  );
  readonly top = input("12vh");
  readonly label = input("");
  readonly closed = output<void>();
  private box = viewChild.required<ElementRef<HTMLElement>>("box");

  onBackdrop(e: MouseEvent) {
    if (!this.box().nativeElement.contains(e.target as Node)) this.closed.emit();
  }
}

/** Footer key strip (T03 `.o-palette__foot`: "↑↓ navigate · ⏎ open · esc close").
 *  Standalone keys, so they keep the boxed `.o-kbd`. */
@Component({
  imports: [OrrKbdComponent],
  selector: "app-overlay-footer",
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="o-palette__foot">
      @for (h of hints(); track h[0]) {
        <span class="ov-hint"><orr-kbd [keys]="[h[0]]" [inline]="false" />{{ h[1] }}</span>
      }
    </div>
  `,
  styles: [`.ov-hint { display: flex; align-items: center; gap: var(--sp-2); }`],
})
export class OverlayFooterComponent {
  readonly hints = input<[string, string][]>([]);
}
