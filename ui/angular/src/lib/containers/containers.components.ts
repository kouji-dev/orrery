import { ChangeDetectionStrategy, Component, Directive, booleanAttribute, computed, contentChildren, input, numberAttribute, output } from "@angular/core";

import { OrrIconComponent } from "../icon/icon.component";
import { OrrKbdComponent } from "../status/kbd.component";

/** Marks content for a card's head, right-aligned (`<orr-pill orrCardActions …>`). */
@Directive({ selector: "[orrCardActions]", standalone: true })
export class OrrCardActionsDirective {}

/** Marks content for a card's foot. */
@Directive({ selector: "[orrCardFoot]", standalone: true })
export class OrrCardFootDirective {}

/** `<orr-card heading="Machine" icon="server">…</orr-card>`: a `--panel` card (`.o-card`). */
@Component({
  selector: "orr-card",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent],
  host: { class: "o-card", "[class.o-card--hover]": "hover()", "[attr.aria-selected]": "selected() ? 'true' : null" },
  template: `
    <header class="o-card__head" [hidden]="!heading() && !actions().length">
      @if (icon(); as i) { <orr-icon [name]="i" size="sm" /> }
      <span class="o-card__title">{{ heading() }}</span>
      <ng-content select="[orrCardActions]" />
    </header>
    <div class="o-card__body"><ng-content /></div>
    <footer class="o-card__foot" [hidden]="!foot().length"><ng-content select="[orrCardFoot]" /></footer>
  `,
})
export class OrrCardComponent {
  readonly heading = input("");
  readonly icon = input<string | null>(null);
  readonly selected = input(false, { transform: booleanAttribute });
  /** Hover ring for a clickable card. */
  readonly hover = input(false, { transform: booleanAttribute });
  protected readonly actions = contentChildren(OrrCardActionsDirective);
  protected readonly foot = contentChildren(OrrCardFootDirective);
}

/**
 * `<orr-row label="Density" config="ui.density" hint="…"><orr-seg …/></orr-row>`: one setting
 * (`.o-set-row`): label (`--ink`, medium), its config key (mono, `--ink-4`), the hint (`--ink-3`)
 * on the left; the control (projected) on the right, or under it with `wide`.
 */
@Component({
  selector: "orr-row",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "o-set-row", "[class.o-set-row--wide]": "wide()", "[class.o-set-row--dis]": "disabled()", "[attr.aria-disabled]": "disabled() ? 'true' : null" },
  template: `
    <div class="o-set-row__text">
      <span class="o-set-row__label">{{ label() }}@if (config()) {<span class="o-set-row__key">{{ config() }}</span>}</span>
      @if (hint()) { <span class="o-set-row__hint">{{ hint() }}</span> }
      <ng-content select="[orrRowHint]" />
    </div>
    <div class="o-set-row__ctl"><ng-content /></div>
  `,
})
export class OrrSettingRowComponent {
  readonly label = input.required<string>();
  readonly hint = input("");
  /** The `config.toml` key this setting writes (decision 0003: both routes, always). */
  readonly config = input("");
  readonly wide = input(false, { transform: booleanAttribute });
  readonly disabled = input(false, { transform: booleanAttribute });
}

/** `<orr-set-group heading="Appearance">…rows…</orr-set-group>`: a ruled settings section. */
@Component({
  selector: "orr-set-group",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "o-set-group", role: "group", "[attr.aria-label]": "heading() || null" },
  template: `@if (heading()) {<h3 class="o-set-group__head">{{ heading() }}</h3>}<ng-content />`,
})
export class OrrSettingGroupComponent {
  readonly heading = input("");
}

/** Marks the empty state's action buttons. */
@Directive({ selector: "[orrEmptyAction]", standalone: true })
export class OrrEmptyActionDirective {}

/**
 * `<orr-empty icon="layers" heading="No sessions">Start one from …</orr-empty>`: an empty state
 * (`.o-empty`) that says what to do; `line` is the one-row form inside a list.
 */
@Component({
  selector: "orr-empty",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent],
  host: { class: "o-empty", "[class.o-empty--line]": "line()", role: "status" },
  template: `
    @if (!line() && icon(); as i) { <span class="o-empty__ico"><orr-icon [name]="i" size="lg" /></span> }
    @if (!line() && heading()) { <span class="o-empty__title">{{ heading() }}</span> }
    <span class="o-empty__body"><ng-content /></span>
    <span class="o-empty__action" [hidden]="!action().length"><ng-content select="[orrEmptyAction]" /></span>
  `,
})
export class OrrEmptyComponent {
  readonly icon = input<string | null>(null);
  readonly heading = input("");
  readonly line = input(false, { transform: booleanAttribute });
  protected readonly action = contentChildren(OrrEmptyActionDirective);
}

/** `<orr-skeleton [lines]="3" />`: shimmering placeholder lines (`.o-skel`); the last of several is shorter. */
@Component({
  selector: "orr-skeleton",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { role: "status", "[attr.aria-label]": "label()", style: "display:block" },
  template: `@for (l of rows(); track $index) {<span class="o-skel o-skel--line" [class.o-skel--circle]="circle()" [style.width]="w() || null" [style.height]="h() || null"></span>}`,
})
export class OrrSkeletonComponent {
  readonly lines = input(1, { transform: numberAttribute });
  readonly w = input("");
  readonly h = input("");
  readonly circle = input(false, { transform: booleanAttribute });
  readonly label = input("Loading");
  readonly rows = computed(() => Array.from({ length: Math.max(1, this.lines() || 1) }));
}

/** `<orr-spinner size="sm" />`: the ring spinner (`.o-spin`) in `currentColor`. */
@Component({
  selector: "orr-spinner",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { role: "status", "[class]": "cls()", "[attr.aria-label]": "label()" },
  template: "",
})
export class OrrSpinnerComponent {
  readonly size = input<"sm" | "md" | "lg">("md");
  readonly label = input("Loading");
  readonly cls = computed(() => "o-spin" + (this.size() !== "md" ? " o-spin--" + this.size() : ""));
}

/**
 * `<orr-search-pill label="Search" keys="Ctrl K" (activate)="openPalette()" />`: the top-bar search
 * trigger (`.o-search-trigger`): icon, label, and the shortcut as an inline hint.
 */
@Component({
  selector: "orr-search-pill",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrKbdComponent],
  host: { style: "display:inline-flex" },
  template: `
    <button type="button" class="o-search-trigger" [attr.aria-label]="(label() || 'Search') + (keys() ? ' (' + keys() + ')' : '')" (click)="activate.emit()">
      <orr-icon [name]="icon()" size="sm" />
      @if (label()) { <span>{{ label() }}</span> }
      @if (keys()) { <orr-kbd [keys]="keys()" [inline]="true" /> }
    </button>
  `,
})
export class OrrSearchPillComponent {
  readonly label = input("Search");
  readonly keys = input("Ctrl K");
  readonly icon = input("search");
  readonly activate = output<void>();
}
