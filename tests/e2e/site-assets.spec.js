import { test, expect } from "@playwright/test";

// The live elements of the project site (/first-look/) load a copy of the package that
// site/scripts/demo-assets.mjs picks file by file. A file missing from its list breaks no
// build, only the page: every grid on it stays empty. `just e2e-prepare` makes the copy.
test("the files copied for the project site render a grid", async ({ page }) => {
  await page.goto("/tests/e2e/fixtures/site-assets.html");
  await page.waitForFunction(() => window.__opengridReady);
  // Rejects if the loader or something it imports was not copied.
  await page.evaluate(() => window.__opengridReady);

  const grid = page.locator("opengrid-grid");
  await expect(grid.locator("tbody td[data-row]").first()).toBeVisible();
  await expect(grid.locator('[part="status"]')).toHaveText("50 matches");
});
