import { ChangeDetectionStrategy, Component, computed, inject, input } from "@angular/core";
import { mix } from "../utils";
import { VersionService } from "./version.service";

/** Version + channel tag, reading the singleton {@link VersionService} (T00).
 *
 *  - `pill` (top bar, beside the wordmark): a 17px rounded badge — mono `vX.Y.Z`,
 *    a hairline divider, the `DEV`/`BETA` tag — tinted by the channel colour
 *    (12% fill, 42% border).
 *  - `chip` (status bar): the bare version, then the tag as an `.o-badge --square`.
 *
 *  When the version is unknown (plain `ng serve`, no Tauri) only the tag shows. */
@Component({
  selector: "app-version-badge",
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[style.--vb-color]": "ver.color" },
  template: `
    @let v = ver.version();
    @if (variant() === "pill") {
      <span class="vb-pill" [title]="tooltip()">
        @if (v) {
          <span class="vb-v">v{{ v }}</span>
          <span class="vb-div"></span>
        }
        <span class="vb-tag">{{ ver.label }}</span>
      </span>
    } @else {
      <span [title]="tooltip()" class="vb-chip">
        @if (v) { <span>v{{ v }}</span> }
        <span class="o-badge o-badge--square vb-badge">{{ ver.label }}</span>
      </span>
    }
  `,
  styles: [
    `
      :host { display: inline-flex; }
      .vb-pill { display: inline-flex; align-items: center; gap: round(calc(5px * var(--density)), 1px); height: round(calc(17px * var(--density)), 1px); padding: 0 round(calc(7px * var(--density)), 1px); border-radius: var(--r-pill); border: 1px solid color-mix(in oklch, var(--vb-color), transparent 58%); background: color-mix(in oklch, var(--vb-color), transparent 88%); font-family: var(--font-mono); font-weight: var(--fw-medium); white-space: nowrap; cursor: pointer; }
      .vb-v { font-size: var(--fs-badge); color: var(--ink-2); }
      .vb-div { width: 1px; height: 9px; background: color-mix(in oklch, var(--vb-color), transparent 50%); }
      .vb-tag { font-size: var(--fs-micro); font-weight: var(--fw-strong); letter-spacing: 0.12em; text-transform: uppercase; color: var(--vb-color); }
      .vb-chip { display: inline-flex; align-items: center; gap: var(--sp-3); }
      .vb-badge { --t: var(--vb-color); }
    `,
  ],
})
export class VersionBadgeComponent {
  readonly ver = inject(VersionService);
  readonly variant = input<"pill" | "chip">("pill");

  /** color-mix helper for the channel tint (exposed to the template). */
  protected readonly mix = mix;

  readonly tooltip = computed(() => {
    const v = this.ver.version();
    return "Orrery" + (v ? " v" + v : "") + " · " + (this.ver.isDev ? "development build" : "production (beta)");
  });
}
