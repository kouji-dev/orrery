import { ChangeDetectionStrategy, Component, booleanAttribute, computed, input, model } from "@angular/core";
import { KjOptionComponent, KjOptionGroup, KjSelectComponent, KjTabComponent, KjTabListComponent, KjTabsComponent } from "@kouji-ui/components";

import { OrrIconComponent } from "../icon/icon.component";

export interface SelectOption {
  value: string;
  label: string;
}

/** A titled cluster of options (the `<optgroup>` role). */
export interface SelectGroup {
  label: string;
  options: (string | SelectOption)[];
  /** The heading folds and unfolds the group (Left / Right on the keyboard). */
  collapsible?: boolean;
  /** Starts folded; needs `collapsible`. */
  collapsed?: boolean;
}

export interface SelectRun {
  label: string | null;
  options: SelectOption[];
  collapsible?: boolean;
  collapsed?: boolean;
}

/** From this many options on, `searchable="auto"` shows the search field. */
export const SELECT_SEARCH_FROM = 8;

function isGroup(o: string | SelectOption | SelectGroup): o is SelectGroup {
  return typeof o !== "string" && "options" in o;
}

/** Strings, `{value, label}` pairs and groups, mixed, flattened into runs in their order. */
export function selectRuns(options: readonly (string | SelectOption | SelectGroup)[]): SelectRun[] {
  const toOption = (o: string | SelectOption): SelectOption => (typeof o === "string" ? { value: o, label: o } : o);
  const out: SelectRun[] = [];
  for (const o of options) {
    if (isGroup(o)) {
      out.push({ label: o.label, options: o.options.map(toOption), collapsible: !!o.collapsible, collapsed: !!o.collapsible && !!o.collapsed });
      continue;
    }
    const tail = out[out.length - 1];
    if (tail && tail.label === null) tail.options.push(toOption(o));
    else out.push({ label: null, options: [toOption(o)] });
  }
  return out;
}

/**
 * `<orr-select [(value)]="model" [options]="opts" />`: kouji's `<kj-select>` with Orrery's option
 * shapes (from the desktop app's `app-select`): strings, `{ value, label }` and `{ label, options }` groups.
 * A long list gets a search field (`searchable`, "auto" from SELECT_SEARCH_FROM options on);
 * a group with `collapsible` folds under its heading.
 */
@Component({
  selector: "orr-select",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjSelectComponent, KjOptionComponent, KjOptionGroup],
  template: `
    <kj-select [kjSize]="size()" [placeholder]="placeholder()" [disabled]="disabled()" [value]="value()" (valueChange)="value.set($any($event))"
      [kjSearchable]="search()" [kjSearchPlaceholder]="searchPlaceholder()" [kjDisplayWith]="displayWith()">
      <span kjSelectEmpty>{{ searchEmpty() }}</span>
      @for (g of runs(); track $index) {
        @if (g.label) {
          <kj-option-group [kjLabel]="g.label" [kjCollapsible]="!!g.collapsible" [kjCollapsed]="!!g.collapsed">
            @for (o of g.options; track o.value) {
              <kj-option [value]="o.value" [kjLabel]="o.label">{{ o.label }}</kj-option>
            }
          </kj-option-group>
        } @else {
          @for (o of g.options; track o.value) {
            <kj-option [value]="o.value" [kjLabel]="o.label">{{ o.label }}</kj-option>
          }
        }
      }
    </kj-select>
  `,
})
export class OrrSelectComponent {
  readonly value = model<string>("");
  readonly options = input<readonly (string | SelectOption | SelectGroup)[]>([]);
  readonly placeholder = input("Select…");
  readonly size = input<"xs" | "sm" | "md" | "lg">("sm");
  readonly disabled = input(false);
  /** A search field above the options: always, never, or "auto" (from SELECT_SEARCH_FROM options on). */
  readonly searchable = input<boolean | "auto">("auto");
  readonly searchPlaceholder = input("Search…");
  /** What the search shows when nothing matches, e.g. "No matching projects". */
  readonly searchEmpty = input("No matches");
  /** The closed select's text for a value no option has (an archived agent…); unset: the value itself. */
  readonly displayWith = input<((value: unknown) => string) | null>(null);
  readonly runs = computed(() => selectRuns(this.options()));
  protected readonly search = computed(() => {
    const s = this.searchable();
    return s === "auto" ? this.runs().reduce((n, g) => n + g.options.length, 0) >= SELECT_SEARCH_FROM : s;
  });
}

export interface SegOption {
  value: string;
  label: string;
  icon?: string;
  title?: string;
  disabled?: boolean;
}

/**
 * `<orr-seg [(value)]="mode" [options]="[{value:'tree',label:'Tree',icon:'git-branch'}, …]" />`:
 * a segmented switch, drawn by kouji's pill tabs, which @getorrery/styles draws as `.o-seg` (`size="xs"` is the in-pane `.tabs-xs` form).
 * `block` fills the row and shares it between the options (`.o-seg--block`); `size="tap"` is the phone's 36 px
 * option in body text (`.o-seg--tap`): `<orr-seg block size="tap" … />` is PhoneApp-14's Theme switch.
 */
@Component({
  selector: "orr-seg",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjTabsComponent, KjTabListComponent, KjTabComponent, OrrIconComponent],
  host: { "[style.display]": "block() ? 'flex' : 'inline-flex'", "[style.flex-shrink]": "0", "[style.min-width]": "block() ? '0' : null" },
  template: `
    <kj-tabs variant="pills" [class.tabs-xs]="size() === 'xs'" [class.seg-tap]="size() === 'tap'" [class.seg-block]="block()" [style.width]="block() ? '100%' : null" [value]="value()" (valueChange)="value.set($any($event))">
      <kj-tab-list [attr.aria-label]="label()">
        @for (o of options(); track o.value) {
          <kj-tab [value]="o.value" [disabled]="!!o.disabled" [attr.title]="o.title || null">
            @if (o.icon) { <orr-icon [name]="o.icon" size="sm" [color]="o.value === value() ? 'var(--ui-ink)' : null" /> }{{ o.label }}
            <!-- An icon-only option is named by its title: the tab itself, not only its tooltip wrapper. -->
            @if (!o.label && o.title) { <span class="sr-only">{{ o.title }}</span> }
          </kj-tab>
        }
      </kj-tab-list>
    </kj-tabs>
  `,
})
export class OrrSegComponent {
  readonly value = model<string>("");
  readonly options = input<readonly SegOption[]>([]);
  readonly label = input("");
  readonly size = input<"xs" | "sm" | "tap">("sm");
  /** Fill the row: the options share its width. */
  readonly block = input(false, { transform: booleanAttribute });
}
