/**
 * A session's activity (plan 07): the metrics strip and the log tail, what the
 * machine detail's rows say, and the view that asks the server again while
 * the session runs (with `since`, so only new lines come back).
 */
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it, vi } from "vitest";

import { API_BASE, CSRF_COOKIE, FETCH } from "../src/app/api/cloud-api";
import type { SessionLogLine, SessionMetrics } from "../src/app/api/types";
import { bytes, mergeLines, metricCells, metricsLine, percent } from "../src/app/lib/activity";
import { SessionActivityComponent } from "../src/app/ui/session-activity.component";
import { provideCloudIcons } from "../src/app/ui/icons";

const metrics: SessionMetrics = {
  state: "running",
  turns: 3,
  tokens: { input: 12400, output: 3100 },
  cost_usd: 0.08,
  started_at: 1_760_000_000,
  duration_s: 754,
  last_activity_at: 1_760_000_700,
  idle_s: null,
  cpu_pct: 37.5,
  mem_bytes: 512 * 1024 * 1024,
  mem_limit_bytes: 2 * 1024 * 1024 * 1024,
  last_error: null,
  reported_at: 1_760_000_750,
};

const line = (seq: number, text: string, level: SessionLogLine["level"] = "info"): SessionLogLine => ({ seq, at: 1_760_000_000 + seq, level, source: "node", text });

describe("activity, pure", () => {
  it("the strip shows turns, tokens, cost, how long, CPU and memory", () => {
    expect(metricCells(metrics).map((c) => `${c.label}=${c.value}`)).toEqual([
      "Turns=3",
      "Tokens=12.4k in · 3.1k out",
      "Cost=$0.08",
      "Running for=12m",
      "CPU=38%",
      "Memory=512 MB / 2 GB",
    ]);
    // A host session: no container figures; a finished one says how long it idled.
    const host = { ...metrics, cpu_pct: null, mem_bytes: null, idle_s: 95, turns: null, cost_usd: null };
    expect(metricCells(host).map((c) => c.label)).toEqual(["Turns", "Tokens", "Cost", "Running for", "Idle"]);
    expect(metricCells(host)[0]!.value).toBe("—");
    expect(metricCells(null)).toEqual([]);
  });

  it("a machine row's line is short", () => {
    expect(metricsLine(metrics)).toBe("3 turns · 12m · 38% cpu · 512 MB");
    expect(metricsLine({ ...metrics, turns: 1, cpu_pct: null, mem_bytes: null, last_error: "boom" })).toBe("1 turn · 12m · error");
    expect(metricsLine(undefined)).toBe("");
    expect(bytes(1.5 * 1024 ** 3)).toBe("1.5 GB");
    expect(percent(4.25)).toBe("4.3%");
  });

  it("merging keeps each line once, in order, bounded", () => {
    const have = [line(1, "a"), line(2, "b")];
    expect(mergeLines(have, [line(2, "b"), line(3, "c")]).map((l) => l.seq)).toEqual([1, 2, 3]);
    expect(mergeLines(have, [])).toBe(have);
    expect(mergeLines(have, [line(3, "c"), line(4, "d")], 3).map((l) => l.seq)).toEqual([2, 3, 4]);
  });
});

describe("cw-session-activity", () => {
  afterEach(() => {
    TestBed.resetTestingModule();
    vi.useRealTimers();
  });

  function mount(logs: (since: string | null) => unknown) {
    const urls: string[] = [];
    TestBed.configureTestingModule({
      providers: [
        provideCloudIcons(),
        { provide: API_BASE, useValue: "/api/v1" },
        { provide: CSRF_COOKIE, useValue: () => null },
        {
          provide: FETCH,
          useValue: async (url: string) => {
            urls.push(url);
            const body = url.includes("/metrics") ? metrics : logs(new URL(url, "http://x").searchParams.get("since"));
            return new Response(JSON.stringify(body), { status: 200, headers: { "Content-Type": "application/json" } });
          },
        },
      ],
    });
    const fixture = TestBed.createComponent(SessionActivityComponent);
    fixture.componentRef.setInput("machine", "m1");
    fixture.componentRef.setInput("session", "s1");
    fixture.componentRef.setInput("live", true);
    return { fixture, urls, el: fixture.nativeElement as HTMLElement };
  }

  async function settle(fixture: ReturnType<typeof mount>["fixture"]): Promise<void> {
    for (let i = 0; i < 5; i++) {
      await Promise.resolve();
      await vi.advanceTimersByTimeAsync(0);
    }
    fixture.detectChanges();
  }

  it("draws the strip and the log, then asks for what came after the last line", async () => {
    vi.useFakeTimers();
    const { fixture, urls, el } = mount((since) =>
      since == null
        ? { lines: [line(10, "started"), line(11, "turn 1 failed: provider said 529", "error")], next: 11, refreshing: false, note: null }
        : { lines: [line(12, "turn 2 started")], next: 12, refreshing: false, note: null },
    );
    fixture.detectChanges();
    await settle(fixture);
    expect(urls).toEqual(["/api/v1/sessions/m1/s1/metrics", "/api/v1/sessions/m1/s1/logs"]);
    const cells = [...el.querySelectorAll(".act-cell")].map((c) => c.textContent!.trim());
    expect(cells[0]).toBe("Turns3");
    const lines = [...el.querySelectorAll(".act-line")];
    expect(lines.map((l) => l.querySelector(".x")!.textContent)).toEqual(["started", "turn 1 failed: provider said 529"]);
    expect(lines[1]!.getAttribute("data-level")).toBe("error");
    expect(el.querySelector('[role="log"]')).not.toBeNull();

    // Live: three seconds later, only the new lines.
    await vi.advanceTimersByTimeAsync(3000);
    await settle(fixture);
    expect(urls.at(-1)).toBe("/api/v1/sessions/m1/s1/logs?since=11");
    expect(el.querySelectorAll(".act-line").length).toBe(3);
  });

  it("says when there is nothing yet, and why the node sent nothing", async () => {
    vi.useFakeTimers();
    const { fixture, el } = mount(() => ({ lines: [], next: null, refreshing: false, note: "the machine is offline: these are the last lines it sent" }));
    fixture.detectChanges();
    await settle(fixture);
    expect(el.querySelector(".act-log")!.textContent).toContain("No log lines yet");
    expect(el.textContent).toContain("the machine is offline");
    // The log folds away.
    const toggle = [...el.querySelectorAll("button")].find((b) => b.getAttribute("aria-label") === "Hide the log")!;
    toggle.click();
    fixture.detectChanges();
    expect(el.querySelector(".act-log")).toBeNull();
  });
});
