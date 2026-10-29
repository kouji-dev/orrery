import { OrrDotComponent, OrrIconComponent, OrrToolBadgeComponent } from "@orrery/ui";
import { Component, provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentReviewService } from "../agents/agent-review.service";
import { ReviewStore } from "../agents/review.store";
import { stubOrrUi } from "../modals/orr-ui.testing";
import { UiStore } from "../ui/ui.store";
import { FeedbackDialogComponent } from "./review-chip.component";

@Component({ selector: "orr-icon", template: "", inputs: ["name", "size", "px", "color"] })
class IconStub {}
@Component({ selector: "orr-dot", template: "", inputs: ["state", "pulse", "size"] })
class DotStub {}
@Component({ selector: "orr-tool-badge", template: "", inputs: ["tool", "size"] })
class ToolBadgeStub {}

const comment = (fromLine: number, note: string) => ({
  file: "docs/webhooks/retry-design.md",
  view: "diff" as const,
  lang: "md",
  fromLine,
  toLine: fromLine,
  side: "new" as const,
  snippet: "keyed on event.id",
  lines: ["keyed on event.id"],
  note,
});

describe("FeedbackDialogComponent (T09)", () => {
  let review: ReviewStore;
  const sendReview = vi.fn();
  const flash = vi.fn();

  beforeEach(() => {
    sendReview.mockClear();
    flash.mockClear();
    TestBed.configureTestingModule({
      imports: [FeedbackDialogComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: AgentRuntimeService, useValue: { agents: signal([{ id: "a", name: "stripe-retry", status: "running", tool: "claude" }]) } },
        { provide: AgentReviewService, useValue: { sendReview } },
        { provide: UiStore, useValue: { flash } },
      ],
    });
    TestBed.overrideComponent(FeedbackDialogComponent, {
      remove: { imports: [OrrIconComponent, OrrDotComponent, OrrToolBadgeComponent] },
      add: { imports: [IconStub, DotStub, ToolBadgeStub] },
    });
    stubOrrUi(FeedbackDialogComponent);
    review = TestBed.inject(ReviewStore);
  });
  afterEach(() => TestBed.resetTestingModule());

  it("heads 'Feedback · N comments · M agent', lists agent → file → rows, foot says the queue stays", () => {
    review.add("a", comment(3, "say what happens when the id is missing"));
    review.add("a", comment(8, "make the cap configurable"));
    const f = TestBed.createComponent(FeedbackDialogComponent);
    f.detectChanges();
    const el = f.nativeElement as HTMLElement;
    expect(el.querySelector(".o-dialog--sm")).toBeTruthy();
    expect(el.querySelector(".o-dialog__title")?.textContent).toContain("Feedback");
    expect(el.querySelector(".o-dialog__sub")?.textContent).toContain("2 comments · 1 agent");
    expect(el.querySelector(".fbd-ahead")?.textContent).toContain("stripe-retry");
    expect(el.querySelector(".fbd-file")?.textContent).toContain("retry-design.md");
    expect(el.querySelectorAll(".fbd-row")).toHaveLength(2);
    expect(el.querySelector(".fbd-row .ln")?.textContent).toContain(":3");
    const cancel = Array.from(el.querySelectorAll(".o-dialog__foot kj-button")).find((b) => b.textContent?.includes("Cancel"));
    expect(cancel?.getAttribute("title")).toBe("Close — comments stay queued");
  });

  it("OK sends each agent one message and empties the queue", () => {
    review.add("a", comment(3, "n1"));
    const f = TestBed.createComponent(FeedbackDialogComponent);
    f.detectChanges();
    f.componentInstance.sendAll();
    expect(sendReview).toHaveBeenCalledTimes(1);
    expect(sendReview.mock.calls[0][0]).toBe("a");
    expect(review.totalCount()).toBe(0);
    expect(flash).toHaveBeenCalledWith("sent feedback to 1 agent");
  });
});
