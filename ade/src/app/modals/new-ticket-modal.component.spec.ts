import { Component, provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { OrrIconComponent } from "@orrery/ui";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ProjectActionsService } from "../projects/project-actions.service";
import { TicketsStore } from "../stores/tickets.store";
import { UiStore } from "../ui/ui.store";
import { NewTicketModalComponent } from "./new-ticket-modal.component";
import { stubOrrUi } from "./orr-ui.testing";

beforeAll(() => {
  try {
    TestBed.initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by another spec in this worker
  }
});

afterEach(() => TestBed.resetTestingModule());

@Component({ selector: "orr-icon", template: "", inputs: ["name", "size", "px", "color"] })
class IconStub {}

function setup(projects = [{ id: "p1", name: "payments" }, { id: "p2", name: "web" }], create = vi.fn(() => Promise.resolve({ id: "t1" }))) {
  const open = signal(true);
  const closeNewTicket = vi.fn(() => open.set(false));
  TestBed.configureTestingModule({
    providers: [
      provideZonelessChangeDetection(),
      { provide: UiStore, useValue: { closeNewTicket } },
      { provide: TicketsStore, useValue: { create } },
      { provide: ProjectActionsService, useValue: { all: () => projects } },
    ],
  });
  TestBed.overrideComponent(NewTicketModalComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
  stubOrrUi(NewTicketModalComponent);
  const fixture = TestBed.createComponent(NewTicketModalComponent);
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  return { fixture, el, cmp: fixture.componentInstance, create, closeNewTicket };
}

describe("NewTicketModal", () => {
  it("draws T00's fields and footer: Title, Notes, Project; Cancel / Create ticket", () => {
    const { el } = setup();
    expect(el.querySelector(".o-dialog__title")?.textContent).toContain("New ticket");
    expect(Array.from(el.querySelectorAll(".o-label")).map((l) => l.textContent?.trim())).toEqual(["Title", "Notes", "Project"]);
    expect(el.querySelector("input.o-input")).toBeTruthy();
    expect(el.querySelector("textarea.o-textarea")).toBeTruthy();
    expect(Array.from(el.querySelectorAll("select.o-select option")).map((o) => o.textContent?.trim())).toEqual(["payments", "web"]);
    const foot = Array.from(el.querySelectorAll("kj-button")).map((b) => b.textContent?.trim());
    expect(foot).toEqual(["Cancel", "Create ticket"]);
  });

  it("cannot create without a title", async () => {
    const { cmp, create } = setup();
    expect(cmp.canSubmit()).toBe(false);
    await cmp.submit();
    expect(create).not.toHaveBeenCalled();
  });

  it("creates with title, notes and the first project by default, then closes", async () => {
    const { cmp, create, closeNewTicket } = setup();
    cmp.title.set("  Fix the race ");
    cmp.notes.set("retries double-charge");
    await cmp.submit();
    expect(create).toHaveBeenCalledWith({ title: "Fix the race", notes: "retries double-charge", projectId: "p1" });
    expect(closeNewTicket).toHaveBeenCalled();
  });

  it("uses the picked project", async () => {
    const { cmp, create } = setup();
    cmp.title.set("x");
    cmp.projectId.set("p2");
    await cmp.submit();
    expect(create).toHaveBeenCalledWith({ title: "x", notes: undefined, projectId: "p2" });
  });

  it("keeps the dialog open when the backend refuses", async () => {
    const { cmp, closeNewTicket } = setup(undefined, vi.fn(() => Promise.reject(new Error("down"))));
    cmp.title.set("x");
    await cmp.submit();
    expect(closeNewTicket).not.toHaveBeenCalled();
  });

  it("with no projects the ticket is created without one", async () => {
    const { cmp, create } = setup([]);
    cmp.title.set("x");
    await cmp.submit();
    expect(create).toHaveBeenCalledWith({ title: "x", notes: undefined, projectId: null });
  });
});
