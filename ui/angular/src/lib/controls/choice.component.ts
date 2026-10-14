import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  booleanAttribute,
  computed,
  contentChildren,
  forwardRef,
  inject,
  input,
  model,
  numberAttribute,
} from "@angular/core";

/**
 * `<orr-choices [(value)]="where" label="Run on"><orr-choice value="desk">…</orr-choice></orr-choices>`:
 * a radio group drawn as cards (`.o-choices > .o-choice[aria-checked]`, CloudApp-00 "Run on"). `card` is the
 * stacked size card (`.o-choice--card`: title row, spec, note on `--panel-2`; selected = accent border + ring).
 * The whole card is the radio: click or Space picks it; ← → ↑ ↓ Home End move and pick, roving focus.
 * `columns` sets the grid (default 2). Content is the card's own: `.o-choice__text`, `__title`, `__sub` help.
 */
@Component({
  selector: "orr-choices",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    class: "o-choices",
    role: "radiogroup",
    "[class.o-choices--card]": "card()",
    "[attr.aria-label]": "label() || null",
    "[style.--n]": "columns()",
    "(keydown)": "onKey($event)",
  },
  template: `<ng-content />`,
})
export class OrrChoicesComponent {
  readonly value = model<string | null>(null);
  readonly label = input("");
  readonly columns = input(2, { transform: numberAttribute });
  /** The stacked card form (the instance sizes). */
  readonly card = input(false, { transform: booleanAttribute });
  readonly disabled = input(false, { transform: booleanAttribute });

  private readonly options = contentChildren(forwardRef(() => OrrChoiceComponent), { descendants: true });
  /** The option that holds the tab stop: the chosen one, else the first enabled. */
  readonly tabStop = computed(() => {
    const opts = this.options().filter((o) => !o.off());
    return (opts.find((o) => o.value() === this.value()) ?? opts[0])?.value() ?? null;
  });

  pick(v: string): void {
    if (this.disabled()) return;
    this.value.set(v);
  }

  protected onKey(e: KeyboardEvent): void {
    const opts = this.options().filter((o) => !o.off());
    if (!opts.length) return;
    const at = opts.findIndex((o) => o.host.nativeElement === document.activeElement);
    let i: number;
    switch (e.key) {
      case "ArrowRight":
      case "ArrowDown":
        i = at < 0 ? 0 : (at + 1) % opts.length;
        break;
      case "ArrowLeft":
      case "ArrowUp":
        i = at < 0 ? 0 : (at - 1 + opts.length) % opts.length;
        break;
      case "Home":
        i = 0;
        break;
      case "End":
        i = opts.length - 1;
        break;
      default:
        return;
    }
    e.preventDefault();
    const o = opts[i]!;
    this.pick(o.value());
    o.host.nativeElement.focus();
  }
}

/** One card of `<orr-choices>`: `value`, `disabled`; the content is the card. */
@Component({
  selector: "orr-choice",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    class: "o-choice",
    role: "radio",
    "[class.o-choice--card]": "group.card()",
    "[attr.aria-checked]": "checked()",
    "[attr.aria-disabled]": "off() || null",
    "[attr.tabindex]": "off() ? -1 : group.tabStop() === value() ? 0 : -1",
    "(click)": "choose()",
    "(keydown.space)": "$event.preventDefault(); choose()",
    "(keydown.enter)": "$event.preventDefault(); choose()",
  },
  template: `<ng-content />`,
})
export class OrrChoiceComponent {
  readonly value = input.required<string>();
  readonly disabled = input(false, { transform: booleanAttribute });

  protected readonly group = inject(OrrChoicesComponent);
  readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  readonly checked = computed(() => this.group.value() === this.value());
  readonly off = computed(() => this.disabled() || this.group.disabled());

  protected choose(): void {
    if (this.off()) return;
    this.group.pick(this.value());
  }
}
