import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

/** The prototype's api-refactor session: the person's prompt, then the agent's turn. */
const SESSION: unknown[] = JSON.parse(readFileSync(join(dirname(fileURLToPath(import.meta.url)), "fixtures/api-refactor.frames.json"), "utf8"));

test("the person's messages carry the signed-in account: their avatar shows its initial", async ({ page }) => {
  await mockCloud(page, { streamFrames: SESSION });
  await page.goto("/sessions/m-cloud1/api-refactor");
  const you = page.getByRole("log", { name: "Transcript" }).getByRole("article", { name: "You" });
  await expect(you).toContainText("Split `api/routes.rs` by resource");
  // mock-api's account: name "Narut Dev" (name first, then GitHub login, then email).
  const avatar = you.locator(".o-turn__avatar");
  await expect(avatar).toHaveText("N");
  await expect(avatar).toHaveAttribute("aria-label", "Narut Dev");
});
