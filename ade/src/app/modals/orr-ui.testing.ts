import { Component, EventEmitter, Type } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import {
  OrrDialogShellComponent,
  OrrEmptyComponent,
  OrrKbdComponent,
  OrrMeterComponent,
  OrrSegComponent,
  OrrSettingGroupComponent,
  OrrSettingRowComponent,
  SegOption,
} from "@orrery/ui";

/**
 * Same-selector stand-ins for the @orrery/ui components the dialogs render,
 * for unit specs. Raw vitest JIT cannot wire signal inputs (`input.required`
 * → NG0950), and the shells draw a real `orr-icon` inside; these keep the
 * dialog templates themselves fully exercised with classic inputs. Spec-only:
 * nothing in the app imports this file.
 */
@Component({
  selector: "orr-dialog-shell",
  inputs: ["heading", "sub", "icon", "tone", "size", "closable", "closeLabel"],
  outputs: ["closed"],
  template: `
    <div class="o-dialog" [class]="'o-dialog o-dialog--' + size">
      <div class="o-dialog__head">
        <span class="o-dialog__title">{{ heading }}</span>
        @if (sub) { <span class="o-dialog__sub">{{ sub }}</span> }
        <ng-content select="[orrDialogActions]" />
        <button type="button" class="o-dialog__close" [attr.aria-label]="closeLabel" (click)="closed.emit('button')">×</button>
      </div>
      <div class="o-dialog__body"><ng-content /></div>
      <div class="o-dialog__foot"><ng-content select="[orrDialogFoot]" /></div>
    </div>
  `,
})
export class OrrDialogShellStub {
  heading = "";
  sub = "";
  icon: string | null = null;
  tone = "default";
  size = "md";
  closable = true;
  closeLabel = "Close";
  closed = new EventEmitter<string>();
}

@Component({
  selector: "orr-row",
  inputs: ["label", "hint", "config", "wide", "disabled"],
  host: { class: "o-set-row", "[class.o-set-row--wide]": "wide", "[class.o-set-row--dis]": "disabled" },
  template: `
    <div class="o-set-row__text">
      <span class="o-set-row__label">{{ label }}@if (config) {<span class="o-set-row__key">{{ config }}</span>}</span>
      @if (hint) { <span class="o-set-row__hint">{{ hint }}</span> }
      <ng-content select="[orrRowHint]" />
    </div>
    <div class="o-set-row__ctl"><ng-content /></div>
  `,
})
export class OrrSettingRowStub {
  label = "";
  hint = "";
  config = "";
  wide = false;
  disabled = false;
}

@Component({
  selector: "orr-empty",
  inputs: ["icon", "heading", "line"],
  host: { class: "o-empty" },
  template: `<span class="o-empty__title">{{ heading }}</span><span class="o-empty__body"><ng-content /></span><ng-content select="[orrEmptyAction]" />`,
})
export class OrrEmptyStub {
  icon: string | null = null;
  heading = "";
  line = false;
}

@Component({
  selector: "orr-kbd",
  inputs: ["keys", "inline", "size"],
  host: { class: "o-kbd" },
  template: `{{ text() }}`,
})
export class OrrKbdStub {
  keys: string | readonly string[] = "";
  inline: boolean | undefined;
  size = "sm";
  text(): string {
    return Array.isArray(this.keys) ? this.keys.join(" ") : String(this.keys);
  }
}

@Component({
  selector: "orr-seg",
  inputs: ["value", "options", "label", "size"],
  outputs: ["valueChange"],
  template: `
    <div class="o-seg" role="radiogroup" [attr.aria-label]="label">
      @for (o of options; track o.value) {
        <button type="button" class="o-seg__opt" role="radio" [attr.aria-checked]="o.value === value" [disabled]="!!o.disabled" (click)="pick(o.value)">{{ o.label }}</button>
      }
    </div>
  `,
})
export class OrrSegStub {
  value = "";
  options: readonly SegOption[] = [];
  label = "";
  size = "sm";
  valueChange = new EventEmitter<string>();
  pick(v: string): void {
    this.value = v;
    this.valueChange.emit(v);
  }
}

@Component({
  selector: "orr-set-group",
  inputs: ["heading"],
  host: { class: "o-set-group" },
  template: `@if (heading) {<h3 class="o-set-group__head">{{ heading }}</h3>}<ng-content />`,
})
export class OrrSettingGroupStub {
  heading = "";
}

@Component({
  selector: "orr-meter",
  inputs: ["value", "max", "tone", "size", "label"],
  host: { class: "o-meter", role: "meter", "[attr.aria-valuenow]": "value", "[attr.aria-valuemax]": "max", "[attr.aria-label]": "label || null" },
  template: "",
})
export class OrrMeterStub {
  value = 0;
  max = 100;
  tone: string | null = null;
  size = "md";
  label = "";
}

const REAL: Type<unknown>[] = [OrrDialogShellComponent, OrrSettingRowComponent, OrrSettingGroupComponent, OrrEmptyComponent, OrrKbdComponent, OrrSegComponent, OrrMeterComponent];
const STUBS: Type<unknown>[] = [OrrDialogShellStub, OrrSettingRowStub, OrrSettingGroupStub, OrrEmptyStub, OrrKbdStub, OrrSegStub, OrrMeterStub];

/** Swap the real @orrery/ui shells for the stubs above in `components`' imports
 *  (only the ones each component actually imports are touched). */
export function stubOrrUi(...components: Type<unknown>[]): void {
  for (const c of components) {
    TestBed.overrideComponent(c, { remove: { imports: REAL }, add: { imports: STUBS } });
  }
}
