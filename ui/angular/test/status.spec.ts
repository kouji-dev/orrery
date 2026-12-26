/** Kbd variants, the dialog / sheet shells' close, and the small pieces with logic (icon names, meter tone, avatar). */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { KjSheetRef } from "@kouji-ui/components";
import { KjDialogRef } from "@kouji-ui/core";
import { afterEach, describe, expect, it, vi } from "vitest";

import {
  OrrAvatarComponent,
  OrrDialogFootDirective,
  OrrDialogShellComponent,
  OrrIconComponent,
  OrrKbdComponent,
  OrrMeterComponent,
  OrrSettingRowComponent,
  OrrSheetShellComponent,
  iconName,
  iconSvg,
  initials,
  meterTone,
  splitKeys,
} from "../src/public-api";

afterEach(() => TestBed.resetTestingModule());

@Component({
  standalone: true,
  imports: [OrrKbdComponent],
  template: `
    <span id="alone"><orr-kbd keys="Ctrl K" /></span>
    <span id="md"><orr-kbd keys="Ctrl+Shift+P" size="md" /></span>
    <button id="btn" type="button">Search <orr-kbd keys="Ctrl K" /></button>
    <span id="forced"><orr-kbd [keys]="['Esc']" [inline]="true" /></span>
    <button id="boxed" type="button"><orr-kbd keys="N" [inline]="false" /></button>
  `,
})
class KbdHost {}

describe("orr-kbd", () => {
  it("splits keys on spaces or +, keeps a lone +", () => {
    expect(splitKeys("Ctrl K")).toEqual(["Ctrl", "K"]);
    expect(splitKeys("Ctrl+Shift+P")).toEqual(["Ctrl", "Shift", "P"]);
    expect(splitKeys("Ctrl++")).toEqual(["Ctrl", "+"]);
    expect(splitKeys(["Esc"])).toEqual(["Esc"]);
  });

  it("boxed alone, quiet inline inside a control, forced either way, md size", () => {
    const fixture = TestBed.createComponent(KbdHost);
    fixture.detectChanges();
    const el = fixture.nativeElement as HTMLElement;
    const k = (id: string) => el.querySelector(`#${id} orr-kbd`) as HTMLElement;
    expect(k("alone").className).toBe("o-kbd");
    expect([...k("alone").querySelectorAll("kbd.o-kbd__key")].map((x) => x.textContent)).toEqual(["Ctrl", "K"]);
    expect(k("alone").getAttribute("aria-label")).toBe("Ctrl+K");
    expect(k("md").className).toBe("o-kbd o-kbd--md");
    expect(k("md").querySelectorAll("kbd")).toHaveLength(3);
    expect(k("btn").className).toBe("o-kbd o-kbd--inline");
    expect(k("forced").className).toBe("o-kbd o-kbd--inline");
    expect(k("boxed").className).toBe("o-kbd");
  });
});

@Component({
  standalone: true,
  imports: [OrrDialogShellComponent, OrrDialogFootDirective],
  template: `
    <orr-dialog-shell heading="New session" sub="on cloud-orrery-1" icon="plus" size="lg" (closed)="reasons.push($event)">
      <p>Body</p>
      @if (foot()) { <button orrDialogFoot type="button">Start</button> }
    </orr-dialog-shell>
  `,
})
class DialogHost {
  readonly foot = signal(true);
  readonly reasons: string[] = [];
}

