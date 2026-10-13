/**
 * Closing the account: what the dialog lists, the email typed to confirm, the
 * `DELETE /account` call, and sign-in afterwards. The dialog is mounted on its
 * own, as KjDialogService hands it, over a stand-in store and API.
 */
import { signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { Router } from "@angular/router";
import { KjDialogRef } from "@kouji-ui/components";
import { afterEach, describe, expect, it } from "vitest";

import { ApiError, CloudApi } from "../src/app/api/cloud-api";
import type { Account, CloseAccountResult } from "../src/app/api/types";
import { closeSummary, confirmMatches, confirmWord, failureLine } from "../src/app/lib/close-account";
import { CloseAccountDialogComponent } from "../src/app/shell/close-account.component";
import { CloudStore } from "../src/app/state/cloud.store";
import { Toasts } from "../src/app/state/toasts";
import { provideCloudIcons } from "../src/app/ui/icons";

const ada: Account = { id: "a1", email: "ada@example.com", github_login: null, name: null, created_at: 0 };
const ok: CloseAccountResult = { closed: true, destroyed: { instances: 1 }, failures: [], kept: "backups" };

describe("close account: the pure parts", () => {
  it("asks for the email, or the GitHub login when there is none", () => {
    expect(confirmWord(ada)).toBe("ada@example.com");
    expect(confirmWord({ ...ada, email: null, github_login: "ada" })).toBe("ada");
    expect(confirmWord(null)).toBe("");
  });

  it("matches as the server does: trimmed, any case; never on an empty word", () => {
    expect(confirmMatches("  ADA@example.com ", ada)).toBe(true);
    expect(confirmMatches("ada@example.co", ada)).toBe(false);
    expect(confirmMatches("", { ...ada, email: null })).toBe(false);
  });

  it("lists only what the account holds, in words", () => {
    expect(closeSummary({ instances: 2, computers: 1, sessions: 1, screens: 3, sshKeys: 0 })).toEqual([
      "2 instances: servers and disks deleted, billing stopped",
      "1 computer unpaired (their files stay where they are)",
      "1 session summary and their logs",
      "3 signed-in screens, this one included, signed out",
      "Your settings, vaulted provider keys and notification subscriptions",
    ]);
    expect(closeSummary({ instances: 0, computers: 0, sessions: 0, screens: 0, sshKeys: 1 })).toEqual([
      "1 SSH key",
      "Your settings, vaulted provider keys and notification subscriptions",
    ]);
  });

  it("names what the provider could not remove", () => {
    expect(failureLine(ok)).toBeNull();
    const line = failureLine({ ...ok, failures: [{ what: "instance", id: "i1", name: "cloud-ada", server_id: "1000", error: "hetzner 503" }] });
    expect(line).toContain("instance cloud-ada could not be removed: hetzner 503");
  });
});

function mount(reply: () => Promise<CloseAccountResult>) {
  const calls: string[] = [];
  const nav: unknown[] = [];
  const errors: string[] = [];
  let closed = 0;
  let stopped = 0;
  const me = signal<{ account: Account } | null>({ account: ada });
  const store = {
    me,
    machines: signal([{ isInstance: true }, { isInstance: false }]),
    sessionsRaw: signal([{}, {}]),
    tokens: signal([{ scope: "web" }, { scope: "client" }, { scope: "node" }]),
    sshKeys: signal([]),
    stop: () => (stopped += 1),
    forget: () => undefined,
  };
  TestBed.configureTestingModule({
    providers: [
      provideCloudIcons(),
      { provide: CloudStore, useValue: store },
      { provide: CloudApi, useValue: { closeAccount: (c: string) => (calls.push(c), reply()) } },
      { provide: Toasts, useValue: { error: (m: string) => errors.push(m), ok: () => undefined } },
      { provide: Router, useValue: { navigate: (...a: unknown[]) => (nav.push(a), Promise.resolve(true)) } },
      { provide: KjDialogRef, useValue: { close: () => (closed += 1) } },
    ],
  });
  const fixture = TestBed.createComponent(CloseAccountDialogComponent);
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  const input = el.querySelector<HTMLInputElement>("#ca-confirm")!;
  const submit = () => [...el.querySelectorAll("button")].find((b) => b.textContent!.trim() === "Close account")!;
  // kouji marks a disabled button with aria-disabled (it stays focusable).
  const off = () => submit().disabled || submit().getAttribute("aria-disabled") === "true";
  const type = (v: string) => {
    input.value = v;
    input.dispatchEvent(new Event("input"));
    fixture.detectChanges();
  };
  const settle = async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  return { el, type, submit, off, settle, calls, nav, errors, me, closed: () => closed, stopped: () => stopped };
}

afterEach(() => TestBed.resetTestingModule());

describe("close account dialog", () => {
  it("lists what goes and stays shut until the email is typed", () => {
    const { el, type, off } = mount(() => Promise.resolve(ok));
    const items = [...el.querySelectorAll(".ca-list li")].map((l) => l.textContent!.trim());
    expect(items[0]).toBe("1 instance: servers and disks deleted, billing stopped");
    expect(items).toContain("2 signed-in screens, this one included, signed out");
    expect(el.textContent).toContain("ada@example.com");
    expect(off()).toBe(true);
    type("ada@example");
    expect(off()).toBe(true);
    type("Ada@Example.com");
    expect(off()).toBe(false);
  });

  it("closes, forgets the account and lands on sign-in with ?closed=1", async () => {
    const t = mount(() => Promise.resolve(ok));
    t.type("ada@example.com");
    t.submit().click();
    await t.settle();
    expect(t.calls).toEqual(["ada@example.com"]);
    expect(t.stopped()).toBe(1);
    expect(t.me()).toBeNull();
    expect(t.closed()).toBe(1);
    expect(t.nav).toEqual([[["/sign-in"], { queryParams: { closed: "1" } }]]);
    expect(t.errors).toEqual([]);
  });

  it("says what stayed when the provider refused a delete", async () => {
    const t = mount(() => Promise.resolve({ ...ok, failures: [{ what: "instance", id: "i1", name: "cloud-ada", error: "hetzner 503" }] }));
    t.type("ada@example.com");
    t.submit().click();
    await t.settle();
    expect(t.errors[0]).toContain("instance cloud-ada could not be removed");
    expect(t.nav.length).toBe(1);
  });

  it("keeps the dialog open with the server's words when the close is refused", async () => {
    const t = mount(() => Promise.reject(new ApiError(409, "instance_creating", "cloud-new is still being created")));
    t.type("ada@example.com");
    t.submit().click();
    await t.settle();
    expect(t.el.querySelector(".ns-error")!.textContent).toContain("cloud-new is still being created");
    expect(t.me()).not.toBeNull();
    expect(t.closed()).toBe(0);
    expect(t.nav).toEqual([]);
    expect(t.off()).toBe(false);
  });
});
