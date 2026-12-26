import { expect, test } from "@playwright/test";

import { MAIL_CODE, mockCloud } from "./mock-api";

test("signed out → sign in by magic link → the machines list", async ({ page }) => {
  const st = await mockCloud(page, { signedIn: false });
  await page.goto("/machines");

  // Not signed in: the sign-in page, keeping where we were going.
  await expect(page).toHaveURL(/\/sign-in\?next=%2Fmachines/);
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Continue with GitHub" })).toBeVisible();

  await page.getByLabel("Email").fill("kouji.dev1@example.com");
  await page.getByRole("button", { name: "Email me a sign-in link" }).click();
  await expect(page.getByRole("heading", { name: "Check your inbox" })).toBeVisible();
  expect(st.writes).toContainEqual({ method: "POST", path: "/auth/magic/start", body: { email: "kouji.dev1@example.com" } });

  // The link was opened: the server set the cookie and redirected to `/`.
  st.signedIn = true;
  await page.goto("/");
  await expect(page).toHaveURL(/\/machines$/);
  const cards = page.locator("article.machine-card");
  await expect(cards).toHaveCount(3);
  await expect(cards.nth(1)).toContainText("cloud-orrery-1");
  await expect(cards.nth(1)).toContainText("instance");
  await expect(cards.nth(1)).toContainText("€8.35/mo");
  await expect(page.locator(".needs-banner")).toContainText("api-refactor on cloud-orrery-1");
  await expect(page.locator(".statusbar")).toContainText("2 of 3 machines online");
  await expect(page.locator(".statusbar")).toContainText("1 instance · €8.35/mo");
});

test.describe("the code from the mail (the app installed on an iPhone)", () => {
  test.use({ viewport: { width: 360, height: 780 }, hasTouch: true });

  test("a wrong code says what to do; the right one, pasted untidily, signs in where the person was going", async ({ page }) => {
    const st = await mockCloud(page, { signedIn: false });
    await page.goto("/machines");
    await page.getByLabel("Email").fill("kouji.dev1@example.com");
    await page.getByRole("button", { name: "Email me a sign-in link" }).click();

    const field = page.getByLabel("Code from the mail");
    await expect(field).toHaveAttribute("autocomplete", "one-time-code");
    await expect(field).toHaveAttribute("inputmode", "text");
    const submit = page.getByRole("button", { name: "Sign in", exact: true });
    await expect(submit).toBeDisabled();
    for (const target of [field, submit, page.getByRole("button", { name: "Send another mail" })]) {
      expect((await target.boundingBox())!.height).toBeGreaterThanOrEqual(40);
    }
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);

    await field.fill("AAAA-BBBB");
    await submit.click();
    await expect(page.getByTestId("code-error")).toContainText("ask for a new one");
    await expect(field).toHaveAttribute("aria-invalid", "true");

    // The phone may restart the app while the person reads the mail, from another link: the field is still there.
    await page.goto("/pair?code=ABCD-EFGH");
    await expect(page.getByRole("heading", { name: "Check your inbox" })).toBeVisible();
    await page.evaluate(() => ((window as unknown as { before?: boolean }).before = true));

    await field.fill(` ${MAIL_CODE.toLowerCase().replace("-", " ")} `);
    await expect(field).toHaveValue(MAIL_CODE);
    await field.press("Enter");
    await expect(page).toHaveURL(/\/pair\?code=ABCD-EFGH$/);
    expect(st.writes).toContainEqual({ method: "POST", path: "/auth/magic/code", body: { code: MAIL_CODE } });
    // A new page: what an account signed out here before had loaded is gone from memory.
    expect(await page.evaluate(() => (window as unknown as { before?: boolean }).before)).toBeUndefined();
  });

  test("a link refused while the code is waited for: the reason shows, and goes with a new mail", async ({ page }) => {
    await mockCloud(page, { signedIn: false });
    await page.goto("/sign-in");
    await page.getByLabel("Email").fill("kouji.dev1@example.com");
    await page.getByRole("button", { name: "Email me a sign-in link" }).click();
    await expect(page.getByRole("heading", { name: "Check your inbox" })).toBeVisible();
    await page.goto("/sign-in?error=link_other_browser");
    await expect(page.getByLabel("Code from the mail")).toBeVisible();
    await expect(page.getByTestId("code-error")).toContainText("Open this link in the browser you started from");
    await page.getByRole("button", { name: "Send another mail" }).click();
    await page.getByRole("button", { name: "Email me a sign-in link" }).click();
    await expect(page.getByLabel("Code from the mail")).toBeVisible();
    await expect(page.getByTestId("code-error")).toHaveCount(0);
  });

  test("too many tries: open the link instead, or send another mail", async ({ page }) => {
    await mockCloud(page, { signedIn: false, codeTries: 0 });
    await page.goto("/sign-in");
    await page.getByLabel("Email").fill("kouji.dev1@example.com");
    await page.getByRole("button", { name: "Email me a sign-in link" }).click();
    await page.getByLabel("Code from the mail").fill(MAIL_CODE);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(page.getByTestId("code-error")).toContainText("open the link in the mail instead");
    await page.getByRole("button", { name: "Send another mail" }).click();
    await expect(page.getByLabel("Email")).toHaveValue("kouji.dev1@example.com");
  });
});