describe("orr-dialog-shell", () => {
  function mount(foot = true) {
    const close = vi.fn();
    TestBed.configureTestingModule({ providers: [{ provide: KjDialogRef, useValue: { close } }] });
    const fixture = TestBed.createComponent(DialogHost);
    fixture.componentInstance.foot.set(foot);
    fixture.detectChanges();
    return { fixture, el: fixture.nativeElement as HTMLElement, close };
  }

  it("head: icon, title + sub, close at the far right; body; foot", () => {
    const { el } = mount();
    const dlg = el.querySelector(".o-dialog")!;
    expect(dlg.classList).toContain("o-dialog--lg");
    const head = dlg.querySelector(".o-dialog__head")!;
    expect(head.querySelector(".o-dialog__ico orr-icon")!.getAttribute("data-icon")).toBe("plus");
    expect(head.querySelector(".o-dialog__title")!.textContent).toBe("New session");
    expect(head.querySelector(".o-dialog__sub")!.textContent).toBe("on cloud-orrery-1");
    expect(head.lastElementChild!.classList).toContain("o-dialog__close");
    expect(dlg.getAttribute("aria-labelledby")).toBe(head.querySelector(".o-dialog__title")!.id);
    // nothing around it declares a dialog (KjDialogService): the panel is the dialog
    expect(dlg.getAttribute("role")).toBe("dialog");
    expect(dlg.getAttribute("aria-modal")).toBe("true");
    expect(dlg.querySelector(".o-dialog__body p")!.textContent).toBe("Body");
    expect((dlg.querySelector(".o-dialog__foot") as HTMLElement).hidden).toBe(false);
  });

  it("× emits closed and closes the kouji dialog ref", () => {
    const { fixture, el, close } = mount();
    (el.querySelector(".o-dialog__close button") as HTMLElement).click();
    fixture.detectChanges();
    expect(fixture.componentInstance.reasons).toEqual(["button"]);
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("an empty foot is hidden", () => {
    const { el } = mount(false);
    expect((el.querySelector(".o-dialog__foot") as HTMLElement).hidden).toBe(true);
  });
});

@Component({
  standalone: true,
  imports: [OrrSheetShellComponent],
  template: `<orr-sheet-shell heading="Allow this command?"><p>pnpm install</p></orr-sheet-shell>`,
})
class SheetHost {}

describe("orr-sheet-shell", () => {
  it("× closes the kouji sheet ref", () => {
    const close = vi.fn();
    TestBed.configureTestingModule({ providers: [{ provide: KjSheetRef, useValue: { close } }] });
    const fixture = TestBed.createComponent(SheetHost);
    fixture.detectChanges();
    const el = fixture.nativeElement as HTMLElement;
    expect(el.querySelector(".o-sheet__title")!.textContent).toBe("Allow this command?");
    (el.querySelector(".o-sheet__head kj-button button") as HTMLElement).click();
    expect(close).toHaveBeenCalledTimes(1);
  });
});

@Component({
  standalone: true,
  imports: [OrrIconComponent, OrrMeterComponent, OrrAvatarComponent, OrrSettingRowComponent],
  template: `
    <orr-icon id="i1" name="branch" size="sm" />
    <orr-meter id="m" [value]="82" />
    <orr-avatar id="a" name="Ada Lovelace" [tone]="3" />
    <orr-row id="r" label="Density" config="ui.density" hint="Row height"><span>ctl</span></orr-row>
  `,
})
class BitsHost {}

describe("small pieces", () => {
  it("icons: canonical names, old ADE / Cloud names resolve, unknown draws a square", () => {
    expect(iconName("git-branch")).toBe("git-branch");
    expect(iconName("branch")).toBe("git-branch");
    expect(iconName("gear")).toBe("settings");
    expect(iconName("nope")).toBeNull();
    expect(iconSvg("nope")).toBe(iconSvg("square"));
    const fixture = TestBed.createComponent(BitsHost);
    fixture.detectChanges();
    const el = fixture.nativeElement as HTMLElement;
    const icon = el.querySelector("#i1") as HTMLElement;
    expect(icon.classList).toContain("o-icon");
    expect(icon.getAttribute("data-icon")).toBe("git-branch");
    expect(icon.querySelector("svg")!.getAttribute("width")).toBe("14");
    expect(icon.getAttribute("aria-hidden")).toBe("true");
  });

  it("meter tone follows the fill; avatar initials and tone; setting row hierarchy", () => {
    expect(meterTone(50)).toBeNull();
    expect(meterTone(80)).toBe("attn");
    expect(meterTone(95)).toBe("danger");
    expect(initials("Ada Lovelace")).toBe("AL");
    const fixture = TestBed.createComponent(BitsHost);
    fixture.detectChanges();
    const el = fixture.nativeElement as HTMLElement;
    expect(el.querySelector("#m")!.className).toBe("o-meter o-meter--attn");
    expect(el.querySelector("#a")!.className).toBe("o-avatar o-avatar--3");
    expect(el.querySelector("#a")!.textContent).toBe("AL");
    const row = el.querySelector("#r")!;
    expect(row.querySelector(".o-set-row__label")!.textContent).toBe("Densityui.density");
    expect(row.querySelector(".o-set-row__key")!.textContent).toBe("ui.density");
    expect(row.querySelector(".o-set-row__hint")!.textContent).toBe("Row height");
    expect(row.querySelector(".o-set-row__ctl")!.textContent).toBe("ctl");
  });
});
