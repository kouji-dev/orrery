import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test("connect a computer: install per OS, join, approve the code → paired, waiting with help → online", async ({ page, context, baseURL }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await mockCloud(page, { pairOnlineAfter: 5 });
  await page.goto("/add");

  const card = page.getByRole("region", { name: "Connect a computer" });
  const os = card.getByRole("tablist", { name: "Operating system" });
  const install = card.getByTestId("install-command");

  // A Cloud on this computer opens on a build of the checkout: no release to download.
  const from = card.getByRole("tablist", { name: "Install from" });
  await os.getByRole("tab", { name: "Windows" }).click();
  await expect(from.getByRole("tab", { name: "From this checkout" })).toHaveAttribute("aria-selected", "true");
  await expect(install.locator(".cmd-text")).toHaveText(
    `cargo build -p orrery-cli --features providers; $o = (Resolve-Path "$(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' })/debug/orrery.exe").Path`,
  );
  await expect(card.getByTestId("source-hint")).toContainText("no release to download");
  await expect(card.getByTestId("join-command")).toContainText(`& $o node join wss://relay.orrery.test --cloud ${new URL(baseURL!).origin}`);
  await expect(card.getByTestId("up-command").locator(".cmd-text")).toHaveText("& $o node up");
  await os.getByRole("tab", { name: "Linux" }).click();
  await expect(install.locator(".cmd-text")).toHaveText('cargo build -p orrery-cli --features providers && o="$(cd "${CARGO_TARGET_DIR:-target}/debug" && pwd)/orrery"');
  await expect(card.getByTestId("join-command")).toContainText('"$o" node join wss://relay.orrery.test');
  await expect(card.getByTestId("up-command").locator(".cmd-text")).toHaveText('"$o" node up');

  // From a release: one install command per OS, each copyable.
  await from.getByRole("tab", { name: "From a release" }).click();
  await os.getByRole("tab", { name: "Windows" }).click();
  await expect(install).toContainText("irm https://orrery.kouji.dev/install.ps1 | iex");
  await expect(install).toContainText("PS>");
  await expect(card).toContainText("puts orrery.exe in ~\\.orrery\\bin and on your PATH");
  await os.getByRole("tab", { name: "macOS" }).click();
  await expect(install).toContainText("curl -fsSL https://orrery.kouji.dev/install.sh | sh");
  await os.getByRole("tab", { name: "Linux" }).click();
  await expect(install).toContainText("curl -fsSL https://orrery.kouji.dev/install.sh | sh");
  await install.getByRole("button", { name: "Copy the Linux install command" }).click();
  await expect(install.getByRole("button", { name: "Copy the Linux install command" })).toHaveText("Copied");
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("curl -fsSL https://orrery.kouji.dev/install.sh | sh");

  // The join names the relay `/me` gives and this app as the cloud; then the node starts.
  const join = card.getByTestId("join-command");
  await expect(join).toContainText(`orrery node join wss://relay.orrery.test --cloud ${new URL(baseURL!).origin}`);
  await expect(card.getByTestId("up-command")).toContainText("orrery node up --install");

  // Approve: paired, then waiting for its node, with what to do if it never comes.
  await card.getByLabel("Device code").fill("abcd efgh");
  await card.getByRole("button", { name: "Approve" }).click();
  const status = card.getByRole("status", { name: "Connection" });
  await expect(status).toContainText(/studio-pc is paired\. Waiting for it to come online.*Not coming online\?.*orrery node up --install.*orrery node status/s);
  // Online: open it, or start a session on it.
  await expect(status).toContainText("studio-pc is online · Windows 11", { timeout: 15_000 });
  await expect(status.getByRole("button", { name: "New session on it" })).toBeVisible();
});

test("connect a computer: a refused code says why", async ({ page }) => {
  await mockCloud(page);
  await page.route("**/api/v1/pair/code/**", (r) => r.fulfill({ status: 404, contentType: "application/json", body: JSON.stringify({ error: "not_found", message: "no such code: check it, or run the join command again for a new one" }) }));
  await page.goto("/add");
  const card = page.getByRole("region", { name: "Connect a computer" });
  await card.getByLabel("Device code").fill("ZZZZ-ZZZZ");
  await card.getByRole("button", { name: "Approve" }).click();
  await expect(card.getByRole("alert")).toContainText("no such code");
});
