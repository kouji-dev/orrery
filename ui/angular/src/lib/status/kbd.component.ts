import { ChangeDetectionStrategy, Component, ElementRef, afterNextRender, computed, inject, input, signal } from "@angular/core";

/** `"Ctrl K"`, `"Ctrl+K"` or `["Ctrl", "K"]` → one key per cap. A lone `+` stays a key. */
export function splitKeys(keys: string | readonly string[]): string[] {
  if (Array.isArray(keys)) return keys.filter(Boolean);
  return String(keys)
    .trim()
    .split(/\s+|\+(?=.)/)
    .filter(Boolean);
}

/**
 * What makes a shortcut a hint inside a control rather than a standalone key: the controls of the
 * system (and kouji's) in which `.o-kbd` turns quiet (no border, no ground, mono 11, `--ink-3`).
 */
export const KBD_INLINE_CONTEXT =
  "button, a, [role=button], [role=menuitem], [role=option], [role=tab], kj-button, .kj-button, .o-btn, .o-search-trigger, " +
  ".o-menu__item, .o-palette__item, .o-input-wrap, .o-chip, .o-pill, .o-tab, .o-seg__opt, .o-item";

/**
 * `<orr-kbd keys="Ctrl K" />`: keyboard keys (`.o-kbd`). Standalone it draws boxed caps; inside a
 * control (button, menu item, search pill, chip, tab, input) it is a quiet inline hint on its own
 * (`.o-kbd--inline`). `inline` forces either form; `size="md"` is the 14 px top-bar cap.
 */
@Component({
  selector: "orr-kbd",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[class]": "cls()", "[attr.aria-label]": "label()" },
  template: `@for (k of caps(); track $index) {<kbd class="o-kbd__key">{{ k }}</kbd>}`,
})
export class OrrKbdComponent {
  readonly keys = input.required<string | readonly string[]>();
  /** `true` / `false` force the form; unset follows the context. */
  readonly inline = input<boolean | undefined>(undefined);
  readonly size = input<"sm" | "md">("sm");

  readonly caps = computed(() => splitKeys(this.keys()));
  readonly label = computed(() => this.caps().join("+"));
  /** Whether the host sits inside a control (read once the host is in the DOM). */
  readonly inControl = signal(false);
  readonly isInline = computed(() => this.inline() ?? this.inControl());
  readonly cls = computed(() => "o-kbd" + (this.isInline() ? " o-kbd--inline" : this.size() === "md" ? " o-kbd--md" : ""));

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    afterNextRender(() => this.inControl.set(!!host.parentElement?.closest(KBD_INLINE_CONTEXT)));
  }
}
