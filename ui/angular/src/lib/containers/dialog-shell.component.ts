import {
  ChangeDetectionStrategy,
  Component,
  Directive,
  ElementRef,
  afterNextRender,
  booleanAttribute,
  contentChildren,
  inject,
  input,
  signal,
  output,
} from "@angular/core";
import { KjButtonComponent, KjDialogComponent, KjSheetComponent, KjSheetRef } from "@kouji-ui/components";
import { KjDialogRef } from "@kouji-ui/core";

import { OrrIconComponent } from "../icon/icon.component";

/** Marks content for the dialog / sheet head, right-aligned before the close button. */
@Directive({ selector: "[orrDialogActions]", standalone: true })
export class OrrDialogActionsDirective {}

/** Marks content drawn inline after the dialog title, on its row (e.g. the file and position of a review). */
@Directive({ selector: "[orrDialogTitle]", standalone: true })
export class OrrDialogTitleDirective {}

/** Marks content for the dialog / sheet foot (the actions row, right-aligned). */
@Directive({ selector: "[orrDialogFoot]", standalone: true })
export class OrrDialogFootDirective {}

let dialogSeq = 0;

/**
 * The dialog role an outer element already declares around `host` (a component that sets `role=dialog`
 * on its own host), named by `titleId` when it has no name; null when none does, and the shell's own
 * panel is the dialog. kouji's `KjDialogService` gives no element the role, so the panel carries it.
 */
export function outerDialog(host: HTMLElement, titleId: string): Element | null {
  const outer = host.parentElement?.closest("[role=dialog],[role=alertdialog]") ?? null;
  if (outer && !outer.hasAttribute("aria-label") && !outer.hasAttribute("aria-labelledby")) outer.setAttribute("aria-labelledby", titleId);
  return outer;
}

/** Why a shell closed itself: its × button. Esc and the scrim are kouji's overlay. */
export type DialogCloseReason = "button";

/**
 * The dialog panel (`.o-dialog`) inside kouji's `<kj-dialog-shell>`: head (icon, title + sub, your
 * `[orrDialogActions]` right-aligned, × at the far right), body, and `[orrDialogFoot]`. Open the
 * component that uses it with kouji's `KjDialogService.open(…)`; the overlay gives the scrim, Esc,
 * the focus trap and the return focus. × closes the `KjDialogRef` and emits `closed`.
 *
 * ```html
 * <orr-dialog-shell heading="New session" icon="plus" size="md" (closed)="…">
 *   <kj-button orrDialogActions kjVariant="ghost" kjSize="sm">Help</kj-button>
 *   …body…
 *   <kj-button orrDialogFoot kjVariant="outline">Cancel</kj-button>
 * </orr-dialog-shell>
 * ```
 */
@Component({
  selector: "orr-dialog-shell",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjDialogComponent, KjButtonComponent, OrrIconComponent],
  host: { style: "display:contents" },
  template: `
    <kj-dialog-shell>
      <div class="o-dialog o-dialog--{{ size() }}" [attr.role]="ownRole() ? (tone() === 'danger' ? 'alertdialog' : 'dialog') : null" [attr.aria-modal]="ownRole() ? 'true' : null" [attr.aria-labelledby]="titleId">
        <div class="o-dialog__head">
          @if (icon(); as i) {
            <span class="o-dialog__ico" [class.o-dialog__ico--danger]="tone() === 'danger'"><orr-icon [name]="i" size="sm" /></span>
          }
          <span style="flex:1;min-width:0;display:flex;flex-direction:column">
            @if (inline().length) {
              <span style="display:flex;align-items:baseline;gap:var(--sp-4);min-width:0;white-space:nowrap">
                <span class="o-dialog__title" style="flex:none" [id]="titleId">{{ heading() }}</span>
                <ng-content select="[orrDialogTitle]" />
              </span>
            } @else {
              <span class="o-dialog__title" [id]="titleId">{{ heading() }}</span>
            }
            @if (sub()) { <span class="o-dialog__sub">{{ sub() }}</span> }
          </span>
          <ng-content select="[orrDialogActions]" />
          @if (closable()) {
            <kj-button class="o-dialog__close" kjVariant="ghost" kjSize="icon" [kjAriaLabel]="closeLabel()" (click)="close()">
              <orr-icon name="x" size="sm" />
            </kj-button>
          }
        </div>
        <div class="o-dialog__body"><ng-content /></div>
        <div class="o-dialog__foot" [hidden]="!foot().length"><ng-content select="[orrDialogFoot]" /></div>
      </div>
    </kj-dialog-shell>
  `,
})
export class OrrDialogShellComponent {
  readonly heading = input("");
  readonly sub = input("");
  readonly icon = input<string | null>(null);
  readonly tone = input<"default" | "danger">("default");
  /** sm 480 · md 600 · lg 880 · xl 1200. */
  readonly size = input<"sm" | "md" | "lg" | "xl">("md");
  readonly closable = input(true, { transform: booleanAttribute });
  readonly closeLabel = input("Close");
  readonly closed = output<DialogCloseReason>();

  protected readonly foot = contentChildren(OrrDialogFootDirective);
  protected readonly inline = contentChildren(OrrDialogTitleDirective);
  protected readonly titleId = `orr-dialog-title-${(dialogSeq += 1)}`;
  /** The panel is the dialog (role, modal, name) unless an outer element already declares one. */
  protected readonly ownRole = signal(true);
  private readonly ref = inject(KjDialogRef, { optional: true });

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    afterNextRender(() => {
      if (outerDialog(host, this.titleId)) this.ownRole.set(false);
    });
  }

  /** Closes the kouji dialog this shell sits in (if any) and emits `closed`. */
  close(): void {
    this.closed.emit("button");
    this.ref?.close();
  }
}

/**
 * The phone bottom sheet (`.o-sheet`) inside kouji's `<kj-sheet-shell>`: grab handle, title, × at
 * thumb size, body, `[orrDialogFoot]` (buttons share the width). Open with kouji's `KjSheetService`.
 */
@Component({
  selector: "orr-sheet-shell",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjSheetComponent, KjButtonComponent, OrrIconComponent],
  host: { style: "display:contents" },
  template: `
    <kj-sheet-shell>
      <div class="o-sheet" role="dialog" aria-modal="true" [attr.aria-label]="heading() || null">
        <div class="o-sheet__head">
          <span class="o-sheet__title">{{ heading() }}</span>
          <ng-content select="[orrDialogActions]" />
          @if (closable()) {
            <kj-button kjVariant="ghost" kjSize="icon" style="width:var(--tap);height:var(--tap)" [kjAriaLabel]="closeLabel()" (click)="close()">
              <orr-icon name="x" size="md" />
            </kj-button>
          }
        </div>
        <div class="o-sheet__body"><ng-content /></div>
        <div class="o-sheet__foot" [hidden]="!foot().length"><ng-content select="[orrDialogFoot]" /></div>
      </div>
    </kj-sheet-shell>
  `,
})
export class OrrSheetShellComponent {
  readonly heading = input("");
  readonly closable = input(true, { transform: booleanAttribute });
  readonly closeLabel = input("Close");
  readonly closed = output<DialogCloseReason>();

  protected readonly foot = contentChildren(OrrDialogFootDirective);
  private readonly ref = inject(KjSheetRef, { optional: true });

  close(): void {
    this.closed.emit("button");
    this.ref?.close();
  }
}
