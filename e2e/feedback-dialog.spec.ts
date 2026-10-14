import { expect, Page, test } from "@playwright/test";

/**
 * Footer "Feedback" → dialog with a type picker + rich editor → a prefilled
 * mailto: handed to the OS. Backend-free: without Tauri the opener plugin
 * fails and the dialog falls back to window.open, which we capture here.
 */

async function ready(page: Page): Promise<void> {
  await page.addInitScript(() => {
    (window as unknown as { __opened: string[] }).__opened = [];
    window.open = ((url: string) => {
      (window as unknown as { __opened: string[] }).__opened.push(url);
      return null;
    }) as typeof window.open;
  });
  await page.goto("/");
  await page.waitForSelector("app-status-bar");
}

const sendBtn = (page: Page) => page.locator("app-feedback-modal .fb-send button");

test("the Feedback button sits right before the version badge and opens the dialog", async ({ page }) => {
  await ready(page);
  const btn = page.locator("app-status-bar .sb-feedback");
  await expect(btn).toBeVisible();
  // far right: the only footer item after it is the version button
  const next = await btn.evaluate((el) => el.nextElementSibling?.querySelector("app-version-badge") !== null);
  expect(next).toBe(true);

  await btn.click();
  await expect(page.getByRole("heading", { name: "Send feedback" })).toBeVisible();
  await expect(page.locator("app-feedback-modal app-rich-editor")).toBeVisible();
});

test("send needs a type and a message, then opens a mailto: with both", async ({ page }) => {
  await ready(page);
  await page.locator("app-status-bar .sb-feedback").click();
  await expect(sendBtn(page)).toBeDisabled();

  await page.locator("app-feedback-modal .rte-content").click();
  await page.keyboard.type("The diff view crashes");
  // still no type picked
  await expect(sendBtn(page)).toBeDisabled();

  await page.locator("app-feedback-modal .fb-kind .kj-select-trigger").click();
  const panel = page.locator('.kj-overlay-container .kj-select-content[data-state="open"]');
  await expect(panel.getByRole("option")).toHaveText(["Feature request", "Bug report", "Other"]);
  await panel.getByRole("option", { name: "Bug report", exact: true }).click();

  await expect(sendBtn(page)).toBeEnabled();
  await sendBtn(page).click();

  await expect(page.locator("app-feedback-modal")).toHaveCount(0);
  const opened = await page.evaluate(() => (window as unknown as { __opened: string[] }).__opened);
  expect(opened).toHaveLength(1);
  const url = opened[0];
  expect(url.startsWith("mailto:kouji.dev1@gmail.com?")).toBe(true);
  const params = new URLSearchParams(url.slice(url.indexOf("?") + 1));
  expect(params.get("subject")).toBe("[Orrery] Bug report");
  expect(params.get("body")).toContain("The diff view crashes");
});

test("an over-long message blocks sending with a hint", async ({ page }) => {
  await ready(page);
  await page.locator("app-status-bar .sb-feedback").click();
  await page.locator("app-feedback-modal .fb-kind .kj-select-trigger").click();
  await page
    .locator('.kj-overlay-container .kj-select-content[data-state="open"]')
    .getByRole("option", { name: "Other", exact: true })
    .click();
  await page.locator("app-feedback-modal .rte-content").click();
  await page.keyboard.insertText("x ".repeat(1200));
  await expect(page.locator("app-feedback-modal .fb-err")).toBeVisible();
  await expect(sendBtn(page)).toBeDisabled();
});
