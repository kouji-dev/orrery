import { ChangeDetectionStrategy, Component, inject, Injectable, signal } from "@angular/core";
import { KjButtonComponent, KjDialogRef, KjDialogService } from "@kouji-ui/components";
import { OrrDialogFootDirective, OrrDialogShellComponent } from "@orrery/ui";

/** What the unsaved-changes guard shows and does. One shape for the tab-close
 *  guard (top bar) and the file-tab guard (pane header). */
export interface UnsavedGuardRequest {
  /** Dirty files, in the order shown (the first six; the rest are counted). */
  paths: string[];
  /** The question under the list. */
  note: string;
  /** Left-most danger button ("Discard all", "Discard"). */
  discardLabel: string;
  /** Primary button ("Save all & close", "Save", "Save all"). */
  saveLabel: string;
  onSave: () => void;
  onDiscard: () => void;
  /** Cancel, ×, Esc or a click on the scrim. */
  onCancel: () => void;
}

export type UnsavedGuardChoice = "save" | "discard" | "cancel";

/**
 * The unsaved-changes guard: `orr-dialog-shell` size sm, danger tone, opened
 * through kouji's dialog service (scrim, focus trap, Esc, role=alertdialog).
 * Buttons: Discard (far left, danger) · Cancel (outline) · Save (primary).
 */
@Component({
  selector: "app-unsaved-guard-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrDialogShellComponent, OrrDialogFootDirective, KjButtonComponent],
  host: { role: "alertdialog", "aria-modal": "true", "aria-label": "Unsaved changes", "data-testid": "unsaved-guard" },
  template: `
    @if (req(); as r) {
      <orr-dialog-shell heading="Unsaved changes" icon="alert" tone="danger" size="sm">
        <div>
          @for (p of r.paths.slice(0, 6); track p) {
            <div class="ug-path">{{ p }}</div>
          }
          @if (r.paths.length > 6) {
            <div class="ug-path">…and {{ r.paths.length - 6 }} more</div>
          }
        </div>
        <span>{{ r.note }}</span>
        <kj-button orrDialogFoot kjVariant="danger" style="margin-right:auto" (click)="pick('discard')">{{ r.discardLabel }}</kj-button>
        <kj-button orrDialogFoot kjVariant="outline" (click)="pick('cancel')">Cancel</kj-button>
        <kj-button orrDialogFoot kjVariant="default" (click)="pick('save')">{{ r.saveLabel }}</kj-button>
      </orr-dialog-shell>
    }
  `,
  styles: [`.ug-path { font-family: var(--font-mono); color: var(--ink-2); overflow-wrap: anywhere; }`],
})
export class UnsavedGuardDialogComponent {
  private readonly ref = inject<KjDialogRef<UnsavedGuardDialogComponent, UnsavedGuardChoice>>(KjDialogRef, { optional: true });
  readonly req = signal<UnsavedGuardRequest | null>(null);

  bind(r: UnsavedGuardRequest): void {
    this.req.set(r);
  }

  pick(choice: UnsavedGuardChoice): void {
    this.ref?.close(choice);
  }
}

/** Opens the guard and routes the answer to the request's callbacks. */
@Injectable({ providedIn: "root" })
export class UnsavedGuardService {
  private readonly dialog = inject(KjDialogService);
  private open: KjDialogRef<UnsavedGuardDialogComponent, UnsavedGuardChoice> | null = null;

  ask(r: UnsavedGuardRequest): void {
    this.open?.close("cancel");
    const ref = this.dialog.open<UnsavedGuardDialogComponent, UnsavedGuardChoice>(UnsavedGuardDialogComponent, { alert: true });
    this.open = ref;
    ref.instance.bind(r);
    void ref.result.then((choice) => {
      if (this.open === ref) this.open = null;
      if (choice === "save") r.onSave();
      else if (choice === "discard") r.onDiscard();
      else r.onCancel();
    });
  }
}
