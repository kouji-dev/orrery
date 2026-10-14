import { OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, inject } from "@angular/core";

import { HarnessInstallService } from "./harness-install.service";

/**
 * Non-blocking strip above Agent mode's conversation, from the version check
 * run when the mode opens: "Update Orrery Harness (x → y)" with an Update
 * button, or "This ADE is too old for Orrery Harness y; update Orrery".
 * Never blocks: the harness that is there keeps working.
 */
@Component({
  selector: "app-harness-version-banner",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent],
  template: `
    @if (svc.banner(); as b) {
      <div class="hv" role="status" [attr.data-kind]="b.kind" data-testid="harness-version-banner">
        <orr-icon [name]="b.kind === 'update' ? 'download' : 'warn'" size="sm" />
        <span class="hv-text trunc">{{ b.text }}</span>
        @if (svc.busy()) {
          <span class="hv-note">Updating…</span>
        } @else if (b.kind === "update") {
          <button type="button" class="o-btn o-btn--outline o-btn--sm" data-testid="harness-update" (click)="svc.install()">Update</button>
        }
        @if (svc.error(); as e) { <span class="hv-err trunc" role="alert" [title]="e">{{ e }}</span> }
        <button type="button" class="o-btn o-btn--ghost o-btn--sm" aria-label="Dismiss" data-testid="harness-banner-dismiss" (click)="svc.dismissBanner()"><orr-icon name="x" size="sm" /></button>
      </div>
    }
  `,
  styles: [
    `
      :host { display: contents; }
      .hv { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-2) var(--sp-6); background: var(--panel); border-bottom: 1px solid var(--hair); color: var(--ink-2); font-size: var(--fs-badge); flex: none; min-width: 0; }
      .hv[data-kind="ade_too_old"] { color: var(--st-waiting); }
      .hv-text { flex: 1; min-width: 0; }
      .hv-note { color: var(--ink-3); }
      .hv-err { color: var(--sem-del); max-width: 40%; }
    `,
  ],
})
export class HarnessVersionBannerComponent {
  readonly svc = inject(HarnessInstallService);

  constructor() {
    void this.svc.verify();
  }
}
