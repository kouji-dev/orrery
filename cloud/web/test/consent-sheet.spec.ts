/**
 * The phone's consent bottom sheet: it shows what the harness asks and sends
 * the answer through the session (the first answer from any screen wins),
 * then closes. Mounted on its own with the sheet's data, as kouji's
 * KjSheetService hands it.
 */
import { TestBed } from "@angular/core/testing";
import { KjSheetRef, SHEET_DATA } from "@kouji-ui/components";
import type { ConsentAnswer } from "@orrery/chat";
import { afterEach, describe, expect, it } from "vitest";

import { ConsentSheetComponent, type ConsentItem, type ConsentSheetData } from "../src/app/shell/sheets";
import { provideCloudIcons } from "../src/app/ui/icons";

const item = {
  kind: "consent",
  key: "t:prompt:p-1",
  prompt: { id: "p-1" },
  title: "Allow shell?",
  cmd: "$ pnpm add -D supertest && pnpm install",
  detail: "cwd /work/orrery · network registry.npmjs.org",
  queued: 1,
  answering: false,
} as unknown as ConsentItem;

function mount() {
  const answers: [string, ConsentAnswer][] = [];
  let closed = 0;
  const data: ConsentSheetData = { item, where: "cloud-orrery-1 · agent main", answer: (p, a) => answers.push([p, a]) };
  TestBed.configureTestingModule({
    providers: [
      provideCloudIcons(),
      { provide: SHEET_DATA, useValue: data },
      { provide: KjSheetRef, useValue: { close: () => (closed += 1) } },
    ],
  });
  const fixture = TestBed.createComponent(ConsentSheetComponent);
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  const button = (label: string) => [...el.querySelectorAll("button")].find((b) => b.textContent!.trim() === label)!;
  return { el, answers, closed: () => closed, button };
}

afterEach(() => TestBed.resetTestingModule());

describe("consent sheet", () => {
  it("shows the question, the command, where it runs and the queue", () => {
    const { el } = mount();
    expect(el.querySelector(".cs-title")!.textContent).toBe("Allow shell?");
    expect(el.querySelector(".cs-cmd")!.textContent).toContain("$ pnpm add -D supertest && pnpm install");
    expect(el.querySelector(".cs-detail")!.textContent).toBe("cwd /work/orrery · network registry.npmjs.org");
    expect(el.textContent).toContain("cloud-orrery-1 · agent main");
    expect(el.textContent).toContain("+1 queued");
    expect(el.textContent).toContain("The first answer wins.");
  });

  it("Allow once answers allow-once and closes", () => {
    const { answers, closed, button } = mount();
    button("Allow once").click();
    expect(answers).toEqual([["p-1", "allow-once"]]);
    expect(closed()).toBe(1);
  });

  it("Always and Deny answer what they say", () => {
    const a = mount();
    a.button("Always").click();
    expect(a.answers).toEqual([["p-1", "allow-always"]]);
    TestBed.resetTestingModule();
    const d = mount();
    d.button("Deny").click();
    expect(d.answers).toEqual([["p-1", "deny"]]);
  });

  it("closing without an answer sends nothing", () => {
    const { el, answers, closed } = mount();
    (el.querySelector('button[aria-label="Close"]') as HTMLButtonElement).click();
    expect(answers).toEqual([]);
    expect(closed()).toBe(1);
  });
});
