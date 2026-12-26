/** Charts in a session, on the built app: echarts is a lazy chunk there, not a bare import the browser cannot load. */
import { expect, test } from "@playwright/test";

import { type BuiltApp, serveBuiltApp } from "./built-app";
import { mockCloud } from "./mock-api";

let app: BuiltApp | undefined;

test.beforeAll(async () => {
  test.setTimeout(900_000);
  app = await serveBuiltApp();
});
test.afterAll(async () => {
  await app?.close();
});

test("a chart surface is drawn", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await mockCloud(page, { scenario: "chart-surface" });
  await page.goto(`${app!.base}/sessions/m-cloud1/api-refactor`);
  const chart = page.locator('figure.chart[data-chart="bars"]').first();
  await expect(chart).toBeVisible({ timeout: 15_000 });
  await expect(chart.locator("canvas, svg").first()).toBeVisible({ timeout: 15_000 });
  expect(errors.filter((e) => /echarts|module specifier/i.test(e))).toEqual([]);
});
