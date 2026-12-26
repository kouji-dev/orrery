import { ChangeDetectionStrategy, Component, ElementRef, inject, input, output, signal } from "@angular/core";

/**
 * `<orr-pane-resizer side="right" [width]="w" (widthChange)="w = $event" (reset)="w = 300" />`: the drag
 * handle on a side column's inner edge (the desktop app's `app-pane-resizer`, shared). It owns the gesture only;
 * the host keeps the width. `side` is where the column sits: a right-hand column grows as the pointer
 * moves left. ← → nudge it by 16px, double-click asks for the host's default.
 */
@Component({
  selector: "orr-pane-resizer",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `<span class="grip"></span>`,
  host: {
    class: "orr-pane-resizer",
    "[class.dragging]": "dragging()",
    role: "separator",
    "aria-orientation": "vertical",
    "[attr.aria-valuenow]": "width()",
    "[attr.aria-valuemin]": "min()",
    "[attr.aria-valuemax]": "max()",
    "[attr.aria-label]": "label()",
    tabindex: "0",
    title: "Drag to resize · double-click to reset",
    "(pointerdown)": "startDrag($event)",
    "(dblclick)": "reset.emit()",
    "(keydown.arrowLeft)": "nudge(-16, $event)",
    "(keydown.arrowRight)": "nudge(16, $event)",
  },
  styles: [
    `
      :host { position: relative; flex: 0 0 5px; margin: 0 -2px; z-index: 2; cursor: col-resize; display: grid; place-items: center; touch-action: none; }
      .grip { width: 1px; height: 100%; background: transparent; transition: background 0.13s ease; }
      :host(:hover) .grip, :host(:focus-visible) .grip, :host(.dragging) .grip { width: 2px; background: var(--accent); }
      :host(:focus-visible) { outline: none; }
    `,
  ],
})
export class OrrPaneResizerComponent {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  /** The column's width in px: a drag starts from it. */
  readonly width = input.required<number>();
  readonly min = input(220);
  readonly max = input(640);
  /** Where the column sits beside the handle. */
  readonly side = input<"left" | "right">("left");
  readonly label = input("Resize the panel");

  /** The clamped width, on every pointer move and nudge. */
  readonly widthChange = output<number>();
  /** Double-click: the host's default. */
  readonly reset = output<void>();

  readonly dragging = signal(false);

  startDrag(ev: PointerEvent): void {
    if (ev.button !== 0) return;
    ev.preventDefault();
    this.dragging.set(true);
    const body = document.body.style;
    const before = { cursor: body.cursor, select: body.userSelect };
    body.cursor = "col-resize";
    body.userSelect = "none";
    const startX = ev.clientX;
    const startW = this.width();
    const dir = this.side() === "right" ? -1 : 1;
    this.host.setPointerCapture?.(ev.pointerId);
    const move = (e: PointerEvent) => this.emit(startW + dir * (e.clientX - startX));
    const up = (e: PointerEvent) => {
      this.dragging.set(false);
      body.cursor = before.cursor;
      body.userSelect = before.select;
      this.host.releasePointerCapture?.(e.pointerId);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  /** The keyboard route: ← → move the edge, whichever side the column is on. */
  nudge(by: number, ev: Event): void {
    ev.preventDefault();
    this.emit(this.width() + (this.side() === "right" ? -by : by));
  }

  private emit(next: number): void {
    this.widthChange.emit(Math.min(this.max(), Math.max(this.min(), Math.round(next))));
  }
}
