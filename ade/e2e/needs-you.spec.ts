import { expect, Page, test } from "@playwright/test";

import { answerElsewhere, boot, frames, seedAgent, seedPermission, waitingOnConsent } from "./fixtures/harness";

/**
 * E2E for Needs you (design App-04, T00): one bell counting every prompt across
 * agents — an external agent's hook and a harness session's consent — a list
 * that jumps to the conversation, answers inline the way each prompt came,
 * and lets go of a prompt another client answered first.
 */

const FIXTURE = {
  running: true,
  script: frames("consent-prompt"),
  sessions: [{ id: "api-refactor", label: "kouji-dev/orrery", clients: 0, started_ms: 1 }],
  history: { "api-refactor": waitingOnConsent() },
};

const pill = (page: Page) => page.getByTestId("needs-you-pill");
const rows = (page: Page) => page.getByTestId("needs-you-row");

async function setup(page: Page): Promise<void> {
  await boot(page, FIXTURE);
  await seedAgent(page, "e2e-n1", "stripe-retry", "running");
  await seedPermission(page, "e2e-n1", "stripe-retry", "pnpm add p-retry@5");
  await expect(pill(page)).toContainText("2");
}

test("the pill counts every prompt across agents; the list names each", async ({ page }) => {
  await setup(page);
  await pill(page).click();
  const panel = page.getByTestId("needs-you-panel");
  await expect(panel).toBeVisible();
  await expect(panel).toContainText("answer in the conversation");
  await expect(rows(page)).toHaveCount(2);
  await expect(rows(page).filter({ hasText: "stripe-retry" })).toContainText("wants permission");
  await expect(rows(page).filter({ hasText: "stripe-retry" })).toContainText("Run shell command");
  await expect(rows(page).filter({ hasText: "api-refactor" })).toContainText("rm -rf target");
});

test("answering inline: the hook bridge for an agent, consent.answer for a harness session", async ({ page }) => {
  await setup(page);
  await pill(page).click();
  await rows(page).filter({ hasText: "stripe-retry" }).getByTestId("needs-you-allow").click();
  await expect(rows(page)).toHaveCount(1);
  await rows(page).filter({ hasText: "api-refactor" }).getByTestId("needs-you-deny").click();
  await expect(pill(page)).toHaveAttribute("title", /Needs you · 0 pending/);
  const sent = await page.evaluate(() =>
    (window as unknown as { __ORRERY_HARNESS__: { sent: { t: string; answer?: string }[] } }).__ORRERY_HARNESS__.sent.filter((r) => r.t === "consent.answer"),
  );
  expect(sent).toEqual([expect.objectContaining({ prompt: "prompt-1", answer: "deny" })]);
});

test("a prompt answered on another screen leaves by itself (first answer wins)", async ({ page }) => {
  await setup(page);
  await answerElsewhere(page, "prompt-1");
  await expect(pill(page)).toContainText("1");
  await pill(page).click();
  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page)).toContainText("stripe-retry");
});

test("a row jumps to the conversation that needs you, in the deck", async ({ page }) => {
  await setup(page);
  await pill(page).click();
  await rows(page).filter({ hasText: "api-refactor" }).locator(".ny-open").click();
  await expect(page.getByTestId("deck")).toBeVisible();
  await expect(page.locator("[data-testid=deck-card][aria-selected=true]")).toContainText("api-refactor");
  await expect(page.locator(".deck-detail orrery-consent")).toContainText("rm -rf target");
});
