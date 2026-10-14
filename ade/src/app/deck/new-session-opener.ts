import { Injectable, inject } from "@angular/core";
import { KjDialogService } from "@kouji-ui/components";

/**
 * Opens Agent mode's New session dialog over Agent mode (platform plan 09 B).
 * The dialog is loaded on first use: it reaches `@orrery/client`, which stays
 * out of the initial bundle.
 */
@Injectable({ providedIn: "root" })
export class NewSessionOpener {
  private readonly dialog = inject(KjDialogService);
  private open_ = false;

  async open(): Promise<void> {
    if (this.open_) return;
    this.open_ = true;
    try {
      const { NewSessionDialogComponent } = await import("../harness-chat/new-session-dialog.component");
      const ref = this.dialog.open(NewSessionDialogComponent);
      void ref.result.finally(() => (this.open_ = false));
    } catch (e) {
      this.open_ = false;
      throw e;
    }
  }
}
