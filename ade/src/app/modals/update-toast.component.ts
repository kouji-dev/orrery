import { OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { SettingsStore } from "../settings/settings.store";
import { VersionService } from "../shared/version.service";
import { KjButtonComponent, KjMuted, KjToastComponent } from "@kouji-ui/components";

/**
 * Bottom-center "update available" toast — the prominent, global warning that an
 * update is ready, complementing the card in Settings → Updates. Visible while
 * `updateForToast` has an offer (i.e. KNOWN and not yet silenced), and hidden
 * while the settings modal is open (the card shows the same thing there).
 * "Later" is the interruption's OFF switch and nothing else: it silences this
 * toast only — the nav dot and the Settings card both stay, so the update is
 * still installable where the dot points. "Install" runs the card's flow.
 *
 * Faithful port of the design's UpdateToast (design/app.html `.wn-toast`):
 * rocket tile · title/sub column · quiet "Later" + primary "Install". kj-toast
 * carries the toast semantics (role="status"); kj-button carries the two
 * actions — both repainted onto the design's exact geometry below.
 */
@Component({
  selector: "app-update-toast",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, KjButtonComponent, KjMuted, KjToastComponent],
  template: `
    <!-- ADE-12: accepting swaps the toast for the installer banner -->
    @if (!store.open() && !store.installing() && store.updateForToast(); as upd) {
      <div class="ut">
        <kj-toast>
          <div class="ut-row">
          <span class="ut-ic glyph-plate"><orr-icon name="rocket" /></span>
          <div class="ut-col">
            <h2 class="ut-t1">Update available · <b>v{{ upd.version }}</b></h2>
            <!-- no size segment: the updater metadata (UpdateInfo / UpdateHandle)
                 carries no content-length before the download starts -->
            <p class="ut-t2" kjMuted>from v{{ version.version() || '—' }}</p>
          </div>
          <div class="ut-act">
            <kj-button kjVariant="quiet" (click)="store.openWhatsNew()" title="See what's new">What's new</kj-button>
            <kj-button kjVariant="quiet" (click)="store.dismissUpdateToast()">Later</kj-button>
            <kj-button kjVariant="default" (click)="store.install()">
              <orr-icon name="stage" size="sm" />
              Install
            </kj-button>
          </div>
          </div>
        </kj-toast>
      </div>
    }
  `,
  styles: [
    `
      /* .ut pins the toast bottom-centre; the kj-toast inside is kouji's box as
         @orrery/styles draws it (.o-toast), .ut-row lays out its one line. */
      .ut {
        position: fixed; left: 50%; bottom: 46px; transform: translateX(-50%); z-index: 84;
        width: max-content; max-width: calc(100vw - 32px);
        animation: ut-rise 320ms cubic-bezier(0.2, 0.7, 0.2, 1);
      }
      .ut-row { display: flex; align-items: center; gap: 14px; }
      @keyframes ut-rise {
        from { transform: translate(-50%, 14px); }
        to { transform: translate(-50%, 0); }
      }
      /* .glyph-plate paints the tile; only the size and the design's --ui-line
         ring (the toast plate is a notch stronger than the settings one) are
         per-instance. */
      .ut-ic {
        flex: none; width: 34px; height: 34px;
        box-shadow: inset 0 0 0 1px var(--ui-line);
      }
      .ut-col { flex: 0 1 auto; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
      .ut-t1 { margin: 0; color: var(--ink); font-weight: var(--fw-medium); display: flex; align-items: center; gap: 7px; }
      .ut-t1 b { color: var(--ui-ink); font-weight: var(--fw-medium); font-variant-numeric: tabular-nums; }
      .ut-t2 { margin: 0; font-size: var(--fs-micro); font-variant-numeric: tabular-nums; }
      .ut-act { flex: none; display: flex; align-items: center; gap: 7px; }
    `,
  ],
})
export class UpdateToastComponent {
  readonly store = inject(SettingsStore);
  readonly version = inject(VersionService);

  pct(): number {
    return Math.round(this.store.installProgress() * 100);
  }
}
