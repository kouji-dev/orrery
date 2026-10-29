import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  afterNextRender,
  inject,
  signal,
} from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** True only inside the Tauri webview (false under a plain `ng serve` browser),
 *  so the controls degrade to no-ops instead of throwing when there's no window. */
function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

// Borderless-titlebar window controls — minimize, maximize/restore, close —
// driven straight off the Tauri window API (see capabilities/default.json for the
// granted permissions). Matches the ORCHESTRA design's WindowControls: 44px-wide
// `.o-btn--caption` cells (36×43), the close one `caption-close` (hover → red). The first
// cell is "Hide to tray": it hides the window (the `hide_to_tray` command); the tray icon
// (left click / Show) brings it back. Close still quits, as before.
@Component({
  imports: [],
  selector: "app-window-controls",
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div style="display:flex;align-items:stretch;height:100%;flex:none">
      <button type="button" class="o-btn o-btn--caption" title="Hide to tray" aria-label="Hide to tray" (click)="hideToTray()">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor"
          stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M3 3l18 18" />
          <path d="M10.6 10.7a2 2 0 002.7 2.8" />
          <path d="M9.4 5.2A9 9 0 0121 12a16 16 0 01-2.1 2.8M6.3 6.2A16 16 0 003 12a9 9 0 0011 6.4" />
        </svg>
      </button>

      <button type="button" class="o-btn o-btn--caption" title="Minimize" aria-label="Minimize" (click)="minimize()">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor"
          stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <path d="M6 12h12" />
        </svg>
      </button>

      <button type="button"
        class="o-btn o-btn--caption"
        [title]="maximized() ? 'Restore' : 'Maximize'"
        [attr.aria-label]="maximized() ? 'Restore' : 'Maximize'"
        (click)="toggleMaximize()"
      >
        @if (maximized()) {
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <rect x="8.5" y="8.5" width="9.5" height="9.5" rx="1.5" />
            <path d="M6 15.5V6h9.5" />
          </svg>
        } @else {
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <rect x="6" y="6" width="12" height="12" rx="1.5" />
          </svg>
        }
      </button>

      <button type="button" class="o-btn o-btn--caption-close" title="Close" aria-label="Close" (click)="close()">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor"
          stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <path d="M6 6l12 12M18 6L6 18" />
        </svg>
      </button>
    </div>
  `,
})
export class WindowControlsComponent {
  /** Maximized vs normal — flips the middle button between the square (maximize)
   *  and the offset-squares (restore) glyph, mirroring the design. */
  readonly maximized = signal(false);

  constructor() {
    const destroyRef = inject(DestroyRef);
    afterNextRender(async () => {
      if (!inTauri()) return;
      try {
        const w = getCurrentWindow();
        this.maximized.set(await w.isMaximized());
        // Tauri's resize event fires outside Angular. Under zoneless change
        // detection the signal write schedules CD by itself, so no zone hop.
        const unlisten = await w.onResized(async () => {
          this.maximized.set(await w.isMaximized());
        });
        destroyRef.onDestroy(() => unlisten());
      } catch {
        /* not in tauri / permission missing — controls stay inert */
      }
    });
  }

  /** Hide the window to the system tray (Rust `hide_to_tray`; refuses without a tray icon). */
  hideToTray() {
    if (inTauri()) void invoke("hide_to_tray").catch(() => undefined);
  }
  minimize() {
    if (inTauri()) void getCurrentWindow().minimize();
  }
  toggleMaximize() {
    if (inTauri()) void getCurrentWindow().toggleMaximize();
  }
  close() {
    if (inTauri()) void getCurrentWindow().close();
  }
}
